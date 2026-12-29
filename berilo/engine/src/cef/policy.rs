//! The person's policy written into Chromium (threat model 4.2 and 11): preferences of the global manager and of each profile, and what open views are told.

use std::{collections::BTreeMap, os::raw::c_int};

use cef::*;

use super::{state, switches, switches::Pref, CefEngine};
use crate::{
    policy::{AutoplayPolicy, Policy, ProxyPolicy, MAX_FRAME_RATE},
    seam::{DataSession, EngineError},
};

/// Runs in a page that may not play by itself: what plays before the
/// document had a gesture is paused, and `play()` refuses as Chromium's own
/// policy does for sound.
const AUTOPLAY_NEVER: &str = "(() => {\
    const idle = () => !(navigator.userActivation && navigator.userActivation.hasBeenActive);\
    const stop = (m) => { if (m instanceof HTMLMediaElement && idle()) m.pause(); };\
    for (const kind of ['play', 'playing']) document.addEventListener(kind, (e) => stop(e.target), true);\
    document.querySelectorAll('video,audio').forEach((m) => { if (!m.paused) stop(m); });\
    const play = HTMLMediaElement.prototype.play;\
    HTMLMediaElement.prototype.play = function () {\
      return idle() ? Promise.reject(new DOMException('play() needs a user gesture', 'NotAllowedError'))\
        : play.apply(this, arguments); };\
    })();";

/// The frame rate CEF is given.
pub(super) fn frame_rate(rate: u32) -> c_int {
    c_int::try_from(rate.clamp(1, MAX_FRAME_RATE)).unwrap_or(60)
}

/// Sets one preference; one that cannot be set counts only if it already
/// holds the value.
fn set_preference<M: ImplPreferenceManager>(manager: &M, name: &CefString, pref: Pref) -> bool {
    if manager.can_set_preference(Some(name)) != 1 {
        return manager
            .preference(Some(name))
            .is_some_and(|current| holds(&current, pref));
    }
    let Some(mut value) = value_create() else {
        return false;
    };
    let typed = match pref {
        Pref::Bool(on) => value.set_bool(c_int::from(on)),
        Pref::Int(n) => value.set_int(n),
        Pref::Text(text) => value.set_string(Some(&text.into())),
        Pref::List(items) => {
            let Some(mut list) = list_value_create() else {
                return false;
            };
            let all = (0..)
                .zip(items)
                .all(|(i, text)| list.set_string(i, Some(&(*text).into())) == 1);
            c_int::from(all && value.set_list(Some(&mut list)) == 1)
        }
        Pref::Texts(pairs) => {
            let Some(mut dict) = dictionary_value_create() else {
                return false;
            };
            let all = pairs.iter().all(|(key, text)| {
                dict.set_string(Some(&(*key).into()), Some(&(*text).into())) == 1
            });
            c_int::from(all && value.set_dictionary(Some(&mut dict)) == 1)
        }
    };
    // The C wrapper refuses a null error string, and the binding passes null
    // for an empty one: it starts non-empty.
    let mut error: CefString = " ".into();
    typed == 1 && manager.set_preference(Some(name), Some(&mut value), Some(&mut error)) == 1
}

/// Whether a preference's current value is `pref`.
fn holds(current: &Value, pref: Pref) -> bool {
    let is = |text: CefStringUserfree, wanted: &str| CefString::from(&text).to_string() == wanted;
    match pref {
        Pref::Bool(on) => current.get_type() == ValueType::BOOL && (current.bool() != 0) == on,
        Pref::Int(n) => current.get_type() == ValueType::INT && current.int() == n,
        Pref::Text(text) => current.get_type() == ValueType::STRING && is(current.string(), text),
        Pref::List(items) => current.list().is_some_and(|list| {
            list.size() == items.len() && (0..).zip(items).all(|(i, text)| is(list.string(i), text))
        }),
        Pref::Texts(pairs) => current.dictionary().is_some_and(|dict| {
            dict.size() == pairs.len()
                && pairs
                    .iter()
                    .all(|(key, text)| is(dict.string(Some(&(*key).into())), text))
        }),
    }
}

/// Sets preferences on `context`, or on the global manager for those only it
/// has (4.2).
pub(super) fn set_preferences(
    context: &RequestContext,
    preferences: &[(&'static str, Pref)],
) -> Result<(), EngineError> {
    let global = preference_manager_get_global();
    for (name, pref) in preferences {
        let name_cef: CefString = (*name).into();
        let done = if context.has_preference(Some(&name_cef)) == 1 {
            set_preference(context, &name_cef, *pref)
        } else if let Some(global) = global
            .as_ref()
            .filter(|g| g.has_preference(Some(&name_cef)) == 1)
        {
            set_preference(global, &name_cef, *pref)
        } else {
            switches::MAY_BE_ABSENT.contains(name)
        };
        if !done {
            return Err(EngineError::Preference((*name).to_owned()));
        }
    }
    Ok(())
}

fn with_proxy(policy: &Policy, set: impl FnOnce(Pref) -> bool) -> Result<(), EngineError> {
    let done = match &policy.proxy {
        ProxyPolicy::Direct => set(Pref::Texts(&[("mode", "direct")])),
        ProxyPolicy::System => set(Pref::Texts(&[("mode", "system")])),
        ProxyPolicy::Server(server) => set(Pref::Texts(&[
            ("mode", "fixed_servers"),
            ("server", server),
        ])),
    };
    done.then_some(())
        .ok_or_else(|| EngineError::Preference("proxy".to_owned()))
}

/// The resolver and the proxy of the browser itself, and the proxy of the
/// global request context, which the fetches of no page use
/// ([`super::fetch`]): it takes nothing from the global manager and would
/// follow the environment's proxy.
pub(super) fn apply_global(policy: &Policy) -> Result<(), EngineError> {
    let refused = |name: &str| EngineError::Preference(name.to_owned());
    let global = preference_manager_get_global().ok_or_else(|| refused("proxy"))?;
    with_proxy(policy, |pref| {
        set_preference(&global, &"proxy".into(), pref)
    })?;
    let context = request_context_get_global_context().ok_or_else(|| refused("proxy"))?;
    with_proxy(policy, |pref| {
        set_preference(&context, &"proxy".into(), pref)
    })?;
    let (mode, templates) = match policy.dns.template() {
        // "automatic" sends the first loads through the system resolver
        // while it still probes the provider (measured on CEF 158).
        Some(template) => ("secure", template),
        None => ("off", ""),
    };
    for (name, text) in [
        ("dns_over_https.templates", templates),
        ("dns_over_https.mode", mode),
    ] {
        if !set_preference(&global, &name.into(), Pref::Text(text)) {
            return Err(refused(name));
        }
    }
    Ok(())
}

/// What the policy decides for one profile.
pub(super) fn apply_profile(context: &RequestContext, policy: &Policy) -> Result<(), EngineError> {
    with_proxy(policy, |pref| {
        set_preference(context, &"proxy".into(), pref)
    })?;
    set_preferences(context, &switches::policy_preferences(policy))
}

/// A frame committed a document: what the policy runs in it.
pub(super) fn on_document(frame: &Frame, autoplay: AutoplayPolicy) {
    if autoplay == AutoplayPolicy::Never {
        frame.execute_java_script(Some(&AUTOPLAY_NEVER.into()), None, 0);
    }
}

/// Chromium's zoom level of a percentage: each level is a factor of 1.2.
fn level(percent: u32) -> f64 {
    (f64::from(percent.clamp(25, 500)) / 100.0).ln() / 1.2_f64.ln()
}

/// Gives the page at `url`, just committed in `browser` or open there, its
/// site's zoom or the policy's.
pub(super) fn zoom_page(browser: &Browser, url: &str) {
    let id = browser.identifier();
    let found = state::with(|s| {
        let session = s.views.get(&id)?.session?;
        let own = url::Url::parse(url)
            .ok()
            .and_then(|url| berilo_core::site::domain_of(&url))
            .and_then(|site| s.zooms.get(session)?.get(&site).copied());
        let context = s.contexts.get(session)?.clone();
        Some((own.unwrap_or(s.policy.zoom), context))
    })
    .flatten();
    let (Some((percent, context)), Some(host)) = (found, browser.host()) else {
        return;
    };
    let wanted = level(percent);
    if (host.zoom_level() - wanted).abs() < 0.001 {
        return;
    }
    host.set_zoom_level(wanted);
    // Chromium writes the host into the profile's preferences, a list of
    // visits no setting clears; Berilo's file is the only memory.
    let _ = set_preference(&context, &ZOOM_MEMORY.into(), Pref::Texts(&[]));
}

const ZOOM_MEMORY: &str = "partition.per_host_zoom_levels";

impl CefEngine {
    /// See [`crate::Engine::set_zooms`].
    pub fn set_zooms(&mut self, session: &DataSession, zooms: &BTreeMap<String, u32>) {
        state::with(|s| {
            if let Some(kept) = s.zooms.get_mut(session.index) {
                kept.clone_from(zooms);
            }
        });
        self.zoom_views();
    }

    fn zoom_views(&self) {
        for live in self.views.values() {
            if let Some(frame) = live.browser.main_frame() {
                let url = CefString::from(&frame.url()).to_string();
                zoom_page(&live.browser, &url);
            }
        }
    }

    /// The policy in force.
    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    /// Takes `policy` for every profile, open or not yet. Refused by CEF,
    /// the old one stays whole and the error says which preference.
    pub fn set_policy(&mut self, policy: &Policy) -> Result<(), EngineError> {
        if self.policy == *policy {
            return Ok(());
        }
        if let Err(error) = self.write(policy) {
            // The old values were accepted before.
            let _ = self.write(&self.policy);
            return Err(error);
        }
        let old = std::mem::replace(&mut self.policy, policy.clone());
        if old.clear_on_exit != policy.clear_on_exit {
            if !policy.clear_on_exit {
                crate::leftover::drop_all(&self.root);
            }
            for (dir, _) in &self.sessions {
                crate::leftover::set(dir, policy.clear_on_exit);
            }
        }
        state::with(|s| s.policy = policy.clone());
        if old.zoom != policy.zoom {
            self.zoom_views();
        }
        for live in self.views.values() {
            let Some(host) = live.browser.host() else {
                continue;
            };
            if old.frame_rate != policy.frame_rate && !live.hidden {
                host.set_windowless_frame_rate(frame_rate(policy.frame_rate));
            }
            if old.autoplay != policy.autoplay {
                let mut ids = CefStringList::new();
                live.browser.frame_identifiers(Some(&mut ids));
                for id in super::strings(Some(&mut ids), 1000) {
                    if let Some(frame) = live.browser.frame_by_identifier(Some(&id.as_str().into()))
                    {
                        on_document(&frame, policy.autoplay);
                    }
                }
            }
        }
        Ok(())
    }

    fn write(&self, policy: &Policy) -> Result<(), EngineError> {
        apply_global(policy)?;
        self.sessions
            .iter()
            .try_for_each(|(_, context)| apply_profile(context, policy))
    }
}
