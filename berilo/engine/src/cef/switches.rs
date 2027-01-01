//! The engine's command line and preferences (threat model 4.2): what the
//! browser process is given, what no process may ever carry, and the profile
//! preferences that turn off everything that fetches without being asked.

use crate::policy::{AutoplayPolicy, Policy, WebRtcPolicy};

/// Switches set in `OnBeforeCommandLineProcessing` for the browser process.
pub const PRODUCTION: &[(&str, Option<&str>)] = &[
    ("disable-background-networking", None),
    ("disable-component-update", None),
    ("disable-sync", None),
    ("disable-default-apps", None),
    ("no-first-run", None),
    ("disable-domain-reliability", None),
    ("metrics-recording-only", None),
    ("disable-field-trial-config", None),
    ("disable-breakpad", None),
    ("no-pings", None),
    // The one feature turned on: it makes Chromium read `media.block_autoplay`,
    // so sound without a gesture is a live setting instead of a switch.
    ("enable-features", Some("AutoplayDisableSettings")),
    // The second half of the list is what `idle_makes_no_network_request`
    // caught on CEF 158 (2026-12-20): network time, Google's AI Mode
    // eligibility and the translate ranker model, all fetched on an idle
    // `about:blank`. `FedCm` and digital credentials are off because their
    // dialogs need a Chrome window: asked for by a page, they ended the
    // browser process.
    // `FileChooserMinWindowSize` cancels a page's file dialog in a view without
    // a window before Berilo hears of it.
    (
        "disable-features",
        Some(
            "OptimizationHints,MediaRouter,DialMediaRouteProvider,Translate,\
             SegmentationPlatform,HistoryEmbeddings,Prerender2,PushMessaging,\
             NetworkTimeServiceQuerying,PreconnectToSearch,LoadingPredictorPrefetch,\
             LoadingPredictorUseOptimizationGuide,AimEnabled,AimServerEligibilityEnabled,\
             AimServerRequestOnStartupEnabled,TranslateRankerQuery,TranslateRankerEnforcement,\
             FedCm,WebIdentityDigitalCredentials,WebIdentityDigitalCredentialsCreation,FileChooserMinWindowSize",
        ),
    ),
];

/// Switches no process of Berilo may carry (`no_forbidden_switches`).
pub const FORBIDDEN: &[&str] = &[
    "no-sandbox",
    "disable-gpu-sandbox",
    "disable-seccomp-filter-sandbox",
    "disable-setuid-sandbox",
    "disable-namespace-sandbox",
    "no-zygote",
    "single-process",
    "in-process-gpu",
    "disable-site-isolation-trials",
    "renderer-process-limit",
    "disable-web-security",
    "allow-running-insecure-content",
    "ignore-certificate-errors",
    "ignore-certificate-errors-spki-list",
    "allow-file-access-from-files",
    "unsafely-treat-insecure-origin-as-secure",
    "use-fake-ui-for-media-stream",
    "use-fake-device-for-media-stream",
    "remote-debugging-port",
    "remote-debugging-pipe",
    "remote-allow-origins",
    "enable-automation",
    "load-extension",
    "disable-popup-blocking",
    "enable-logging",
    "log-file",
    "js-flags",
    "host-resolver-rules",
    "proxy-server",
    "user-data-dir",
    "test-type",
    "disable-ipc-flooding-protection",
    "explicitly-allowed-ports",
    "auto-open-devtools-for-tabs",
];

/// The forbidden switches only the security harness may pass, from the test
/// binary; production code has no path that adds them.
pub const HARNESS_ONLY: &[&str] = &[
    "host-resolver-rules",
    "ignore-certificate-errors-spki-list",
    "use-fake-ui-for-media-stream",
    "use-fake-device-for-media-stream",
];

/// A preference value set on each profile's request context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pref<'a> {
    Bool(bool),
    Int(i32),
    Text(&'a str),
    List(&'a [&'a str]),
    /// A dictionary of texts.
    Texts(&'a [(&'a str, &'a str)]),
}

/// Preferences set on each profile; a name CEF refuses stops the start
/// (`prefs_all_accepted`).
pub const PREFERENCES: &[(&str, Pref)] = &[
    ("safebrowsing.enabled", Pref::Bool(false)),
    ("safebrowsing.enhanced", Pref::Bool(false)),
    ("credentials_enable_service", Pref::Bool(false)),
    ("profile.password_manager_leak_detection", Pref::Bool(false)),
    ("autofill.profile_enabled", Pref::Bool(false)),
    ("autofill.credit_card_enabled", Pref::Bool(false)),
    ("payments.can_make_payment_enabled", Pref::Bool(false)),
    ("search.suggest_enabled", Pref::Bool(false)),
    ("alternate_error_pages.enabled", Pref::Bool(false)),
    ("translate.enabled", Pref::Bool(false)),
    ("spellcheck.use_spelling_service", Pref::Bool(false)),
    (
        "url_keyed_anonymized_data_collection.enabled",
        Pref::Bool(false),
    ),
    ("signin.allowed", Pref::Bool(false)),
    ("enable_a_ping", Pref::Bool(false)),
    ("background_mode.enabled", Pref::Bool(false)),
    ("privacy_sandbox.m1.topics_enabled", Pref::Bool(false)),
    ("privacy_sandbox.m1.fledge_enabled", Pref::Bool(false)),
    (
        "privacy_sandbox.m1.ad_measurement_enabled",
        Pref::Bool(false),
    ),
];

/// The profile preferences a [`Policy`] decides, beside its resolver and
/// proxy.
pub fn policy_preferences(policy: &Policy) -> Vec<(&'static str, Pref<'static>)> {
    vec![
        (
            "net.network_prediction_options",
            // Always, or never.
            Pref::Int(if policy.preload { 0 } else { 2 }),
        ),
        (
            "webrtc.ip_handling_policy",
            Pref::Text(match policy.webrtc {
                WebRtcPolicy::PublicOnly => "default_public_interface_only",
                WebRtcPolicy::Hidden => "disable_non_proxied_udp",
                WebRtcPolicy::All => "default",
            }),
        ),
        // Without this Chromium gives a page `.local` names for them.
        (
            "webrtc.local_ips_allowed_urls",
            Pref::List(match policy.webrtc {
                WebRtcPolicy::All => &["*"],
                _ => &[],
            }),
        ),
        (
            "profile.cookie_controls_mode",
            // Off, or block third-party cookies.
            Pref::Int(i32::from(!policy.third_party_cookies)),
        ),
        (
            "media.block_autoplay",
            Pref::Bool(policy.autoplay != AutoplayPolicy::Sound),
        ),
        (
            "webkit.webprefs.minimum_font_size",
            Pref::Int(policy.min_font.clamp(0, 72)),
        ),
    ]
}

/// Preferences of [`PREFERENCES`] that CEF 158 does not register at all
/// (checked 2026-12-20: neither the profile nor the global manager has it;
/// CEF has no background mode). Absent is accepted for these only; once a
/// CEF registers one it is set like the rest.
pub const MAY_BE_ABSENT: &[&str] = &["background_mode.enabled"];

/// Environment variables removed before CEF starts (threat model 4.1 step 2).
pub const SCRUBBED_ENV: &[&str] = &[
    "SSLKEYLOGFILE",
    "CHROME_DEVEL_SANDBOX",
    "CHROME_LOG_FILE",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
];

/// The switch name of one command-line word (`--name=value` → `name`).
fn switch_name(word: &str) -> Option<&str> {
    let body = word.strip_prefix("--")?;
    Some(body.split_once('=').map_or(body, |(name, _)| name))
}

/// The forbidden switches a process's command line carries, `allowed`
/// excepted (the harness's own).
pub fn forbidden_in<'a>(cmdline: &'a [String], allowed: &[&str]) -> Vec<&'a str> {
    cmdline
        .iter()
        .filter_map(|word| switch_name(word))
        .filter(|name| FORBIDDEN.contains(name) && !allowed.contains(name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_switches_carry_nothing_forbidden() {
        for (name, _) in PRODUCTION {
            assert!(!FORBIDDEN.contains(name), "{name}");
        }
        for name in HARNESS_ONLY {
            assert!(FORBIDDEN.contains(name), "{name}");
        }
    }

    #[test]
    fn forbidden_switch_found_with_or_without_value() {
        let line: Vec<String> = [
            "/usr/lib/berilo",
            "--type=renderer",
            "--no-sandbox",
            "--remote-debugging-port=9222",
            "--host-resolver-rules=MAP * 127.0.0.1",
            "-no-zygote",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(
            forbidden_in(&line, &[]),
            vec!["no-sandbox", "remote-debugging-port", "host-resolver-rules"]
        );
        assert_eq!(
            forbidden_in(&line, HARNESS_ONLY),
            vec!["no-sandbox", "remote-debugging-port"]
        );
    }
}
