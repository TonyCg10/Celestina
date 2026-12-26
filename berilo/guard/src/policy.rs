//! The engine's policy as the person's settings ask for it (threat model 11, P1 to P7): the one place where a setting becomes something Chromium is told.

use berilo_engine::{
    AutoplayPolicy, HttpPolicy, PhishingPolicy, Policy, ProxyPolicy, SecureDns, WebRtcPolicy,
};
use berilo_settings::{
    Autoplay, Dns, FrameRate, HttpsOnly, OnExit, Phishing, Proxy, Settings, ThirdPartyCookies,
    WebRtc,
};

/// Frames a second when no screen tells its refresh rate.
const PLAIN_RATE: u32 = 60;

/// `screen_hz` is the refresh rate of the fastest screen, once known.
pub fn engine_policy(values: &Settings, screen_hz: Option<u32>) -> Policy {
    Policy {
        dns: match values.dns {
            Dns::Cloudflare => SecureDns::Cloudflare,
            Dns::Quad9 => SecureDns::Quad9,
            Dns::Mullvad => SecureDns::Mullvad,
            Dns::Own => SecureDns::Own(values.dns_template.clone()),
            Dns::System => SecureDns::System,
        },
        proxy: match values.proxy {
            Proxy::None => ProxyPolicy::Direct,
            Proxy::System => ProxyPolicy::System,
            Proxy::Manual => ProxyPolicy::Server(values.proxy_server.clone()),
        },
        webrtc: match values.webrtc {
            WebRtc::PublicOnly => WebRtcPolicy::PublicOnly,
            WebRtc::Hidden => WebRtcPolicy::Hidden,
            WebRtc::All => WebRtcPolicy::All,
        },
        http: match values.https_only {
            HttpsOnly::Ask => HttpPolicy::Ask,
            HttpsOnly::Never => HttpPolicy::Never,
            HttpsOnly::Allow => HttpPolicy::Allow,
        },
        phishing: match values.phishing {
            Phishing::Warn => PhishingPolicy::Warn,
            Phishing::Block => PhishingPolicy::Block,
            Phishing::Off => PhishingPolicy::Off,
        },
        preload: values.preload,
        third_party_cookies: values.third_party_cookies == ThirdPartyCookies::Allow,
        autoplay: match values.autoplay {
            Autoplay::Muted => AutoplayPolicy::Muted,
            Autoplay::Sound => AutoplayPolicy::Sound,
            Autoplay::Never => AutoplayPolicy::Never,
        },
        min_font: values.min_font.number(),
        clear_on_exit: values.on_exit == OnExit::Clear,
        zoom: values.zoom.number(),
        frame_rate: match values.frame_rate {
            FrameRate::Fps30 => 30,
            FrameRate::Fps60 => 60,
            FrameRate::Display => screen_hz.unwrap_or(PLAIN_RATE),
        },
    }
}

#[cfg(test)]
mod tests {
    use berilo_settings::{MinFont, Zoom};

    use super::*;

    fn with(change: impl FnOnce(&mut Settings)) -> Policy {
        let mut values = Settings::default();
        change(&mut values);
        engine_policy(&values, Some(144))
    }

    #[test]
    fn a_fresh_berilo_lowers_nothing() {
        let strict = Policy {
            dns: SecureDns::Cloudflare,
            ..Policy::default()
        };
        assert_eq!(engine_policy(&Settings::default(), None), strict);
    }

    #[test]
    fn each_setting_reaches_the_engine() {
        for (dns, want) in [
            (Dns::Quad9, SecureDns::Quad9),
            (Dns::Mullvad, SecureDns::Mullvad),
            (Dns::System, SecureDns::System),
            (Dns::Own, SecureDns::Own("https://r.example/q".into())),
        ] {
            let policy = with(|s| {
                s.dns = dns;
                s.dns_template = "https://r.example/q".into();
            });
            assert_eq!(policy.dns, want);
        }
        assert_eq!(with(|s| s.proxy = Proxy::System).proxy, ProxyPolicy::System);
        let manual = with(|s| {
            s.proxy = Proxy::Manual;
            s.proxy_server = "http://p.example:80".into();
        });
        assert_eq!(
            manual.proxy,
            ProxyPolicy::Server("http://p.example:80".into())
        );
        for (webrtc, want) in [
            (WebRtc::Hidden, WebRtcPolicy::Hidden),
            (WebRtc::All, WebRtcPolicy::All),
        ] {
            assert_eq!(with(|s| s.webrtc = webrtc).webrtc, want);
        }
        for (https, want) in [
            (HttpsOnly::Never, HttpPolicy::Never),
            (HttpsOnly::Allow, HttpPolicy::Allow),
        ] {
            assert_eq!(with(|s| s.https_only = https).http, want);
        }
        for (phishing, want) in [
            (Phishing::Block, PhishingPolicy::Block),
            (Phishing::Off, PhishingPolicy::Off),
        ] {
            assert_eq!(with(|s| s.phishing = phishing).phishing, want);
        }
        assert!(with(|s| s.preload = true).preload);
        assert!(with(|s| s.third_party_cookies = ThirdPartyCookies::Allow).third_party_cookies);
        for (autoplay, want) in [
            (Autoplay::Sound, AutoplayPolicy::Sound),
            (Autoplay::Never, AutoplayPolicy::Never),
        ] {
            assert_eq!(with(|s| s.autoplay = autoplay).autoplay, want);
        }
        assert_eq!(with(|s| s.min_font = MinFont::Px14).min_font, 14);
        assert_eq!(with(|s| s.zoom = Zoom::P125).zoom, 125);
        assert_eq!(with(|s| s.frame_rate = FrameRate::Fps30).frame_rate, 30);
        assert_eq!(with(|s| s.frame_rate = FrameRate::Display).frame_rate, 144);
        let unknown = Settings {
            frame_rate: FrameRate::Display,
            ..Settings::default()
        };
        assert_eq!(engine_policy(&unknown, None).frame_rate, 60);
    }

    #[test]
    fn clearing_at_exit_is_asked_of_the_engine_only_when_chosen() {
        assert!(!engine_policy(&Settings::default(), None).clear_on_exit);
        let values = Settings {
            on_exit: OnExit::Clear,
            ..Settings::default()
        };
        assert!(engine_policy(&values, None).clear_on_exit);
    }
}
