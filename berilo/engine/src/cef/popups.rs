//! Pop-ups that keep their opener (sign-ins): made windowless by CEF, held
//! until Berilo takes one for a tab or refuses it (threat model 5.5).

use cef::*;

use super::{client, page_rules, state};
use crate::seam::ViewId;

/// Pop-ups' ids start above any the engine gives the views it creates.
const FIRST_ID: u64 = 1 << 32;
/// Their keys among the views until CEF names the browser.
const PLACEHOLDER: i32 = -1_000_000;

/// Only web addresses, and the blank page a script fills in afterwards.
pub fn adoptable(url: &str) -> bool {
    url.is_empty()
        || url == "about:blank"
        || url.starts_with("https://")
        || url.starts_with("http://")
}

/// Sets up the pop-up `opener`'s page asked for. False: do not make it.
pub fn prepare(
    opener: i32,
    url: &str,
    info: &mut WindowInfo,
    client: &mut Option<Client>,
    extra: &mut Option<DictionaryValue>,
) -> bool {
    let placeholder = state::with(|s| {
        if s.popups_blocked {
            return None;
        }
        let from = s.views.get(&opener).filter(|v| !v.devtools)?;
        let (opener, size, session) = (from.id, from.size, from.session);
        s.popup_count = s.popup_count.wrapping_add(1) % 1_000_000;
        let id = ViewId(FIRST_ID + u64::from(s.popup_count));
        let placeholder = PLACEHOLDER - i32::try_from(s.popup_count).unwrap_or(0);
        s.views.insert(
            placeholder,
            state::ViewState {
                id,
                size,
                page: state::Pictures::default(),
                popup: state::Pictures::default(),
                popup_rect: None,
                url: String::new(),
                session,
                devtools: false,
            },
        );
        s.popups.push((opener, id, url.to_owned()));
        Some((placeholder, s.cpu_frames))
    })
    .flatten();
    let Some((placeholder, cpu_frames)) = placeholder else {
        return false;
    };
    info.windowless_rendering_enabled = 1;
    info.shared_texture_enabled = std::ffi::c_int::from(!cpu_frames);
    info.runtime_style = RuntimeStyle::ALLOY;
    *client = Some(client::new_client(placeholder));
    *extra = page_rules::extra_info();
    true
}

/// The pop-up `opener` asked for at `url`, waiting for its tab.
pub fn take(opener: ViewId, url: &str) -> Option<ViewId> {
    state::with(|s| {
        let at = s
            .popups
            .iter()
            .position(|(from, _, asked)| *from == opener && asked == url)?;
        Some(s.popups.remove(at).1)
    })
    .flatten()
}

/// The pop-ups nobody took.
pub fn unclaimed() -> Vec<ViewId> {
    state::with(|s| s.popups.drain(..).map(|(_, id, _)| id).collect()).unwrap_or_default()
}

pub fn is_popup(view: ViewId) -> bool {
    view.0 > FIRST_ID
}

pub fn refuse(view: ViewId) {
    state::with(|s| s.refused.push(view));
}

pub fn was_refused(view: ViewId) -> bool {
    state::with(|s| {
        let at = s.refused.iter().position(|id| *id == view)?;
        Some(s.refused.remove(at))
    })
    .flatten()
    .is_some()
}

/// Closes a pop-up's browser; the ordinary closing path tells Berilo.
pub fn shut(browser: &Browser) {
    if let Some(host) = browser.host() {
        host.close_browser(1);
    }
}
