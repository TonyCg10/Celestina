//! Requests a page makes that only Berilo decides (threat model 5.3 to 5.6):
//! what the engine refuses on its own, what it holds for an answer, and how
//! an answer or a closed view reaches CEF's callback.

use cef::*;
use sha2::{Digest, Sha256};

use super::state;
use crate::seam::{Answer, CertError, DialogKind, EngineEvent, PermissionKind, Request, RequestId};

/// A CEF callback waiting for Berilo's answer.
pub enum Held {
    /// Nothing to call back: CEF was answered at once (`NewWindow`,
    /// `ExternalProtocol`, a certificate error that is final).
    Nothing,
    Prompt(PermissionPromptCallback),
    /// The device capture bits that may be granted.
    Media(MediaAccessCallback, u32),
    Certificate(Callback),
    Dialog(JsdialogCallback),
    Auth(AuthCallback),
    /// A download and its CEF id.
    Download(BeforeDownloadCallback, u32),
    Files(FileDialogCallback),
    /// A stopped navigation: the browser to load it in on `Allow`.
    Phishing(Browser, String),
    /// The same for an `http:` page.
    Http(Browser, String),
}

/// Prompt kinds Berilo may ask about; every other bit denies the prompt.
/// Notifications are not among them: a page's go through Berilo's script and
/// reach the shell as plain text (5.6), never Chromium's own.
const PROMPT_ASKABLE: &[(u32, PermissionKind)] = &[
    (
        sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32,
        PermissionKind::Camera,
    ),
    (
        sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_MIC_STREAM as u32,
        PermissionKind::Microphone,
    ),
    (
        sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_POINTER_LOCK as u32,
        PermissionKind::PointerLock,
    ),
];

const MEDIA_AUDIO: u32 =
    sys::cef_media_access_permission_types_t::CEF_MEDIA_PERMISSION_DEVICE_AUDIO_CAPTURE as u32;
const MEDIA_VIDEO: u32 =
    sys::cef_media_access_permission_types_t::CEF_MEDIA_PERMISSION_DEVICE_VIDEO_CAPTURE as u32;

/// The askable kinds of a prompt, or `None` when any bit is one Berilo
/// denies without asking (geolocation, clipboard, MIDI, devices, any number
/// CEF adds later).
pub fn prompt_kinds(bits: u32) -> Option<Vec<PermissionKind>> {
    let askable: u32 = PROMPT_ASKABLE
        .iter()
        .map(|(bit, _)| bit)
        .fold(0, |a, b| a | b);
    if bits == 0 || bits & !askable != 0 {
        return None;
    }
    Some(
        PROMPT_ASKABLE
            .iter()
            .filter(|(bit, _)| bits & bit != 0)
            .map(|(_, kind)| *kind)
            .collect(),
    )
}

/// The device kinds of a media request, or `None` when it asks for screen
/// capture (CEF's own path is always denied; 6.4 is the only one) or for
/// nothing.
pub fn media_kinds(bits: u32) -> Option<(Vec<PermissionKind>, u32)> {
    let devices = MEDIA_AUDIO | MEDIA_VIDEO;
    if bits == 0 || bits & !devices != 0 {
        return None;
    }
    let mut kinds = Vec::new();
    if bits & MEDIA_VIDEO != 0 {
        kinds.push(PermissionKind::Camera);
    }
    if bits & MEDIA_AUDIO != 0 {
        kinds.push(PermissionKind::Microphone);
    }
    Some((kinds, bits))
}

/// How a certificate error may be answered (5.4): date, name and authority
/// errors may be passed on a local host; everything else is final.
pub fn cert_error(code: i32) -> CertError {
    match code {
        -201 => CertError::Date,
        -200 => CertError::Name,
        -202 => CertError::Authority,
        other => CertError::Final(other),
    }
}

/// SHA-256 of the leaf certificate's DER bytes.
pub fn fingerprint(info: &Sslinfo) -> Option<[u8; 32]> {
    let der = info.x509_certificate()?.derencoded()?;
    let mut bytes = vec![0u8; der.size()];
    if der.data(Some(&mut bytes), 0) != bytes.len() {
        return None;
    }
    Some(Sha256::digest(&bytes).into())
}

/// Holds `held` under a new id and reports `request` for the view of
/// `browser`. Without a view (closing) the request is denied at once.
pub fn hold(browser: i32, request: Request, held: Held) {
    let refused = state::with(move |s| {
        let Some(view) = s.views.get(&browser).map(|v| v.id) else {
            match s.early.as_mut() {
                Some(early) => early.push((browser, request, held)),
                None => return Some(held),
            }
            return None;
        };
        s.next_request += 1;
        let id = RequestId(s.next_request);
        s.held.insert(id, (browser, held));
        s.events.push(EngineEvent::Request { view, id, request });
        None
    })
    .flatten();
    if let Some(held) = refused {
        apply(held, Answer::Deny);
    }
}

/// The browser being created has its view now, or was refused: what it asked
/// meanwhile is held, or denied.
pub fn created() {
    let early = state::with(|s| s.early.take()).flatten();
    for (browser, request, held) in early.unwrap_or_default() {
        hold(browser, request, held);
    }
}

/// Applies Berilo's answer to a held request. An answer of the wrong shape
/// denies.
pub fn answer(id: RequestId, answer: Answer) {
    let Some((_, held)) = state::with(|s| s.held.remove(&id)).flatten() else {
        return;
    };
    apply(held, answer);
}

/// Denies every request held for `browser` (its view is closing).
pub fn deny_all(browser: i32) {
    let held: Vec<Held> = state::with(|s| {
        let ids: Vec<RequestId> = s
            .held
            .iter()
            .filter(|(_, (b, _))| *b == browser)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter()
            .filter_map(|id| s.held.remove(&id))
            .map(|(_, h)| h)
            .collect()
    })
    .unwrap_or_default();
    for held in held {
        apply(held, Answer::Deny);
    }
}

fn apply(held: Held, answer: Answer) {
    match (held, answer) {
        (Held::Nothing, _) => {}
        (Held::Prompt(callback), answer) => {
            callback.cont(if matches!(answer, Answer::Allow) {
                PermissionRequestResult::ACCEPT
            } else {
                PermissionRequestResult::DENY
            });
            // Chromium stores an accepted prompt in the profile (5.3: the
            // decision is Berilo's alone). Now, and once more after the tasks
            // the answer queued.
            reset_all_grants();
            state::post_ui(reset_all_grants);
        }
        (Held::Media(callback, bits), Answer::Allow) => callback.cont(bits),
        (Held::Media(callback, _), _) => callback.cancel(),
        (Held::Certificate(callback), Answer::Allow) => callback.cont(),
        (Held::Certificate(callback), _) => callback.cancel(),
        (Held::Dialog(callback), Answer::Allow) => callback.cont(1, None),
        (Held::Dialog(callback), Answer::Text(text)) => {
            callback.cont(1, Some(&text.as_str().into()));
        }
        (Held::Dialog(callback), _) => callback.cont(0, None),
        (Held::Auth(callback), Answer::Credentials { user, password }) => {
            callback.cont(Some(&user.as_str().into()), Some(&password.as_str().into()));
        }
        (Held::Auth(callback), _) => callback.cancel(),
        (Held::Download(callback, id), Answer::SaveTo(path)) => match path.to_str() {
            Some(path) => {
                state::with(|s| s.downloads.allowed.insert(id));
                callback.cont(Some(&path.into()), 0);
            }
            None => super::downloads::cancel(crate::seam::DownloadId(id)),
        },
        (Held::Download(_, id), _) => super::downloads::cancel(crate::seam::DownloadId(id)),
        (Held::Files(callback), Answer::Files(paths)) if !paths.is_empty() => {
            let mut list = CefStringList::new();
            for path in paths.iter().filter_map(|p| p.to_str()) {
                list.append(path);
            }
            callback.cont(Some(&mut list));
        }
        (Held::Files(callback), _) => callback.cancel(),
        (Held::Phishing(browser, url), Answer::Allow) => {
            pass(&browser, &url, |s| &mut s.phishing_passed);
        }
        (Held::Http(browser, url), Answer::Allow) => {
            pass(&browser, &url, |s| &mut s.http_passed);
        }
        (Held::Phishing(..) | Held::Http(..), _) => {}
    }
}

/// Lets the host of a stopped navigation through in `browser` and loads it.
fn pass(browser: &Browser, url: &str, passed: fn(&mut state::Shared) -> &mut state::Passed) {
    let host = super::filters::host_of(url);
    state::with(|s| {
        passed(s)
            .entry(browser.identifier())
            .or_default()
            .insert(host)
    });
    if let Some(frame) = browser.main_frame() {
        frame.load_url(Some(&url.into()));
    }
}

/// The content-setting exceptions Chromium writes when a prompt Berilo may
/// ask about is accepted (`PROMPT_ASKABLE`'s kinds).
const GRANT_PREFS: &[&str] = &[
    "profile.content_settings.exceptions.media_stream_camera",
    "profile.content_settings.exceptions.media_stream_mic",
    "profile.content_settings.exceptions.notifications",
    "profile.content_settings.exceptions.pointer_lock",
];

/// Empties the grants Chromium keeps for the askable kinds in `context`, for
/// every origin; false when one could not be emptied.
pub fn reset_grants(context: &RequestContext) -> bool {
    let mut all = true;
    for name in GRANT_PREFS {
        let name: CefString = (*name).into();
        if context.has_preference(Some(&name)) != 1 {
            continue;
        }
        let (Some(mut value), Some(mut empty)) = (value_create(), dictionary_value_create()) else {
            all = false;
            continue;
        };
        // The C wrapper refuses a null error string (as in `set_preference`).
        let mut error: CefString = " ".into();
        all &= value.set_dictionary(Some(&mut empty)) == 1
            && context.set_preference(Some(&name), Some(&mut value), Some(&mut error)) == 1;
    }
    all
}

/// [`reset_grants`] on every profile's context.
fn reset_all_grants() {
    let contexts = state::with(|s| s.contexts.clone()).unwrap_or_default();
    for context in &contexts {
        if !reset_grants(context) {
            tracing::warn!("a permission grant could not be reset");
        }
    }
}

/// A JavaScript dialog's kind.
pub fn dialog_kind(kind: JsdialogType) -> DialogKind {
    if kind == JsdialogType::CONFIRM {
        DialogKind::Confirm
    } else if kind == JsdialogType::PROMPT {
        DialogKind::Prompt
    } else {
        DialogKind::Alert
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_denied_without_prompt() {
        // Geolocation, clipboard, MIDI, an unknown future bit: no prompt.
        for bits in [256, 16, 8192, 1 << 30, 4 | 256] {
            assert_eq!(prompt_kinds(bits), None, "{bits}");
        }
        assert_eq!(
            prompt_kinds(4 | 4096),
            Some(vec![PermissionKind::Camera, PermissionKind::Microphone])
        );
    }

    #[test]
    fn engine_notifications_are_never_asked() {
        let notifications =
            sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_NOTIFICATIONS as u32;
        assert_eq!(prompt_kinds(notifications), None);
        let camera = sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32;
        assert_eq!(prompt_kinds(notifications | camera), None);
    }

    #[test]
    fn screen_capture_through_cef_is_never_asked() {
        assert_eq!(media_kinds(8), None);
        assert_eq!(media_kinds(2 | 8), None);
        assert_eq!(
            media_kinds(1 | 2),
            Some((vec![PermissionKind::Camera, PermissionKind::Microphone], 3))
        );
    }

    #[test]
    fn only_date_name_authority_are_passable() {
        assert_eq!(cert_error(-201), CertError::Date);
        assert_eq!(cert_error(-206), CertError::Final(-206));
        assert_eq!(cert_error(-150), CertError::Final(-150));
    }
}
