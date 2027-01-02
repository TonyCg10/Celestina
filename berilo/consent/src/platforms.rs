//! The consent platforms whose frames Berilo answers in: the house list, matched by registrable domain.

use berilo_core::site::domain_of;
use url::Url;

/// Registrable domains that serve consent notices inside a frame and nothing
/// a page would use for anything else.
pub(crate) const PLATFORMS: &[&str] = &[
    "appconsent.io",
    "consentframework.com",
    "consentmanager.net",
    "contentpass.net",
    "cookiebot.com",
    "cookieinformation.com",
    "didomi.io",
    "evidon.com",
    "iubenda.com",
    "onetrust.com",
    "privacy-center.org",
    "privacy-mgmt.com",
    "privacymanager.io",
    "sp-prod.net",
    "trustarc.com",
    "truste.com",
    "usercentrics.eu",
];

/// A document that may get the script.
#[derive(Clone, Copy, Debug)]
pub enum Frame<'a> {
    /// The tab's own page.
    Top(&'a Url),
    /// A frame inside it, by its own address.
    Inner(&'a Url),
}

/// Whether the script runs there: the tab's page, and the frames of the
/// consent platforms. No other frame gets it.
pub fn runs_in(frame: Frame) -> bool {
    match frame {
        Frame::Top(url) => matches!(url.scheme(), "http" | "https"),
        Frame::Inner(url) => {
            url.scheme() == "https"
                && domain_of(url).is_some_and(|domain| PLATFORMS.contains(&domain.as_str()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inner(address: &str) -> Result<bool, url::ParseError> {
        Ok(runs_in(Frame::Inner(&Url::parse(address)?)))
    }

    #[test]
    fn ad_frames_get_no_script() -> Result<(), url::ParseError> {
        for address in [
            "https://googleads.g.doubleclick.net/pagead/ads",
            "https://tpc.googlesyndication.com/safeframe/1-0-40/html/container.html",
            "https://privacy-mgmt.com.ads.example/index.html",
            "https://notprivacy-mgmt.com/index.html",
            "https://ads.example/?u=https://cdn.privacy-mgmt.com/",
            "https://cdn.privacy-mgmt.com@ads.example/",
            "http://cdn.privacy-mgmt.com/index.html",
            "about:blank",
            "data:text/html,x",
        ] {
            assert!(!inner(address)?, "{address}");
        }
        Ok(())
    }

    #[test]
    fn a_platforms_frame_gets_it_under_any_of_its_hosts() -> Result<(), url::ParseError> {
        assert!(inner(
            "https://cdn.privacy-mgmt.com/index.html?message_id=1"
        )?);
        assert!(inner("https://consent-pref.trustarc.com/")?);
        assert!(inner("https://consentmanager.net./x")?);
        Ok(())
    }

    #[test]
    fn the_tabs_page_gets_it_and_berilos_own_do_not() -> Result<(), url::ParseError> {
        assert!(runs_in(Frame::Top(&Url::parse("https://a.example/")?)));
        assert!(!runs_in(Frame::Top(&Url::parse("chrome://version")?)));
        assert!(!runs_in(Frame::Top(&Url::parse("file:///tmp/a.html")?)));
        Ok(())
    }

    /// A public suffix on the list would match every site under it.
    #[test]
    fn every_platform_is_a_registrable_domain() -> Result<(), url::ParseError> {
        for platform in PLATFORMS {
            let url = Url::parse(&format!("https://a.b.{platform}/"))?;
            assert_eq!(domain_of(&url).as_deref(), Some(*platform));
        }
        Ok(())
    }
}
