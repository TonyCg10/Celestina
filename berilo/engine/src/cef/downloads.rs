//! Downloads and file choosers (threat model 5.6): CEF's download is held
//! until Berilo names a reserved file, cancelled otherwise; a URL the
//! malware filter names never starts; a page's file input waits for the
//! portal's answer.

use std::{
    collections::HashSet,
    sync::{Arc, OnceLock},
};

use cef::*;

use super::{requests, requests::Held, state};
use crate::seam::{ChooserMode, DownloadId, DownloadState, EngineEvent, Request};

/// Berilo's malware check: `true` stops a download of that URL before it
/// starts. Set once at start; absent, nothing is stopped here.
pub type DownloadFilter = Arc<dyn Fn(&str) -> bool + Send + Sync>;

static FILTER: OnceLock<DownloadFilter> = OnceLock::new();

pub fn set_filter(filter: DownloadFilter) {
    let _ = FILTER.set(filter);
}

fn blocked(url: &str) -> bool {
    FILTER.get().is_some_and(|filter| filter(url))
}

/// Tells whoever asked for `url` that no request comes for it.
fn refused(browser: Option<&mut Browser>, url: String) {
    state::emit(super::client::id(browser), |view| {
        EngineEvent::DownloadRefused { view, url }
    });
}

/// Download state the UI thread keeps: what Berilo allowed, what it denied,
/// and the callback that cancels each running one.
#[derive(Default)]
pub struct Downloads {
    pub allowed: HashSet<u32>,
    pub denied: HashSet<u32>,
    /// Admitted and then cancelled by the person: their end is still
    /// reported, once. A download that was refused reports nothing.
    stopped: HashSet<u32>,
    pub cancel: std::collections::HashMap<u32, DownloadItemCallback>,
}

/// Cancels download `id` now if CEF gave its callback already, else at its
/// next update.
pub fn cancel(id: DownloadId) {
    let callback = state::with(|s| {
        if s.downloads.allowed.remove(&id.0) {
            s.downloads.stopped.insert(id.0);
        }
        s.downloads.denied.insert(id.0);
        s.downloads.cancel.remove(&id.0)
    })
    .flatten();
    if let Some(callback) = callback {
        callback.cancel();
    }
}

fn text(value: CefStringUserfree) -> String {
    CefString::from(&value).to_string()
}

fn total(bytes: i64) -> Option<u64> {
    u64::try_from(bytes).ok().filter(|&n| n > 0)
}

wrap_download_handler! {
    pub struct DownloadsHandler;

    impl DownloadHandler {
        fn can_download(
            &self,
            browser: Option<&mut Browser>,
            url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            let url = url.map(|u| u.to_string()).unwrap_or_default();
            if blocked(&url) {
                tracing::info!("a download from a listed host was stopped");
                refused(browser, url);
                return 0;
            }
            1
        }

        fn on_before_download(
            &self,
            browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            // Handled always: CEF's default would show Chrome's own UI.
            let (Some(item), Some(callback)) = (download_item, callback) else {
                return 1;
            };
            let id = item.id();
            let url = text(item.url());
            let original_url = text(item.original_url());
            if blocked(&url) || blocked(&original_url) {
                state::with(|s| s.downloads.denied.insert(id));
                refused(browser, original_url);
                return 1;
            }
            let request = Request::Download {
                id: DownloadId(id),
                url,
                original_url,
                suggested_name: suggested_name.map(|n| n.to_string()).unwrap_or_default(),
                mime: text(item.mime_type()),
                total: total(item.total_bytes()),
            };
            requests::hold(super::client::id(browser), request, Held::Download(callback.clone(), id));
            1
        }

        fn on_download_updated(
            &self,
            browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let id = item.id();
            let (allowed, denied) = state::with(|s| {
                (s.downloads.allowed.contains(&id), s.downloads.denied.contains(&id))
            })
            .unwrap_or((false, true));
            let finished = item.is_complete() != 0 || item.is_canceled() != 0 || item.is_interrupted() != 0;
            if denied {
                if let Some(callback) = callback {
                    if !finished {
                        callback.cancel();
                    }
                }
                if finished {
                    let stopped = state::with(|s| {
                        s.downloads.denied.remove(&id);
                        s.downloads.stopped.remove(&id)
                    });
                    // The row and its notice hear of the end.
                    if stopped != Some(true) {
                        return;
                    }
                    let state = denied_end(item.is_complete() != 0, || text(item.full_path()));
                    let received = u64::try_from(item.received_bytes()).unwrap_or(0);
                    let total = total(item.total_bytes());
                    state::emit(super::client::id(browser), |view| EngineEvent::Download {
                        view,
                        id: DownloadId(id),
                        received,
                        total,
                        state,
                    });
                }
                return;
            }
            if !allowed {
                return;
            }
            let state = if item.is_complete() != 0 {
                DownloadState::Done(text(item.full_path()).into())
            } else if item.is_canceled() != 0 {
                DownloadState::Cancelled
            } else if item.is_interrupted() != 0 {
                DownloadState::Failed
            } else {
                DownloadState::Running
            };
            state::with(|s| {
                if finished {
                    s.downloads.allowed.remove(&id);
                    s.downloads.cancel.remove(&id);
                } else if let Some(callback) = callback {
                    s.downloads.cancel.insert(id, callback.clone());
                }
            });
            let received = u64::try_from(item.received_bytes()).unwrap_or(0);
            let total = total(item.total_bytes());
            state::emit(super::client::id(browser), |view| EngineEvent::Download {
                view,
                id: DownloadId(id),
                received,
                total,
                state,
            });
        }
    }
}

/// How a denied download ended. One that was whole before the cancel reached
/// it is `Done`, so it is still classified like any other file.
fn denied_end(complete: bool, path: impl FnOnce() -> String) -> DownloadState {
    if complete {
        DownloadState::Done(path().into())
    } else {
        DownloadState::Cancelled
    }
}

/// The page's accept list: MIME types and extensions, as hints.
fn accepts(list: Option<&mut CefStringList>) -> Vec<String> {
    super::strings(list, 64)
        .into_iter()
        .map(|s| s.chars().take(64).collect())
        .collect()
}

wrap_dialog_handler! {
    pub struct Choosers;

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            browser: Option<&mut Browser>,
            mode: FileDialogMode,
            title: Option<&CefString>,
            default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else { return 1 };
            let mode = if mode == FileDialogMode::OPEN_MULTIPLE {
                ChooserMode::OpenMany
            } else if mode == FileDialogMode::OPEN_FOLDER {
                ChooserMode::OpenFolder
            } else if mode == FileDialogMode::SAVE {
                ChooserMode::Save
            } else {
                ChooserMode::Open
            };
            // Only a name: a page never picks the folder a save starts in.
            let default_name = default_file_path
                .map(|p| p.to_string())
                .and_then(|p| p.rsplit('/').next().map(str::to_owned))
                .unwrap_or_default();
            let request = Request::FileChooser {
                mode,
                title: title.map(|t| t.to_string()).unwrap_or_default().chars().take(200).collect(),
                default_name,
                accept: accepts(accept_filters),
            };
            requests::hold(super::client::id(browser), request, Held::Files(callback.clone()));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{denied_end, DownloadState};

    #[test]
    fn a_denied_download_reports_its_end() {
        assert_eq!(denied_end(false, String::new), DownloadState::Cancelled);
        assert_eq!(
            denied_end(true, || "/tmp/a.iso".to_owned()),
            DownloadState::Done("/tmp/a.iso".into())
        );
    }
}
