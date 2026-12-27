//! AppStream catalog XML parser: components with package name or Flatpak ref,
//! bounded gzip reading, hostile-input limits.

use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use serde::{Deserialize, Serialize};

/// Largest decompressed catalog the parser reads. Flathub is ~54 MB today.
pub const MAX_XML_BYTES: u64 = 256 * 1024 * 1024;
/// Largest compressed catalog file read from disk.
pub const MAX_GZ_BYTES: u64 = 128 * 1024 * 1024;
/// Components one file may hold.
pub const MAX_COMPONENTS: usize = 200_000;
const MAX_DEPTH: usize = 48;
const MAX_ID: usize = 256;
const MAX_NAME: usize = 256;
const MAX_SUMMARY: usize = 1024;
const MAX_KEYWORD: usize = 64;
const MAX_KEYWORDS: usize = 64;
const MAX_CATEGORIES: usize = 32;
const MAX_PATH_FIELD: usize = 512;

/// Where a component's icon is, ready to hand to a toolkit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Icon {
    /// A pre-rendered file under the catalog's icon directory.
    File(PathBuf),
    /// A name in the icon theme.
    Stock(String),
    /// A URL; fetched on demand by whoever shows it.
    Remote(String),
}

/// One installable application as the catalog file describes it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub keywords: Vec<String>,
    pub categories: Vec<String>,
    pub icon: Option<Icon>,
    /// Distribution package that ships the application.
    pub package: Option<String>,
    /// Flatpak ref (`app/<id>/<arch>/<branch>`).
    pub flatpak_ref: Option<String>,
}

/// Why a catalog file could not be read.
#[derive(Debug)]
pub enum AppStreamError {
    Io(io::Error),
    Xml(String),
    /// The decompressed text passed [`MAX_XML_BYTES`].
    TooLarge,
    TooManyComponents,
    TooDeep,
    /// The document ended inside an element.
    Truncated,
}

impl std::fmt::Display for AppStreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read the catalog file: {e}"),
            Self::Xml(e) => write!(f, "malformed catalog XML: {e}"),
            Self::TooLarge => write!(f, "catalog is larger than {MAX_XML_BYTES} bytes"),
            Self::TooManyComponents => {
                write!(f, "catalog holds more than {MAX_COMPONENTS} components")
            }
            Self::TooDeep => write!(f, "catalog nests deeper than {MAX_DEPTH} elements"),
            Self::Truncated => write!(f, "catalog ends inside an element"),
        }
    }
}

impl std::error::Error for AppStreamError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for AppStreamError {
    fn from(e: io::Error) -> Self {
        // A limit hit inside the reader surfaces as this marker error.
        if e.kind() == io::ErrorKind::InvalidData && e.to_string() == LIMIT_MARK {
            Self::TooLarge
        } else {
            Self::Io(e)
        }
    }
}

const LIMIT_MARK: &str = "decompressed size limit";

/// Fails with a marker error instead of silently truncating at the limit.
struct Limited<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            // One more byte decides between "exactly the limit" and "over it".
            let mut probe = [0u8; 1];
            return match self.inner.read(&mut probe)? {
                0 => Ok(0),
                _ => Err(io::Error::new(io::ErrorKind::InvalidData, LIMIT_MARK)),
            };
        }
        let cap = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let n = self.inner.read(&mut buf[..cap])?;
        self.left -= n as u64;
        Ok(n)
    }
}

/// How a component's cached icon file name becomes a path.
#[derive(Debug, Clone)]
pub struct IconBase {
    /// Directory holding `<w>x<w>/<file>` (or `<origin>/<w>x<w>/<file>`).
    pub dir: PathBuf,
    /// Repo catalogs keep one icon directory per `origin=` of the file.
    pub per_origin: bool,
}

/// Reads a gzip catalog file.
///
/// # Errors
///
/// [`AppStreamError`] for a missing or oversized file, bad gzip or bad XML.
pub fn parse_gz_file(path: &Path, icons: &IconBase) -> Result<Vec<Component>, AppStreamError> {
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(AppStreamError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        )));
    }
    let gz = GzDecoder::new(file.take(MAX_GZ_BYTES));
    parse(
        BufReader::new(Limited {
            inner: gz,
            left: MAX_XML_BYTES,
        }),
        icons,
    )
}

/// Parses catalog XML. Components without a package or a ref are dropped.
///
/// # Errors
///
/// [`AppStreamError`] on malformed or truncated XML or a passed limit.
pub fn parse<R: BufRead>(input: R, icons: &IconBase) -> Result<Vec<Component>, AppStreamError> {
    let mut reader = Reader::from_reader(input);
    reader.config_mut().check_end_names = true;
    let mut buf = Vec::new();
    let mut st = State::default();
    let mut out = Vec::new();
    let mut origin: Option<String> = None;
    loop {
        buf.clear();
        let ev = reader.read_event_into(&mut buf).map_err(|e| match e {
            quick_xml::Error::Io(io) => {
                AppStreamError::from(io::Error::new(io.kind(), io.to_string()))
            }
            other => AppStreamError::Xml(other.to_string()),
        })?;
        match ev {
            Event::Start(e) => {
                if st.stack.len() >= MAX_DEPTH {
                    return Err(AppStreamError::TooDeep);
                }
                st.open(&e, &mut origin);
            }
            Event::Empty(e) => {
                st.open(&e, &mut origin);
                st.close(&mut out, icons, origin.as_deref())?;
            }
            Event::End(_) => st.close(&mut out, icons, origin.as_deref())?,
            Event::Text(t) => {
                if let Ok(s) = t.decode() {
                    st.text(&s);
                }
            }
            Event::CData(t) => {
                if let Ok(s) = t.decode() {
                    st.text(&s);
                }
            }
            Event::GeneralRef(r) => {
                if let Ok(name) = r.decode() {
                    if let Some(s) = quick_xml::escape::resolve_predefined_entity(&name) {
                        st.text(s);
                    } else if let Ok(Some(c)) = r.resolve_char_ref() {
                        let mut tmp = [0u8; 4];
                        st.text(c.encode_utf8(&mut tmp));
                    }
                }
            }
            Event::Eof => {
                return if st.stack.is_empty() {
                    Ok(out)
                } else {
                    Err(AppStreamError::Truncated)
                };
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Frame {
    name: Vec<u8>,
    localized: bool,
}

#[derive(Default)]
struct State {
    stack: Vec<Frame>,
    cur: Option<Draft>,
    text: String,
    capture: Option<Field>,
    icon_attrs: Option<(String, u32)>,
    bundle_flatpak: bool,
}

#[derive(Default)]
struct Draft {
    c: Component,
    icon_score: u32,
    skip_type: bool,
}

enum RawIcon {
    Cached { file: String, width: u32 },
    Stock(String),
    Remote(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Id,
    Name,
    Summary,
    Package,
    Category,
    Keyword,
    Icon,
    Bundle,
}

fn attr(e: &BytesStart<'_>, key: &str) -> Option<String> {
    let a = e.try_get_attribute(key).ok().flatten()?;
    a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
        .ok()
        .map(|v| v.into_owned())
}

impl State {
    fn open(&mut self, e: &BytesStart<'_>, origin: &mut Option<String>) {
        let name = e.local_name().as_ref().to_vec();
        let localized = e.try_get_attribute("xml:lang").ok().flatten().is_some();
        let depth = self.stack.len();
        self.text.clear();
        self.capture = None;
        if depth == 0 && name == b"components" {
            *origin = attr(e, "origin");
        }
        if depth == 1 && name == b"component" {
            let ty = attr(e, "type").unwrap_or_default();
            self.cur = Some(Draft {
                skip_type: !matches!(
                    ty.as_str(),
                    "" | "desktop-application"
                        | "desktop"
                        | "console-application"
                        | "web-application"
                ),
                ..Draft::default()
            });
        } else if depth >= 2 && self.cur.is_some() {
            let parent = self.stack[depth - 1].name.as_slice();
            let any_localized = localized || self.stack.iter().any(|f| f.localized);
            let field = match (depth, name.as_slice(), parent) {
                (2, b"id", _) => Some(Field::Id),
                (2, b"name", _) => Some(Field::Name),
                (2, b"summary", _) => Some(Field::Summary),
                (2, b"pkgname", _) => Some(Field::Package),
                (3, b"category", b"categories") => Some(Field::Category),
                (3 | 4, b"keyword", b"keywords") => Some(Field::Keyword),
                (2, b"icon", _) => {
                    self.icon_attrs = Some((
                        attr(e, "type").unwrap_or_default(),
                        attr(e, "width").and_then(|w| w.parse().ok()).unwrap_or(0),
                    ));
                    Some(Field::Icon)
                }
                (2, b"bundle", _) => {
                    self.bundle_flatpak = attr(e, "type").as_deref() == Some("flatpak");
                    Some(Field::Bundle)
                }
                _ => None,
            };
            if !any_localized {
                self.capture = field;
            }
        }
        self.stack.push(Frame { name, localized });
    }

    fn text(&mut self, s: &str) {
        let Some(field) = self.capture else { return };
        let cap = match field {
            Field::Id => MAX_ID,
            Field::Name | Field::Package => MAX_NAME,
            Field::Summary => MAX_SUMMARY,
            Field::Keyword | Field::Category => MAX_KEYWORD,
            Field::Icon | Field::Bundle => MAX_PATH_FIELD,
        };
        let room = cap.saturating_sub(self.text.len());
        if room == 0 {
            return;
        }
        let mut end = s.len().min(room);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.text.push_str(&s[..end]);
    }

    fn close(
        &mut self,
        out: &mut Vec<Component>,
        icons: &IconBase,
        origin: Option<&str>,
    ) -> Result<(), AppStreamError> {
        let Some(frame) = self.stack.pop() else {
            return Err(AppStreamError::Xml("unbalanced end tag".into()));
        };
        let depth = self.stack.len();
        let value = self.text.trim().to_string();
        if let (Some(field), Some(d)) = (self.capture.take(), self.cur.as_mut()) {
            self.text.clear();
            if !value.is_empty() {
                match field {
                    Field::Id => d.c.id = value,
                    Field::Name => d.c.name = value,
                    Field::Summary => d.c.summary = value,
                    Field::Package => d.c.package = Some(value),
                    Field::Category => {
                        if d.c.categories.len() < MAX_CATEGORIES {
                            d.c.categories.push(value);
                        }
                    }
                    Field::Keyword => {
                        if d.c.keywords.len() < MAX_KEYWORDS {
                            d.c.keywords.push(value);
                        }
                    }
                    Field::Icon => {
                        if let Some((kind, width)) = self.icon_attrs.take() {
                            let (score, raw) = match kind.as_str() {
                                "cached" => (
                                    1000 + width.min(128),
                                    RawIcon::Cached { file: value, width },
                                ),
                                "stock" => (500, RawIcon::Stock(value)),
                                "remote" => (100, RawIcon::Remote(value)),
                                _ => (0, RawIcon::Stock(String::new())),
                            };
                            if score > d.icon_score {
                                if let Some(icon) = resolve_icon(raw, icons, origin) {
                                    d.icon_score = score;
                                    d.c.icon = Some(icon);
                                }
                            }
                        }
                    }
                    Field::Bundle => {
                        if self.bundle_flatpak && d.c.flatpak_ref.is_none() {
                            d.c.flatpak_ref = Some(value);
                        }
                    }
                }
            }
        }
        if depth == 1 && frame.name == b"component" {
            if let Some(d) = self.cur.take() {
                let keep = !d.skip_type
                    && !d.c.id.is_empty()
                    && !d.c.name.is_empty()
                    && (d.c.package.is_some() || d.c.flatpak_ref.is_some());
                if keep {
                    if out.len() >= MAX_COMPONENTS {
                        return Err(AppStreamError::TooManyComponents);
                    }
                    out.push(d.c);
                }
            }
        }
        self.text.clear();
        self.capture = None;
        Ok(())
    }
}

/// A path part from the file must stay one plain directory or file name.
fn plain(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && !part.contains(['/', '\\', '\0'])
}

fn resolve_icon(raw: RawIcon, icons: &IconBase, origin: Option<&str>) -> Option<Icon> {
    match raw {
        RawIcon::Cached { file, width } => {
            // The painter reads PNG and SVG only; Arch ships JPEG XL, so the
            // same app's Flatpak icon or the theme's answers instead.
            let drawn = file.ends_with(".png") || file.ends_with(".svg");
            if !drawn || !plain(&file) || width == 0 {
                return None;
            }
            let mut p = icons.dir.clone();
            if icons.per_origin {
                let o = origin.filter(|o| plain(o))?;
                p.push(o);
            }
            p.push(format!("{width}x{width}"));
            p.push(file);
            Some(Icon::File(p))
        }
        RawIcon::Stock(n) if !n.is_empty() => Some(Icon::Stock(n)),
        RawIcon::Remote(u) if u.starts_with("https://") => Some(Icon::Remote(u)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> IconBase {
        IconBase {
            dir: PathBuf::from("/icons"),
            per_origin: true,
        }
    }

    fn parse_str(s: &str) -> Result<Vec<Component>, AppStreamError> {
        parse(s.as_bytes(), &base())
    }

    #[test]
    fn component_without_package_is_skipped() {
        let xml = r#"<components origin="o">
          <component type="desktop-application"><id>a.b</id><name>No pkg</name></component>
          <component type="desktop-application"><id>c.d</id><name>Has pkg</name><pkgname>cd</pkgname></component>
        </components>"#;
        let got = parse_str(xml).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].package.as_deref(), Some("cd"));
    }

    #[test]
    fn entities_and_localized_text() {
        let xml = r#"<components origin="o"><component type="desktop-application">
          <id>x</id><name>A &amp; B</name><name xml:lang="es">Y</name><summary>S &#233;</summary>
          <pkgname>x</pkgname>
          <keywords><keyword>one</keyword></keywords>
          <keywords xml:lang="es"><keyword>uno</keyword></keywords>
          <developer><name>Dev</name></developer>
        </component></components>"#;
        let c = &parse_str(xml).unwrap()[0];
        assert_eq!(c.name, "A & B");
        assert_eq!(c.summary, "S \u{e9}");
        assert_eq!(c.keywords, ["one"]);
    }

    #[test]
    fn truncated_xml_is_an_error_not_a_partial_catalog() {
        let xml = "<components><component type=\"desktop-application\"><id>x</id><name>X</na";
        assert!(parse_str(xml).is_err());
        let xml = "<components><component type=\"desktop-application\"><id>x</id>";
        assert!(matches!(parse_str(xml), Err(AppStreamError::Truncated)));
    }

    #[test]
    fn huge_field_is_cut_at_its_bound() {
        let big = "z".repeat(5 * 1024 * 1024);
        let xml = format!(
            "<components origin=\"o\"><component type=\"desktop-application\"><id>x</id><name>{big}</name>\
             <summary>{big}</summary><pkgname>x</pkgname></component></components>"
        );
        let c = &parse_str(&xml).unwrap()[0];
        assert_eq!(c.name.len(), MAX_NAME);
        assert_eq!(c.summary.len(), MAX_SUMMARY);
    }

    #[test]
    fn keyword_flood_is_bounded() {
        let kws = "<keyword>k</keyword>".repeat(10_000);
        let xml = format!(
            "<components origin=\"o\"><component><id>x</id><name>X</name><pkgname>x</pkgname>\
             <keywords>{kws}</keywords></component></components>"
        );
        assert_eq!(parse_str(&xml).unwrap()[0].keywords.len(), MAX_KEYWORDS);
    }

    #[test]
    fn deep_nesting_is_refused() {
        let xml = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
        assert!(matches!(parse_str(&xml), Err(AppStreamError::TooDeep)));
    }

    #[test]
    fn icon_prefers_cached_and_refuses_path_escapes() {
        let xml = r#"<components origin="orig"><component type="desktop-application">
          <id>x</id><name>X</name><pkgname>x</pkgname>
          <icon type="stock">xicon</icon>
          <icon type="cached" width="64">../evil.png</icon>
          <icon type="cached" width="128">x.png</icon>
        </component></components>"#;
        let c = &parse_str(xml).unwrap()[0];
        assert_eq!(
            c.icon,
            Some(Icon::File(PathBuf::from("/icons/orig/128x128/x.png")))
        );
        let xml = xml.replace("x.png", "../x.png");
        assert_eq!(
            parse_str(&xml).unwrap()[0].icon,
            Some(Icon::Stock("xicon".into()))
        );
    }

    #[test]
    fn runtime_components_are_skipped() {
        let xml = r#"<components><component type="runtime"><id>r</id><name>R</name><pkgname>r</pkgname></component></components>"#;
        assert!(parse_str(xml).unwrap().is_empty());
    }

    #[test]
    fn limited_reader_stops_a_bomb() {
        let mut r = Limited {
            inner: io::repeat(b'a'),
            left: 1000,
        };
        let mut sink = Vec::new();
        let e = r.read_to_end(&mut sink).unwrap_err();
        assert_eq!(
            AppStreamError::from(e).to_string(),
            AppStreamError::TooLarge.to_string()
        );
        assert_eq!(sink.len(), 1000);
    }

    #[test]
    fn limited_reader_allows_exactly_the_limit() {
        let mut r = Limited {
            inner: &b"abcd"[..],
            left: 4,
        };
        let mut sink = Vec::new();
        r.read_to_end(&mut sink).unwrap();
        assert_eq!(sink, b"abcd");
    }
}
