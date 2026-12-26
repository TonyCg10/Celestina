//! Dark mode: emulated color scheme, auto dark fallback, house CSS slot, per-site switch.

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

#[derive(Debug, Default)]
struct ViewState {
    site: Option<String>,
    page_has_dark: Option<bool>,
    /// What was last sent: dark emulation on, and the auto dark override.
    sent: Option<(bool, Option<bool>)>,
}

#[derive(Debug)]
pub struct Dark {
    on: bool,
    /// Darkens pages that have a dark theme of their own too.
    force: bool,
    off_sites: HashSet<String>,
    views: HashMap<ViewId, ViewState>,
}

impl Dark {
    pub fn new(on: bool, off_sites: HashSet<String>) -> Self {
        Self {
            on,
            force: false,
            off_sites,
            views: HashMap::new(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn site_off(&self, site: &str) -> bool {
        self.off_sites.contains(site)
    }

    pub fn off_sites(&self) -> &HashSet<String> {
        &self.off_sites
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
                self.views.entry(*view).or_default().site = site;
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

    pub fn set_global(&mut self, on: bool) -> Vec<(ViewId, CdpCall)> {
        self.set_policy(on, self.force)
    }

    pub fn set_policy(&mut self, on: bool, force: bool) -> Vec<(ViewId, CdpCall)> {
        if (on, force) == (self.on, self.force) {
            return Vec::new();
        }
        self.on = on;
        self.force = force;
        self.reapply_all()
    }

    pub fn set_site(&mut self, site: &str, off: bool) -> Vec<(ViewId, CdpCall)> {
        if off {
            self.off_sites.insert(site.to_owned());
        } else {
            self.off_sites.remove(site);
        }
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
        let site_off = state
            .site
            .as_deref()
            .is_some_and(|s| self.off_sites.contains(s));
        let dark = self.on && !site_off;
        let auto = if dark && self.force {
            Some(true)
        } else if dark {
            needs_auto_dark(state.page_has_dark)
        } else {
            None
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
        let (mut on, mut off_sites) = (true, HashSet::new());
        let mut in_list = false;
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if in_list {
                if line == "]" {
                    in_list = false;
                    continue;
                }
                let item = line.trim_end_matches(',').trim();
                let s = item
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .filter(|s| !s.contains(['"', '\\']))
                    .ok_or_else(|| bad(i + 1))?;
                off_sites.insert(s.to_owned());
            } else if let Some(v) = line.strip_prefix("on") {
                on = match v.trim().strip_prefix('=').map(str::trim) {
                    Some("true") => true,
                    Some("false") => false,
                    _ => return Err(bad(i + 1)),
                };
            } else if line.strip_prefix("off_sites").map(str::trim) == Some("= [") {
                in_list = true;
            } else {
                return Err(bad(i + 1));
            }
        }
        if in_list {
            return Err(bad(text.lines().count()));
        }
        Ok(Self::new(on, off_sites))
    }

    /// Writes a 0600 temp file beside `path`, syncs it, renames over `path`.
    pub fn save(&self, path: &Path) -> Result<(), DarkError> {
        let mut sites: Vec<&String> = self
            .off_sites
            .iter()
            .filter(|s| !s.contains(['"', '\\', '\n']))
            .collect();
        sites.sort();
        let mut text = format!("on = {}\noff_sites = [\n", self.on);
        for s in sites {
            text.push_str(&format!("  \"{s}\",\n"));
        }
        text.push_str("]\n");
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
        let off = d.set_global(false);
        assert!(off.contains(&(V, CdpCall::EmulatedColorScheme { dark: false })));
        feed(&mut d, &mut log, EngineEvent::Closed { view: V });
        assert!(d.set_global(true).is_empty());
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
        assert!(matches!(back, Ok(ref b) if !b.is_on() && b.site_off("https://a.com")));
        let _ = fs::remove_dir_all(&dir);
    }
}
