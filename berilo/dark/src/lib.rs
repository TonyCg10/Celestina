//! Dark mode: emulated color scheme, auto dark fallback, house CSS slot, the per-site
//! choice (dark, dimmed, original) and which pages Berilo dims.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use berilo_core::site::site_of;
use berilo_engine::seam::{CdpCall, EngineEvent, ViewId};
use url::Url;

/// Largest `oscuro.toml` read or written.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum DarkError {
    #[error("cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is larger than {MAX_FILE_BYTES} bytes")]
    TooLarge { path: PathBuf },
    #[error("cannot read {path}: line {line}")]
    Syntax { path: PathBuf, line: usize },
}

/// Layer 2: `Some(true)` forces Chromium's auto dark mode, `None` leaves it
/// cleared. `page_has_dark` is whether the page answers `prefers-color-scheme:
/// dark` itself; `None` means unknown, and then nothing is forced so a page
/// with its own dark theme is not darkened twice. The page bridge measures it.
pub fn needs_auto_dark(page_has_dark: Option<bool>) -> Option<bool> {
    match page_has_dark {
        Some(false) => Some(true),
        Some(true) | None => None,
    }
}

/// Layer 3: CSS fixes for sites the first two layers get wrong. Injected by
/// the page bridge, not here. No site has rules yet.
pub fn house_css(_site: &str) -> Option<&'static str> {
    None
}

/// The setting for sites without a choice of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Auto,
    /// Darkens pages that have a dark theme of their own too.
    Always,
    /// A page's own dark theme, else Berilo's dim over a light page.
    Dimmed,
    Off,
}

/// How one site is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteDark {
    Dark,
    /// The page as it is, under Berilo's dim.
    Dimmed,
    Original,
}

/// The sites with a choice of their own, one set per choice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sites {
    pub original: HashSet<String>,
    pub dimmed: HashSet<String>,
    pub dark: HashSet<String>,
}

impl Sites {
    pub fn of(&self, site: &str) -> Option<SiteDark> {
        if self.original.contains(site) {
            Some(SiteDark::Original)
        } else if self.dimmed.contains(site) {
            Some(SiteDark::Dimmed)
        } else {
            self.dark.contains(site).then_some(SiteDark::Dark)
        }
    }

    /// `None` leaves the site to the setting.
    fn set(&mut self, site: &str, choice: Option<SiteDark>) {
        for list in [&mut self.original, &mut self.dimmed, &mut self.dark] {
            list.remove(site);
        }
        let list = match choice {
            Some(SiteDark::Original) => &mut self.original,
            Some(SiteDark::Dimmed) => &mut self.dimmed,
            Some(SiteDark::Dark) => &mut self.dark,
            None => return,
        };
        list.insert(site.to_owned());
    }
}

#[derive(Debug, Default)]
struct ViewState {
    site: Option<String>,
    page_has_dark: Option<bool>,
    /// What was last sent: dark emulation on, and the auto dark override.
    sent: Option<(bool, Option<bool>)>,
}

#[derive(Debug)]
pub struct Dark {
    mode: Mode,
    sites: Sites,
    views: HashMap<ViewId, ViewState>,
}

impl Dark {
    pub fn new(on: bool, off_sites: HashSet<String>) -> Self {
        let sites = Sites {
            original: off_sites,
            ..Sites::default()
        };
        Self::with_sites(on, sites)
    }

    pub fn with_sites(on: bool, sites: Sites) -> Self {
        Self {
            mode: if on { Mode::Auto } else { Mode::Off },
            sites,
            views: HashMap::new(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.mode != Mode::Off
    }

    pub fn sites(&self) -> &Sites {
        &self.sites
    }

    /// The sites shown as they are.
    pub fn off_sites(&self) -> &HashSet<String> {
        &self.sites.original
    }

    /// What `site` is shown as: its choice, else what the setting amounts to.
    pub fn shown(&self, site: &str) -> SiteDark {
        self.sites.of(site).unwrap_or(match self.mode {
            Mode::Auto | Mode::Always => SiteDark::Dark,
            Mode::Dimmed => SiteDark::Dimmed,
            Mode::Off => SiteDark::Original,
        })
    }

    /// Whether Berilo dims the page in `view`. Under [`Mode::Dimmed`] a
    /// site without a choice is dimmed only once measured light.
    pub fn dimmed(&self, view: ViewId) -> bool {
        let Some(state) = self.views.get(&view) else {
            return false;
        };
        match state.site.as_deref().and_then(|s| self.sites.of(s)) {
            Some(choice) => choice == SiteDark::Dimmed,
            None => self.mode == Mode::Dimmed && state.page_has_dark == Some(false),
        }
    }

    /// Calls to send after `ev`: a new view, a committed URL.
    pub fn on_event(&mut self, ev: &EngineEvent) -> Vec<(ViewId, CdpCall)> {
        match ev {
            EngineEvent::Closed { view } => {
                self.views.remove(view);
                Vec::new()
            }
            EngineEvent::Url { view, url } => {
                let site = Url::parse(url).ok().and_then(|u| site_of(&u));
                let state = self.views.entry(*view).or_default();
                // Another site's measure says nothing about this page.
                if state.site != site {
                    state.page_has_dark = None;
                }
                state.site = site;
                self.apply(*view)
            }
            EngineEvent::Loading { view, .. } if !self.views.contains_key(view) => {
                self.views.insert(*view, ViewState::default());
                self.apply(*view)
            }
            _ => Vec::new(),
        }
    }

    /// The page's own dark support became known (see [`needs_auto_dark`]).
    pub fn set_page_theme(
        &mut self,
        view: ViewId,
        has_dark: Option<bool>,
    ) -> Vec<(ViewId, CdpCall)> {
        let state = self.views.entry(view).or_default();
        if state.page_has_dark == has_dark {
            return Vec::new();
        }
        state.page_has_dark = has_dark;
        self.apply(view)
    }

    pub fn set_mode(&mut self, mode: Mode) -> Vec<(ViewId, CdpCall)> {
        if mode == self.mode {
            return Vec::new();
        }
        self.mode = mode;
        self.reapply_all()
    }

    pub fn set_site(&mut self, site: &str, choice: Option<SiteDark>) -> Vec<(ViewId, CdpCall)> {
        self.sites.set(site, choice);
        self.reapply_all()
    }

    fn reapply_all(&mut self) -> Vec<(ViewId, CdpCall)> {
        let mut ids: Vec<ViewId> = self.views.keys().copied().collect();
        ids.sort();
        ids.into_iter().flat_map(|v| self.apply(v)).collect()
    }

    fn apply(&mut self, view: ViewId) -> Vec<(ViewId, CdpCall)> {
        let Some(state) = self.views.get_mut(&view) else {
            return Vec::new();
        };
        let choice = state.site.as_deref().and_then(|s| self.sites.of(s));
        let dark = match choice {
            Some(choice) => choice == SiteDark::Dark,
            None => self.mode != Mode::Off,
        };
        let auto = match (self.mode, choice) {
            _ if !dark => None,
            (Mode::Always, _) => Some(true),
            (Mode::Dimmed, None) => None,
            _ => needs_auto_dark(state.page_has_dark),
        };
        let want = (dark, auto);
        // Navigation can reset emulation, so a view already dark is re-sent.
        // A view never made dark and still off has nothing to clear.
        if !dark && matches!(state.sent, None | Some((false, None))) {
            state.sent = Some(want);
            return Vec::new();
        }
        state.sent = Some(want);
        vec![
            (view, CdpCall::EmulatedColorScheme { dark }),
            (view, CdpCall::AutoDarkMode { enabled: auto }),
        ]
    }

    /// Reads `oscuro.toml`; a missing file is the default (on, no site off).
    pub fn load(path: &Path) -> Result<Self, DarkError> {
        let io = |source| DarkError::Io {
            path: path.to_path_buf(),
            source,
        };
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::new(true, HashSet::new()))
            }
            Err(e) => return Err(io(e)),
        };
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(DarkError::TooLarge {
                path: path.to_path_buf(),
            });
        }
        let text = String::from_utf8_lossy(&bytes);
        let bad = |line| DarkError::Syntax {
            path: path.to_path_buf(),
            line,
        };
        let (mut on, mut sites) = (true, Sites::default());
        let mut list: Option<&mut HashSet<String>> = None;
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(open) = list.as_deref_mut() {
                if line == "]" {
                    list = None;
                    continue;
                }
                let item = line.trim_end_matches(',').trim();
                let s = item
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .filter(|s| !s.contains(['"', '\\']))
                    .ok_or_else(|| bad(i + 1))?;
                open.insert(s.to_owned());
            } else if let Some(v) = line.strip_prefix("on") {
                on = match v.trim().strip_prefix('=').map(str::trim) {
                    Some("true") => true,
                    Some("false") => false,
                    _ => return Err(bad(i + 1)),
                };
            } else {
                list = Some(match line.strip_suffix("= [").map(str::trim) {
                    Some("off_sites") => &mut sites.original,
                    Some("dim_sites") => &mut sites.dimmed,
                    Some("dark_sites") => &mut sites.dark,
                    _ => return Err(bad(i + 1)),
                });
            }
        }
        if list.is_some() {
            return Err(bad(text.lines().count()));
        }
        Ok(Self::with_sites(on, sites))
    }

    /// Writes a 0600 temp file beside `path`, syncs it, renames over `path`.
    pub fn save(&self, path: &Path) -> Result<(), DarkError> {
        let mut text = format!("on = {}\n", self.is_on());
        // An empty list of the newer choices is left out, so an older
        // Berilo still reads the file.
        for (name, list, always) in [
            ("off_sites", &self.sites.original, true),
            ("dim_sites", &self.sites.dimmed, false),
            ("dark_sites", &self.sites.dark, false),
        ] {
            if list.is_empty() && !always {
                continue;
            }
            let mut sites: Vec<&String> = list
                .iter()
                .filter(|s| !s.contains(['"', '\\', '\n']))
                .collect();
            sites.sort();
            text.push_str(&format!("{name} = [\n"));
            for s in sites {
                text.push_str(&format!("  \"{s}\",\n"));
            }
            text.push_str("]\n");
        }
        let io = |p: &Path, source| DarkError::Io {
            path: p.to_path_buf(),
            source,
        };
        berilo_core::store::write_private(path, text.as_bytes()).map_err(|e| io(path, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: ViewId = ViewId(1);

    fn url(u: &str) -> EngineEvent {
        EngineEvent::Url {
            view: V,
            url: u.to_owned(),
        }
    }

    /// A fake CDP: every call the module asks for is recorded.
    fn feed(d: &mut Dark, log: &mut Vec<(ViewId, CdpCall)>, ev: EngineEvent) {
        log.extend(d.on_event(&ev));
    }

    #[test]
    fn dark_reapplied_after_navigation() {
        let mut d = Dark::new(true, HashSet::new());
        let mut log = Vec::new();
        feed(&mut d, &mut log, url("https://example.com/a"));
        feed(&mut d, &mut log, url("https://example.com/b"));
        let dark_calls = log
            .iter()
            .filter(|(_, c)| *c == CdpCall::EmulatedColorScheme { dark: true })
            .count();
        assert_eq!(dark_calls, 2);
    }

    #[test]
    fn site_off_sends_no_override() {
        let off: HashSet<String> = ["https://example.com".to_owned()].into();
        let mut d = Dark::new(true, off);
        let mut log = Vec::new();
        feed(&mut d, &mut log, url("https://www.example.com/"));
        assert!(log.is_empty());
        // Leaving a dark site for an off one clears the emulation.
        feed(&mut d, &mut log, url("https://other.org/"));
        log.clear();
        feed(&mut d, &mut log, url("https://example.com/"));
        assert!(log.contains(&(V, CdpCall::EmulatedColorScheme { dark: false })));
        assert!(!log.iter().any(|(_, c)| matches!(
            c,
            CdpCall::AutoDarkMode {
                enabled: Some(true)
            } | CdpCall::EmulatedColorScheme { dark: true }
        )));
    }

    #[test]
    fn auto_dark_only_when_page_has_none() {
        let mut d = Dark::new(true, HashSet::new());
        let mut log = Vec::new();
        feed(&mut d, &mut log, url("https://example.com/"));
        log.clear();
        log.extend(d.set_page_theme(V, Some(false)));
        assert!(log.contains(&(
            V,
            CdpCall::AutoDarkMode {
                enabled: Some(true)
            }
        )));
        assert_eq!(needs_auto_dark(Some(true)), None);
        assert_eq!(needs_auto_dark(None), None);
    }

    #[test]
    fn new_view_and_global_off() {
        let mut d = Dark::new(true, HashSet::new());
        let mut log = Vec::new();
        feed(
            &mut d,
            &mut log,
            EngineEvent::Loading {
                view: V,
                loading: true,
                can_back: false,
                can_forward: false,
            },
        );
        assert!(log.contains(&(V, CdpCall::EmulatedColorScheme { dark: true })));
        let off = d.set_mode(Mode::Off);
        assert!(off.contains(&(V, CdpCall::EmulatedColorScheme { dark: false })));
        feed(&mut d, &mut log, EngineEvent::Closed { view: V });
        assert!(d.set_mode(Mode::Auto).is_empty());
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("berilo-dark-{}", std::process::id()));
        assert!(fs::create_dir_all(&dir).is_ok());
        let path = dir.join("oscuro.toml");
        let missing = Dark::load(&path);
        assert!(matches!(missing, Ok(ref d) if d.is_on() && d.off_sites().is_empty()));
        let d = Dark::new(false, ["https://a.com".to_owned()].into());
        assert!(d.save(&path).is_ok());
        let back = Dark::load(&path);
        assert!(
            matches!(back, Ok(ref b) if !b.is_on() && b.shown("https://a.com") == SiteDark::Original)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    const SITE: &str = "https://example.com";

    fn auto_forced(calls: &[(ViewId, CdpCall)]) -> bool {
        calls.iter().any(|(_, c)| {
            matches!(
                c,
                CdpCall::AutoDarkMode {
                    enabled: Some(true)
                }
            )
        })
    }

    #[test]
    fn a_dimmed_site_is_the_original_page_under_the_dim() {
        let mut d = Dark::new(true, HashSet::new());
        let mut log = Vec::new();
        feed(&mut d, &mut log, url("https://example.com/"));
        d.set_page_theme(V, Some(false));
        assert!(!d.dimmed(V));
        log = d.set_site(SITE, Some(SiteDark::Dimmed));
        assert!(log.contains(&(V, CdpCall::EmulatedColorScheme { dark: false })));
        assert!(!auto_forced(&log));
        assert!(d.dimmed(V));
        // The choice wins over every setting.
        for mode in [Mode::Always, Mode::Off, Mode::Dimmed] {
            assert!(!auto_forced(&d.set_mode(mode)));
            assert!(d.dimmed(V), "{mode:?}");
        }
        d.set_site(SITE, Some(SiteDark::Original));
        assert!(!d.dimmed(V));
    }

    #[test]
    fn the_dimmed_setting_dims_only_a_page_measured_light() {
        let mut d = Dark::new(true, HashSet::new());
        let mut log = Vec::new();
        d.set_mode(Mode::Dimmed);
        feed(&mut d, &mut log, url("https://example.com/"));
        assert!(log.contains(&(V, CdpCall::EmulatedColorScheme { dark: true })));
        assert_eq!(d.shown(SITE), SiteDark::Dimmed);
        assert!(!d.dimmed(V), "unmeasured");
        assert!(!auto_forced(&d.set_page_theme(V, Some(false))));
        assert!(d.dimmed(V));
        d.set_page_theme(V, Some(true));
        assert!(!d.dimmed(V), "its own dark theme");
        d.set_page_theme(V, Some(false));
        feed(&mut d, &mut log, url("https://other.org/"));
        assert!(!d.dimmed(V), "another site is unmeasured");
    }

    #[test]
    fn a_dark_choice_wins_over_the_dimmed_and_off_settings() {
        let mut d = Dark::new(true, HashSet::new());
        let mut log = Vec::new();
        feed(&mut d, &mut log, url("https://example.com/"));
        d.set_page_theme(V, Some(false));
        d.set_site(SITE, Some(SiteDark::Dark));
        for mode in [Mode::Dimmed, Mode::Off] {
            d.set_mode(mode);
            assert_eq!(d.shown(SITE), SiteDark::Dark);
            assert!(!d.dimmed(V), "{mode:?}");
        }
        assert!(auto_forced(&d.set_site(SITE, Some(SiteDark::Dark))));
    }

    #[test]
    fn the_newer_lists_are_written_only_when_used() {
        let dir = std::env::temp_dir().join(format!("berilo-dim-{}", std::process::id()));
        assert!(fs::create_dir_all(&dir).is_ok());
        let path = dir.join("oscuro.toml");
        assert!(Dark::new(true, HashSet::new()).save(&path).is_ok());
        let text = fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(text, "on = true\noff_sites = [\n]\n");
        let sites = Sites {
            dimmed: ["https://a.com".to_owned()].into(),
            dark: ["https://b.com".to_owned()].into(),
            ..Sites::default()
        };
        assert!(Dark::with_sites(true, sites.clone()).save(&path).is_ok());
        assert!(matches!(Dark::load(&path), Ok(ref d) if *d.sites() == sites));
        let _ = fs::remove_dir_all(&dir);
    }
}
