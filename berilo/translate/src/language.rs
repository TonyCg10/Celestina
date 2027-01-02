//! The languages Berilo translates, and the one a page is in (E3): its `lang` attribute, or the
//! language read from its text when it has none or the text disagrees.

use std::fmt;

use whatlang::Lang as Read;

/// Characters of a page's text that are looked at.
const SAMPLE_MOST: usize = 4096;
/// Letters a text needs before its language is believed.
const LETTERS_LEAST: usize = 60;

/// A language of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lang(&'static str);

/// Every language of the catalogue, by code, with what the text reader calls
/// it; `None` for those it does not know.
const LANGS: [(&str, Option<Read>); 58] = [
    ("af", Some(Read::Afr)),
    ("ar", Some(Read::Ara)),
    ("az", Some(Read::Aze)),
    ("be", Some(Read::Bel)),
    ("bg", Some(Read::Bul)),
    ("bn", Some(Read::Ben)),
    ("bs", None),
    ("ca", Some(Read::Cat)),
    ("cs", Some(Read::Ces)),
    ("da", Some(Read::Dan)),
    ("de", Some(Read::Deu)),
    ("el", Some(Read::Ell)),
    ("en", Some(Read::Eng)),
    ("es", Some(Read::Spa)),
    ("et", Some(Read::Est)),
    ("eu", None),
    ("fa", Some(Read::Pes)),
    ("fi", Some(Read::Fin)),
    ("fr", Some(Read::Fra)),
    ("gl", None),
    ("gu", Some(Read::Guj)),
    ("he", Some(Read::Heb)),
    ("hi", Some(Read::Hin)),
    ("hr", Some(Read::Hrv)),
    ("hu", Some(Read::Hun)),
    ("id", Some(Read::Ind)),
    ("is", None),
    ("it", Some(Read::Ita)),
    ("ja", Some(Read::Jpn)),
    ("kn", Some(Read::Kan)),
    ("ko", Some(Read::Kor)),
    ("lt", Some(Read::Lit)),
    ("lv", Some(Read::Lav)),
    ("ml", Some(Read::Mal)),
    ("mr", Some(Read::Mar)),
    ("ms", None),
    ("nb", Some(Read::Nob)),
    ("nl", Some(Read::Nld)),
    ("pl", Some(Read::Pol)),
    ("pt", Some(Read::Por)),
    ("ro", Some(Read::Ron)),
    ("ru", Some(Read::Rus)),
    ("sk", Some(Read::Slk)),
    ("sl", Some(Read::Slv)),
    ("sq", None),
    ("sr", Some(Read::Srp)),
    ("sv", Some(Read::Swe)),
    ("ta", Some(Read::Tam)),
    ("te", Some(Read::Tel)),
    ("th", Some(Read::Tha)),
    ("tl", Some(Read::Tgl)),
    ("tr", Some(Read::Tur)),
    ("ug", None),
    ("uk", Some(Read::Ukr)),
    ("ur", Some(Read::Urd)),
    ("vi", Some(Read::Vie)),
    // The reader tells no script of Chinese from the other.
    ("zh-Hans", Some(Read::Cmn)),
    ("zh-Hant", Some(Read::Cmn)),
];

/// Languages the reader knows and the catalogue lacks: a page that names one
/// can still be overruled by its text.
const OTHERS: [(&str, Read); 21] = [
    ("ak", Read::Aka),
    ("am", Read::Amh),
    ("cy", Read::Cym),
    ("eo", Read::Epo),
    ("hy", Read::Hye),
    ("jv", Read::Jav),
    ("ka", Read::Kat),
    ("km", Read::Khm),
    ("la", Read::Lat),
    ("mk", Read::Mkd),
    ("my", Read::Mya),
    ("ne", Read::Nep),
    ("or", Read::Ori),
    ("pa", Read::Pan),
    ("si", Read::Sin),
    ("sn", Read::Sna),
    ("tk", Read::Tuk),
    ("uz", Read::Uzb),
    ("yi", Read::Yid),
    ("zh", Read::Cmn),
    ("zu", Read::Zul),
];

/// Languages the reader mistakes for one another: between two of a group the
/// page's word stands.
const ALIKE: [&[Read]; 5] = [
    &[Read::Nob, Read::Dan, Read::Swe],
    &[Read::Hrv, Read::Srp, Read::Slv],
    &[Read::Ces, Read::Slk],
    &[
        Read::Rus,
        Read::Ukr,
        Read::Bel,
        Read::Bul,
        Read::Mkd,
        Read::Srp,
    ],
    &[Read::Spa, Read::Por, Read::Cat],
];

impl Lang {
    pub const ENGLISH: Self = Self("en");
    pub const SPANISH: Self = Self("es");

    /// The language of the catalogue's own code, which is also what the rules
    /// file keeps.
    pub fn of(code: &str) -> Option<Self> {
        let found = LANGS.iter().find(|(c, _)| *c == code)?;
        Some(Self(found.0))
    }

    pub fn all() -> impl Iterator<Item = Self> {
        LANGS.iter().map(|(code, _)| Self(code))
    }

    pub fn code(self) -> &'static str {
        self.0
    }

    /// Whether pages can be translated into it.
    pub fn is_target(self) -> bool {
        self == Self::ENGLISH || crate::Route::between(Self::ENGLISH, self).is_some()
    }

    /// The language of a BCP 47 tag as pages write them (`en-US`, `pt_BR`,
    /// `zh-TW`, `iw`).
    pub fn from_tag(tag: &str) -> Option<Self> {
        let tag = Tag::read(tag)?;
        let code = match tag.primary.as_str() {
            "iw" => "he",
            "in" => "id",
            "no" | "nn" => "nb",
            "fil" => "tl",
            "zh" | "cmn" | "yue" if tag.traditional => "zh-Hant",
            "zh" | "cmn" => "zh-Hans",
            "yue" => "zh-Hant",
            other => other,
        };
        Self::of(code)
    }

    fn from_read(read: Read) -> Option<Self> {
        let found = LANGS.iter().find(|(_, r)| *r == Some(read))?;
        Some(Self(found.0))
    }
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

struct Tag {
    primary: String,
    traditional: bool,
}

impl Tag {
    fn read(tag: &str) -> Option<Self> {
        let tag = tag.trim();
        if tag.len() > 64 {
            return None;
        }
        let tag = tag.to_ascii_lowercase();
        let mut parts = tag.split(['-', '_']);
        let primary = parts.next()?.to_owned();
        let word = (2..=3).contains(&primary.len());
        if !word || !primary.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        // `und`, `mul` and `zxx` say that no language is named.
        if matches!(primary.as_str(), "und" | "mul" | "zxx") {
            return None;
        }
        let parts: Vec<&str> = parts.collect();
        let traditional = !parts.contains(&"hans")
            && parts
                .iter()
                .any(|p| matches!(*p, "hant" | "tw" | "hk" | "mo"));
        Some(Self {
            primary,
            traditional,
        })
    }

    /// What the text reader calls it, if it knows it.
    fn read_as(&self, lang: Option<Lang>) -> Option<Read> {
        match lang {
            Some(lang) => LANGS.iter().find(|(c, _)| *c == lang.0)?.1,
            None => OTHERS.iter().find(|(c, _)| *c == self.primary).map(|o| o.1),
        }
    }
}

/// The language read from `text`, when there is enough of it to believe.
fn read_text(text: &str) -> Option<Read> {
    let sample: String = text.chars().take(SAMPLE_MOST).collect();
    // A letter of these scripts says as much as a word of the others.
    let dense = |c: char| matches!(c, '\u{3040}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}');
    let letters = sample.chars().filter(|c| c.is_alphabetic());
    let weight: usize = letters.map(|c| if dense(c) { 4 } else { 1 }).sum();
    if weight < LETTERS_LEAST {
        return None;
    }
    whatlang::detect(&sample)
        .filter(whatlang::Info::is_reliable)
        .map(|info| info.lang())
}

/// The language of a page whose root element says `attribute` and whose text
/// starts as `text`. `None`: not known, or not one Berilo translates.
pub fn page_language(attribute: Option<&str>, text: &str) -> Option<Lang> {
    let read = read_text(text);
    let Some(tag) = attribute.and_then(Tag::read) else {
        return read.and_then(Lang::from_read);
    };
    let said = attribute.and_then(Lang::from_tag);
    let Some((read, known)) = read.zip(tag.read_as(said)) else {
        // Too little text, or a language the reader takes for another one.
        return said;
    };
    let alike = ALIKE
        .iter()
        .any(|group| group.contains(&read) && group.contains(&known));
    if read == known || alike {
        said
    } else {
        Lang::from_read(read)
    }
}

#[cfg(test)]
mod tests;
