//! The model catalogue compiled into Berilo (`third-party/models/catalogue.tsv`, a dated snapshot of
//! Firefox's list), the one host its files come from, and the models a pair of languages needs.

use std::sync::OnceLock;

use url::Url;

use crate::Lang;

/// The only host a model is fetched from.
pub const HOST: &str = "firefox-settings-attachments.cdn.mozilla.net";
const FOLDER: &str = "main-workspace/translations-models/";
/// Largest file the catalogue may name.
const FILE_MOST: u64 = 128 * 1024 * 1024;
const TABLE: &str = include_str!("../third-party/models/catalogue.tsv");

/// What a file is to the translation engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Model,
    Lex,
    /// The vocabulary of both languages.
    Vocab,
    SourceVocab,
    TargetVocab,
}

impl Kind {
    fn read(word: &str) -> Option<Self> {
        Some(match word {
            "model" => Self::Model,
            "lex" => Self::Lex,
            "vocab" => Self::Vocab,
            "srcvocab" => Self::SourceVocab,
            "trgvocab" => Self::TargetVocab,
            _ => return None,
        })
    }

    fn word(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Lex => "lex",
            Self::Vocab => "vocab",
            Self::SourceVocab => "srcvocab",
            Self::TargetVocab => "trgvocab",
        }
    }
}

/// One file of a model. Only the catalogue makes one, so nothing else can be
/// asked of the engine's model fetch.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    kind: Kind,
    size: u64,
    sha256: [u8; 32],
    place: &'static str,
    /// The name it is kept under.
    kept_as: String,
}

impl File {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Its exact size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }

    pub fn url(&self) -> String {
        format!("https://{HOST}/{FOLDER}{}", self.place)
    }

    pub fn kept_as(&self) -> &str {
        &self.kept_as
    }

    #[cfg(test)]
    pub(crate) fn of_bytes(bytes: &[u8]) -> Self {
        use sha2::Digest;
        Self {
            kind: Kind::Model,
            size: bytes.len() as u64,
            sha256: sha2::Sha256::digest(bytes).into(),
            place: "test.bin",
            kept_as: "en-es-1.0-model.bin".to_owned(),
        }
    }
}

/// The files that translate one language into another; one of the two is
/// English.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    from: Lang,
    to: Lang,
    files: Vec<File>,
}

impl Model {
    pub fn from(&self) -> Lang {
        self.from
    }

    pub fn to(&self) -> Lang {
        self.to
    }

    pub fn files(&self) -> &[File] {
        &self.files
    }

    pub fn size(&self) -> u64 {
        self.files.iter().map(File::size).sum()
    }
}

/// Every model Berilo knows. Empty when the table compiled in is damaged,
/// which a test rules out.
pub fn models() -> &'static [Model] {
    static MODELS: OnceLock<Vec<Model>> = OnceLock::new();
    MODELS.get_or_init(|| read(TABLE).unwrap_or_default())
}

fn read(table: &'static str) -> Option<Vec<Model>> {
    let mut models: Vec<Model> = Vec::new();
    for line in table.lines().filter(|l| !l.starts_with('#')) {
        let mut cells = line.split('\t');
        let (from, to) = (Lang::of(cells.next()?)?, Lang::of(cells.next()?)?);
        let version = cells.next().filter(|v| plain(v))?;
        let kind = Kind::read(cells.next()?)?;
        let _name = cells.next()?;
        let size = cells.next()?.parse().ok().filter(|s| *s <= FILE_MOST)?;
        let sha256 = unhex(cells.next()?)?;
        let place = cells.next().filter(|p| plain(p))?;
        let file = File {
            kind,
            size,
            sha256,
            place,
            kept_as: format!("{from}-{to}-{version}-{}.bin", kind.word()),
        };
        match models.last_mut().filter(|m| (m.from, m.to) == (from, to)) {
            Some(model) => model.files.push(file),
            None => models.push(Model {
                from,
                to,
                files: vec![file],
            }),
        }
    }
    Some(models)
}

/// Whether `name` is one plain part of a path or an address: letters, digits,
/// `-`, `_` and dots that do not begin it.
fn plain(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    !name.is_empty() && !name.starts_with('.') && name.chars().all(fits)
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Whether the fetch of a model may go to `url`, its first address or the
/// one a redirect names: `https` on the one host, without credentials.
pub fn may_fetch(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str() == Some(HOST)
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// How a pair of languages is translated: with one model, or with two
/// through English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    first: &'static Model,
    second: Option<&'static Model>,
}

impl Route {
    /// `None` for a language into itself.
    pub fn between(from: Lang, to: Lang) -> Option<Self> {
        let model = |from, to| models().iter().find(|m| (m.from, m.to) == (from, to));
        if let Some(first) = model(from, to) {
            return Some(Self {
                first,
                second: None,
            });
        }
        if from == to {
            return None;
        }
        Some(Self {
            first: model(from, Lang::ENGLISH)?,
            second: Some(model(Lang::ENGLISH, to)?),
        })
    }

    pub fn from(&self) -> Lang {
        self.first.from
    }

    pub fn to(&self) -> Lang {
        self.second.unwrap_or(self.first).to
    }

    /// In the order the text goes through them.
    pub fn models(&self) -> impl Iterator<Item = &'static Model> {
        std::iter::once(self.first).chain(self.second)
    }

    pub fn files(&self) -> impl Iterator<Item = &'static File> {
        self.models().flat_map(Model::files)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_table_is_whole_and_goes_both_ways_with_english() {
        assert!(TABLE.len() < 100 * 1024);
        let models = models();
        assert_eq!(models.len(), 2 * (Lang::all().count() - 1));
        let mut names = BTreeSet::new();
        for model in models {
            assert!(model.from == Lang::ENGLISH || model.to == Lang::ENGLISH);
            let kinds: Vec<_> = model.files.iter().map(|f| f.kind).collect();
            let one = [Kind::Model, Kind::Lex, Kind::Vocab];
            let two = [Kind::Model, Kind::Lex, Kind::SourceVocab, Kind::TargetVocab];
            assert!(kinds == one || kinds == two, "{kinds:?}");
            for file in &model.files {
                assert!(file.size > 0 && may_fetch(&file.url()), "{}", file.url());
                assert!(names.insert(file.kept_as()), "{}", file.kept_as());
            }
        }
        for lang in Lang::all().filter(|l| *l != Lang::ENGLISH) {
            assert!(Route::between(lang, Lang::ENGLISH).is_some(), "{lang}");
            assert!(Route::between(Lang::ENGLISH, lang).is_some(), "{lang}");
        }
    }

    #[test]
    fn another_pair_goes_through_english() -> Result<(), &'static str> {
        let lang = |code| Lang::of(code).ok_or("no language");
        let (fr, es) = (lang("fr")?, lang("es")?);
        let route = Route::between(fr, es).ok_or("no route")?;
        let legs: Vec<_> = route.models().map(|m| (m.from, m.to)).collect();
        assert_eq!(legs, [(fr, Lang::ENGLISH), (Lang::ENGLISH, es)]);
        assert_eq!((route.from(), route.to()), (fr, es));
        let straight = Route::between(Lang::ENGLISH, es).ok_or("no route")?;
        assert_eq!(straight.models().count(), 1);
        assert_eq!(Route::between(es, es), None);
        assert_eq!(Route::between(Lang::ENGLISH, Lang::ENGLISH), None);
        Ok(())
    }

    #[test]
    fn other_host_redirect_is_refused() {
        assert!(may_fetch(&format!("https://{HOST}/other/place.bin")));
        for url in [
            "https://cdn.mozilla.net/x.bin",
            "https://firefox-settings-attachments.cdn.mozilla.net.example/x.bin",
            "https://example.org/firefox-settings-attachments.cdn.mozilla.net",
            "http://firefox-settings-attachments.cdn.mozilla.net/x.bin",
            "https://firefox-settings-attachments.cdn.mozilla.net:8443/x.bin",
            "https://u:p@firefox-settings-attachments.cdn.mozilla.net/x.bin",
            "https://127.0.0.1/x.bin",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!may_fetch(url), "{url}");
        }
    }

    #[test]
    fn a_damaged_table_gives_nothing() {
        for bad in [
            "en\tes\t1.0\tmodel\tn\t12\tabc\tp.bin",
            "en\txx\t1.0\tmodel\tn\t12\tabc\tp.bin",
            "en\tes",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
        // Neither the file's name nor its address leaves its folder.
        let line = |version: &str, place: &str| {
            let hash = "ab".repeat(32);
            let line = format!("en\tes\t{version}\tmodel\tn\t12\t{hash}\t{place}");
            read(Box::leak(line.into_boxed_str()))
        };
        assert!(line("2.1", "a-b_c.bin").is_some());
        for bad in ["../x", "/x", "..", "", "a/b", "a?b", "a%2fb", "a b"] {
            assert_eq!(line(bad, "p.bin"), None, "{bad}");
            assert_eq!(line("2.1", bad), None, "{bad}");
        }
    }
}
