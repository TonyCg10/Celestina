//! What a site stored as the person's answer (design 3.3): the consent cookies of OneTrust, Cookiebot, Didomi, CookieInformation and TCF, read from the cookie manager. The site writes them, so all of it is hostile and bounded.

use std::collections::BTreeMap;

use base64::{
    alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    Engine,
};
use serde_json::Value;
use url::form_urlencoded;

/// The cookies looked at, and the longest value read: a browser keeps no
/// cookie over 4096 bytes.
pub const COOKIES_MAX: usize = 512;
pub const VALUE_MAX: usize = 4096;

/// What the stored consent says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    /// No cookie Berilo knows.
    Nothing,
    /// One is there, and it does not say clearly: unread, unanswered yet, or
    /// with something on that Berilo cannot name.
    Unclear,
    /// Everything optional is off.
    Rejected,
    /// Something optional is on.
    Accepted,
}

/// The cookie OneTrust writes once the person, or the script, answered.
const ONE_TRUST_ANSWERED: &str = "OptanonAlertBoxClosed";

fn parser(name: &str) -> Option<fn(&str) -> Stored> {
    Some(match name {
        "OptanonConsent" => one_trust,
        "CookieConsent" => cookiebot,
        "didomi_token" => didomi,
        "CookieInformationConsent" => cookie_information,
        "euconsent-v2" | "eupubconsent-v2" => tcf,
        _ => return None,
    })
}

/// Whether [`read`] looks at a cookie of this name; no other need be copied.
pub fn is_known(name: &str) -> bool {
    name == ONE_TRUST_ANSWERED || parser(name).is_some()
}

/// Reads the consent among the cookies of the tab's site. One acceptance is
/// enough to say so; a rejection needs every known cookie to agree.
pub fn read<'a>(cookies: impl IntoIterator<Item = (&'a str, &'a str)>) -> Stored {
    let mut answered = None;
    let mut closed = false;
    let mut found = Vec::new();
    for (name, value) in cookies.into_iter().take(COOKIES_MAX) {
        if name == ONE_TRUST_ANSWERED {
            closed = true;
            continue;
        }
        let Some(parse) = parser(name) else { continue };
        let stored = if value.len() > VALUE_MAX {
            Stored::Unclear
        } else {
            parse(value)
        };
        if name == "OptanonConsent" {
            // Its groups are there before any answer, with the site's defaults.
            answered = Some(answered.unwrap_or(Stored::Nothing).max_with(stored));
        } else {
            found.push(stored);
        }
    }
    if let Some(stored) = answered {
        found.push(if closed { stored } else { Stored::Unclear });
    }
    found.into_iter().fold(Stored::Nothing, Stored::max_with)
}

impl Stored {
    /// The more cautious of two readings.
    fn max_with(self, other: Self) -> Self {
        let weight = |stored| match stored {
            Self::Nothing => 0,
            Self::Rejected => 1,
            Self::Unclear => 2,
            Self::Accepted => 3,
        };
        if weight(other) > weight(self) {
            other
        } else {
            self
        }
    }
}

/// `groups=C0001:1,C0002:0,…` inside a query string. `C0001` and the older
/// `1` are the strictly necessary group.
fn one_trust(value: &str) -> Stored {
    let Some((_, groups)) =
        form_urlencoded::parse(value.as_bytes()).find(|(key, _)| key == "groups")
    else {
        return Stored::Unclear;
    };
    let mut stored = Stored::Unclear;
    let mut odd = false;
    for group in groups.split(',').filter(|group| !group.is_empty()) {
        match group.rsplit_once(':') {
            Some(("C0001" | "1", _)) => {}
            Some((_, "0")) => stored = Stored::Rejected,
            Some(("C0002" | "C0003" | "C0004" | "C0005" | "2" | "3" | "4" | "5", "1")) => {
                return Stored::Accepted;
            }
            // A group of the site's own that is on: necessary or not, it does
            // not say.
            _ => odd = true,
        }
    }
    if odd {
        Stored::Unclear
    } else {
        stored
    }
}

/// `{stamp:'…',necessary:true,preferences:false,statistics:false,…}`: not
/// JSON, and the signature inside the quotes may hold anything.
fn cookiebot(value: &str) -> Stored {
    let text = percent(value);
    let Some(body) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) else {
        return Stored::Unclear;
    };
    let mut quoted = false;
    let fields: BTreeMap<&str, &str> = body
        .split(|c| {
            quoted ^= c == '\'';
            c == ',' && !quoted
        })
        .filter_map(|field| field.split_once(':'))
        .collect();
    let optional = ["preferences", "statistics", "marketing"].map(|name| fields.get(name).copied());
    if optional.contains(&Some("true")) {
        Stored::Accepted
    } else if optional == [Some("false"); 3] {
        Stored::Rejected
    } else {
        Stored::Unclear
    }
}

/// Base64 of JSON with the purposes and vendors that are `enabled` and
/// `disabled`. Those on by legitimate interest are no acceptance and no
/// rejection either.
fn didomi(value: &str) -> Stored {
    let Some(token) =
        bytes(&percent(value)).and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
    else {
        return Stored::Unclear;
    };
    let any = |of: &[&str], list: &str| {
        of.iter().any(|kind| {
            token[*kind][list]
                .as_array()
                .is_some_and(|all| !all.is_empty())
        })
    };
    if any(&["purposes", "vendors"], "enabled") {
        Stored::Accepted
    } else if any(&["purposes_li", "vendors_li"], "enabled")
        || !any(&["purposes", "vendors"], "disabled")
    {
        Stored::Unclear
    } else {
        Stored::Rejected
    }
}

/// JSON with the categories approved and denied.
fn cookie_information(value: &str) -> Stored {
    let Ok(consent) = serde_json::from_str::<Value>(&percent(value)) else {
        return Stored::Unclear;
    };
    let (Some(approved), Some(denied)) = (
        consent["consents_approved"].as_array(),
        consent["consents_denied"].as_array(),
    ) else {
        return Stored::Unclear;
    };
    if approved.iter().any(|name| name != "cookie_cat_necessary") {
        Stored::Accepted
    } else if denied.is_empty() {
        Stored::Unclear
    } else {
        Stored::Rejected
    }
}

/// The core segment of a TCF v2 string: special features, purposes and
/// vendors, by consent and by legitimate interest.
fn tcf(value: &str) -> Stored {
    let core = value.split('.').next().unwrap_or_default();
    let Some(bits) = bytes(core).map(Bits) else {
        return Stored::Unclear;
    };
    if bits.number(0, 6) != Some(2) {
        return Stored::Unclear;
    }
    let features = bits.number(140, 12);
    let purposes = bits.number(152, 24);
    let interest = bits.number(176, 24);
    let vendors = bits.vendors();
    match (features, purposes, interest, vendors) {
        (Some(0), Some(0), Some(0), Some(false)) => Stored::Rejected,
        (Some(0), Some(0), Some(_), Some(false)) => Stored::Unclear,
        (Some(_), Some(_), Some(_), Some(_)) => Stored::Accepted,
        _ => Stored::Unclear,
    }
}

struct Bits(Vec<u8>);

impl Bits {
    /// The `len` bits (32 at most) from `from`; `None` past the end.
    fn number(&self, from: usize, len: usize) -> Option<u32> {
        (from..from + len).try_fold(0, |number, at| {
            let byte = self.0.get(at / 8)?;
            Some(number << 1 | u32::from(byte >> (7 - at % 8) & 1))
        })
    }

    /// Whether any vendor has consent: a bit field, or a list of ranges,
    /// where one entry is already a vendor.
    fn vendors(&self) -> Option<bool> {
        let highest = self.number(213, 16)? as usize;
        if self.number(229, 1)? == 1 {
            return Some(self.number(230, 12)? > 0);
        }
        (230..230 + highest).try_fold(false, |any, at| Some(any | (self.number(at, 1)? == 1)))
    }
}

/// Percent-decoded text; bytes that are no text become marks no parser takes.
fn percent(value: &str) -> String {
    percent_encoding::percent_decode_str(value)
        .decode_utf8_lossy()
        .into_owned()
}

/// Base64 of either alphabet, padded or not.
fn bytes(value: &str) -> Option<Vec<u8>> {
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &alphabet::URL_SAFE,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    LENIENT
        .decode(value.replace('+', "-").replace('/', "_"))
        .ok()
}

#[cfg(test)]
mod tests;
