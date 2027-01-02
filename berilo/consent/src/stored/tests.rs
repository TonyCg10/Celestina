//! The stored consents of each platform: accepted, rejected, unanswered and damaged. Made by hand in each platform's format, with no real person's ids.

use base64::{engine::general_purpose::STANDARD, Engine};

use super::*;

fn one(name: &str, value: &str) -> Stored {
    read([(name, value)])
}

fn one_trust_cookies(groups: &str) -> Stored {
    let value = format!(
        "isGpcEnabled=0&datestamp=Fri+Jan+01+2027&version=202401.1.0&isIABGlobal=false&hosts=&interactionCount=1&landingPath=NotLandingPage&groups={groups}&AwaitingReconsent=false"
    );
    read([
        ("OptanonConsent", value.as_str()),
        ("OptanonAlertBoxClosed", "2027-01-01T12:00:00.000Z"),
    ])
}

fn cookiebot_cookie(preferences: bool, statistics: bool, marketing: bool) -> String {
    format!("{{stamp:%27a,b:c==%27%2Cnecessary:true%2Cpreferences:{preferences}%2Cstatistics:{statistics}%2Cmarketing:{marketing}%2Cmethod:%27explicit%27%2Cver:1%2Cutc:1798800000000%2Cregion:%27es%27}}")
}

fn didomi_cookie(enabled: &str, disabled: &str, interest: &str) -> String {
    STANDARD.encode(format!(
        r#"{{"user_id":"0","version":2,"purposes":{{"enabled":[{enabled}],"disabled":[{disabled}]}},"vendors":{{"enabled":[],"disabled":["google"]}},"purposes_li":{{"enabled":[{interest}],"disabled":[]}}}}"#
    ))
}

fn cookie_information_cookie(approved: &str, denied: &str) -> String {
    format!("%7B%22website_uuid%22%3A%220%22%2C%22consents_approved%22%3A%5B{approved}%5D%2C%22consents_denied%22%3A%5B{denied}%5D%7D")
}

/// A TCF v2 core segment; `vendors` are the bits of its bit field.
fn tcf_string(features: u32, purposes: u32, interest: u32, vendors: &[u32]) -> String {
    let mut bits = Vec::new();
    let mut put = |number: u32, len: u32| bits.extend((0..len).rev().map(|i| number >> i & 1));
    put(2, 6);
    (0..4).for_each(|_| put(0, 18));
    put(0, 31);
    put(0, 31);
    put(features, 12);
    put(purposes, 24);
    put(interest, 24);
    put(0, 13);
    put(u32::try_from(vendors.len()).unwrap_or_default(), 16);
    put(0, 1);
    vendors.iter().for_each(|on| put(*on, 1));
    let raw: Vec<u8> = bits
        .chunks(8)
        .map(|byte| {
            byte.iter()
                .enumerate()
                .fold(0, |all, (i, bit)| all | (*bit as u8) << (7 - i))
        })
        .collect();
    format!(
        "{}.YAAAAAAAAAAA",
        STANDARD
            .encode(raw)
            .replace('+', "-")
            .replace('/', "_")
            .trim_end_matches('=')
    )
}

#[test]
fn stored_acceptance_is_failed() {
    let stored = [
        one_trust_cookies("C0001%3A1%2CC0002%3A1%2CC0003%3A1%2CC0004%3A1"),
        one("CookieConsent", &cookiebot_cookie(true, true, true)),
        one("didomi_token", &didomi_cookie(r#""cookies""#, "", "")),
        one(
            "CookieInformationConsent",
            &cookie_information_cookie(
                "%22cookie_cat_necessary%22%2C%22cookie_cat_marketing%22",
                "",
            ),
        ),
        one("euconsent-v2", &tcf_string(0, 0x00ff_ffff, 0, &[1, 1])),
    ];
    for (platform, stored) in [
        "OneTrust",
        "Cookiebot",
        "Didomi",
        "CookieInformation",
        "TCF",
    ]
    .into_iter()
    .zip(stored)
    {
        assert_eq!(stored, Stored::Accepted, "{platform}");
        let mut watch = crate::Watch::default();
        watch.hint(crate::Hint::Sent);
        while watch.read(stored).is_some() {}
        assert_eq!(
            watch.shown(),
            Some(crate::Notice::Failed { accepted: true }),
            "{platform}"
        );
    }
}

#[test]
fn a_rejection_is_read_on_each_platform() {
    assert_eq!(
        one_trust_cookies("C0001%3A1%2CC0002%3A0%2CC0003%3A0%2CC0004%3A0"),
        Stored::Rejected
    );
    assert_eq!(
        one("CookieConsent", &cookiebot_cookie(false, false, false)),
        Stored::Rejected
    );
    assert_eq!(
        one("didomi_token", &didomi_cookie("", r#""cookies""#, "")),
        Stored::Rejected
    );
    assert_eq!(
        one(
            "CookieInformationConsent",
            &cookie_information_cookie("%22cookie_cat_necessary%22", "%22cookie_cat_marketing%22"),
        ),
        Stored::Rejected
    );
    assert_eq!(
        one("euconsent-v2", &tcf_string(0, 0, 0, &[0, 0])),
        Stored::Rejected
    );
}

#[test]
fn one_optional_consent_is_an_acceptance() {
    assert_eq!(
        one_trust_cookies("C0001%3A1%2CC0002%3A0%2CC0004%3A1"),
        Stored::Accepted
    );
    assert_eq!(
        one("CookieConsent", &cookiebot_cookie(false, true, false)),
        Stored::Accepted
    );
    assert_eq!(
        one("euconsent-v2", &tcf_string(0, 0, 0, &[0, 1])),
        Stored::Accepted
    );
    assert_eq!(
        one("euconsent-v2", &tcf_string(1, 0, 0, &[0, 0])),
        Stored::Accepted
    );
    // One platform's rejection does not hide another's acceptance.
    let (rejected, accepted) = (
        cookiebot_cookie(false, false, false),
        tcf_string(0, 1, 0, &[]),
    );
    assert_eq!(
        read([
            ("CookieConsent", rejected.as_str()),
            ("euconsent-v2", accepted.as_str())
        ]),
        Stored::Accepted
    );
}

#[test]
fn what_does_not_say_clearly_is_no_rejection() {
    // OneTrust writes its groups before any answer.
    assert_eq!(
        one("OptanonConsent", "groups=C0001%3A1%2CC0002%3A0"),
        Stored::Unclear
    );
    assert_eq!(
        one_trust_cookies("C0001%3A1%2CC0002%3A0%2CBG7%3A1"),
        Stored::Unclear
    );
    assert_eq!(one_trust_cookies("C0001%3A1"), Stored::Unclear);
    assert_eq!(one_trust_cookies(""), Stored::Unclear);
    // Cookiebot outside its regions, and another library's cookie.
    assert_eq!(one("CookieConsent", "-1"), Stored::Unclear);
    assert_eq!(one("CookieConsent", "true"), Stored::Unclear);
    // On by legitimate interest.
    assert_eq!(
        one(
            "didomi_token",
            &didomi_cookie("", r#""cookies""#, r#""ads""#)
        ),
        Stored::Unclear
    );
    assert_eq!(
        one("euconsent-v2", &tcf_string(0, 0, 2, &[0])),
        Stored::Unclear
    );
    // The signature cannot say what the fields do not.
    assert_eq!(
        one(
            "CookieConsent",
            "{stamp:%27,preferences:false,statistics:false,marketing:false%27}"
        ),
        Stored::Unclear
    );
    assert_eq!(read([("session", "1")]), Stored::Nothing);
    assert_eq!(read([]), Stored::Nothing);
}

#[test]
fn damaged_and_endless_cookies_say_nothing_clear() {
    let whole = tcf_string(0, 0, 0, &[0; 40]);
    let names = [
        "OptanonConsent",
        "CookieConsent",
        "didomi_token",
        "CookieInformationConsent",
        "euconsent-v2",
        "eupubconsent-v2",
    ];
    let long = "A".repeat(VALUE_MAX + 1);
    let deep = STANDARD.encode("[".repeat(3000));
    for name in names {
        for value in [
            "",
            "%",
            "%ff%00",
            "{}",
            "e30=",
            "\u{e9}",
            "AAAA",
            long.as_str(),
            deep.as_str(),
        ] {
            assert_eq!(one(name, value), Stored::Unclear, "{name} {value:.20}");
        }
    }
    for end in 0..whole.find('.').unwrap_or_default() - 1 {
        assert_eq!(one("euconsent-v2", &whole[..end]), Stored::Unclear, "{end}");
    }
    let many = (0..COOKIES_MAX).map(|_| ("session", "1"));
    assert_eq!(
        read(many.chain([("euconsent-v2", whole.as_str())])),
        Stored::Nothing
    );
}
