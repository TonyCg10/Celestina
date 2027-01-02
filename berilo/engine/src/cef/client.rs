//! CEF's per-browser handlers: frames into pictures, the committed URL, title,
//! loading, cursor, popups, crashes and closes into [`EngineEvent`]s. Every
//! request a page makes that is not yet decided here is denied (chunk 9 and
//! 10 add the prompts).

use std::os::{fd::BorrowedFd, raw::c_int};

use cef::*;
use celestina_wayland::{
    dmabuf::{fourcc, Crop, DmabufFrame, DmabufPlane},
    egl::DmabufPicture,
};

use super::filters::Verdict;
use super::requests::{self, Held};
use super::state::{self, Pictures};
use crate::seam::{
    page_text, CertError, Cursor, EditState, EngineEvent, FetchId, PageMenu, Request,
    ResourceVerdict, FAVICON_MAX, MENU_TEXT_MAX, STATUS_MAX, TOOLTIP_MAX,
};

/// A dialog's message, origin and default text are cut to this many
/// characters before Berilo sees them.
const MAX_DIALOG_CHARS: usize = 4096;

/// The longest side a CPU frame may have, px (4.4's limit for GPU frames).
const MAX_CPU_SIDE: c_int = 16384;

pub(super) fn id(browser: Option<&mut Browser>) -> i32 {
    browser.map_or(0, |b| b.identifier())
}

fn cursor_of(kind: CursorType) -> Cursor {
    match kind {
        CursorType::HAND => Cursor::Pointer,
        CursorType::IBEAM | CursorType::VERTICALTEXT => Cursor::Text,
        CursorType::WAIT => Cursor::Wait,
        CursorType::PROGRESS => Cursor::Progress,
        CursorType::CROSS | CursorType::CELL => Cursor::Crosshair,
        CursorType::MOVE => Cursor::Move,
        CursorType::MIDDLEPANNING => Cursor::Grab,
        CursorType::NOTALLOWED | CursorType::NODROP => Cursor::NotAllowed,
        CursorType::HELP => Cursor::Help,
        CursorType::EASTRESIZE | CursorType::WESTRESIZE | CursorType::EASTWESTRESIZE => {
            Cursor::ResizeEw
        }
        CursorType::NORTHRESIZE | CursorType::SOUTHRESIZE | CursorType::NORTHSOUTHRESIZE => {
            Cursor::ResizeNs
        }
        CursorType::NORTHEASTRESIZE
        | CursorType::SOUTHWESTRESIZE
        | CursorType::NORTHEASTSOUTHWESTRESIZE => Cursor::ResizeNesw,
        CursorType::NORTHWESTRESIZE
        | CursorType::SOUTHEASTRESIZE
        | CursorType::NORTHWESTSOUTHEASTRESIZE => Cursor::ResizeNwse,
        CursorType::COLUMNRESIZE => Cursor::ResizeCol,
        CursorType::ROWRESIZE => Cursor::ResizeRow,
        CursorType::ZOOMIN => Cursor::ZoomIn,
        CursorType::ZOOMOUT => Cursor::ZoomOut,
        CursorType::NONE => Cursor::None,
        _ => Cursor::Default,
    }
}

/// Imports one GPU frame into `pictures`; false when it was dropped.
fn import(
    gl: &celestina_wayland::egl::GlHandle,
    pictures: &mut Pictures,
    info: &AcceleratedPaintInfo,
) -> bool {
    let count = usize::try_from(info.plane_count).unwrap_or(0);
    let Some(raw) = info.planes.get(..count) else {
        return false;
    };
    let planes: Vec<DmabufPlane<'_>> = raw
        .iter()
        .filter(|plane| plane.fd >= 0)
        .map(|plane| DmabufPlane {
            // SAFETY: CEF keeps every plane's fd open until the paint
            // callback returns, and the frame is dropped before that.
            fd: unsafe { BorrowedFd::borrow_raw(plane.fd) },
            offset: u32::try_from(plane.offset).unwrap_or(u32::MAX),
            stride: plane.stride,
        })
        .collect();
    let format = if info.format == ColorType::BGRA_8888 {
        fourcc::ARGB8888
    } else if info.format == ColorType::RGBA_8888 {
        fourcc::ABGR8888
    } else {
        return false;
    };
    let side = |px: c_int| u32::try_from(px).unwrap_or(0);
    let extra = &info.extra;
    let frame = DmabufFrame {
        width: side(extra.coded_size.width),
        height: side(extra.coded_size.height),
        fourcc: format,
        modifier: info.modifier,
        planes,
        visible: Crop {
            x: side(extra.visible_rect.x),
            y: side(extra.visible_rect.y),
            width: side(extra.visible_rect.width),
            height: side(extra.visible_rect.height),
        },
    };
    if pictures.gpu.is_none() {
        match DmabufPicture::new(gl) {
            Ok(picture) => pictures.gpu = Some(picture),
            Err(_) => return false,
        }
    }
    let Some(gpu) = pictures.gpu.as_mut() else {
        return false;
    };
    match gpu.update(&frame) {
        Ok(fresh) => {
            if fresh {
                pictures.generation += 1;
            }
            pictures.frames += 1;
            true
        }
        Err(_) => false,
    }
}

/// Copies a BGRA CPU frame into `pictures` as RGBA.
fn copy_cpu(pictures: &mut Pictures, bgra: &[u8], size: (u32, u32)) {
    let (mut rgba, _) = pictures.cpu.take().unwrap_or_default();
    rgba.clear();
    rgba.reserve(bgra.len());
    for px in bgra.chunks_exact(4) {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    pictures.cpu = Some((rgba, size));
    pictures.frames += 1;
}

wrap_render_handler! {
    pub struct Render;

    impl RenderHandler {
        fn start_dragging(
            &self,
            browser: Option<&mut Browser>,
            drag_data: Option<&mut DragData>,
            allowed_ops: DragOperationsMask,
            x: c_int,
            y: c_int,
        ) -> c_int {
            let (Some(browser), Some(data)) = (browser, drag_data) else {
                return 0;
            };
            c_int::from(super::drag::start(browser, data, allowed_ops, (x, y)))
        }

        fn update_drag_cursor(&self, browser: Option<&mut Browser>, operation: DragOperationsMask) {
            super::drag::update(id(browser), operation);
        }

        fn on_text_selection_changed(
            &self,
            browser: Option<&mut Browser>,
            selected_text: Option<&CefString>,
            _selected_range: Option<&Range>,
        ) {
            let text = selected_text
                .and_then(|t| page_text(&t.to_string(), MENU_TEXT_MAX))
                .unwrap_or_default();
            state::emit(id(browser), |view| EngineEvent::Selection { view, text });
        }

        fn view_rect(&self, browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            let Some(rect) = rect else { return };
            let browser = id(browser);
            let size = state::with(|s| s.views.get(&browser).map(|v| v.size)).flatten();
            let tall = state::with(|s| s.captures.tall(browser)).flatten();
            let (w, h) = size.map_or((1, 1), |s| (s.width, tall.unwrap_or(s.height)));
            rect.x = 0;
            rect.y = 0;
            rect.width = c_int::try_from(w.max(1)).unwrap_or(1);
            rect.height = c_int::try_from(h.max(1)).unwrap_or(1);
        }

        fn screen_info(&self, browser: Option<&mut Browser>, info: Option<&mut ScreenInfo>) -> c_int {
            let Some(info) = info else { return 0 };
            let browser = id(browser);
            let Some(size) = state::with(|s| s.views.get(&browser).map(|v| v.size)).flatten() else {
                return 0;
            };
            let side = |px: u32| c_int::try_from(px.max(1)).unwrap_or(1);
            info.device_scale_factor = size.scale;
            info.depth = 24;
            info.depth_per_component = 8;
            let height = state::with(|s| s.captures.tall(browser)).flatten().unwrap_or(size.height);
            info.rect = Rect { x: 0, y: 0, width: side(size.width), height: side(height) };
            info.available_rect = info.rect.clone();
            1
        }

        fn on_popup_show(&self, browser: Option<&mut Browser>, show: c_int) {
            let browser = id(browser);
            if show == 0 {
                state::with(|s| {
                    if let Some(v) = s.views.get_mut(&browser) {
                        v.popup_rect = None;
                        v.popup = Pictures::default();
                    }
                });
                state::emit(browser, |view| EngineEvent::Popup { view, rect: None });
            }
        }

        fn on_popup_size(&self, browser: Option<&mut Browser>, rect: Option<&Rect>) {
            let Some(rect) = rect else { return };
            let browser = id(browser);
            let (Ok(w), Ok(h)) = (u32::try_from(rect.width), u32::try_from(rect.height)) else {
                return;
            };
            let popup = (rect.x, rect.y, w, h);
            state::with(|s| {
                if let Some(v) = s.views.get_mut(&browser) {
                    v.popup_rect = Some(popup);
                }
            });
            state::emit(browser, |view| EngineEvent::Popup { view, rect: Some(popup) });
        }

        fn on_accelerated_paint(
            &self,
            browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            info: Option<&AcceleratedPaintInfo>,
        ) {
            let Some(info) = info else { return };
            let browser = id(browser);
            let popup = type_ == PaintElementType::POPUP;
            let height = u32::try_from(info.extra.visible_rect.height).unwrap_or(0);
            if !popup && super::capture::holds_frame(browser, height) {
                return;
            }
            let done = state::with(|s| {
                let gl = s.gl.clone()?;
                let view = s.views.get_mut(&browser)?;
                let pictures = if popup { &mut view.popup } else { &mut view.page };
                Some((view.id, import(&gl, pictures, info)))
            })
            .flatten();
            match done {
                Some((view, true)) => {
                    state::with(|s| s.events.push(EngineEvent::Frame { view, popup }));
                }
                Some((_, false)) => {
                    let first = state::with(|s| {
                        s.failures += 1;
                        s.failures == 1
                    });
                    if first == Some(true) {
                        tracing::warn!("a page frame did not import; the page shows nothing");
                    }
                }
                None => {}
            }
        }

        fn on_paint(
            &self,
            browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            buffer: *const u8,
            width: c_int,
            height: c_int,
        ) {
            if buffer.is_null() || !(1..=MAX_CPU_SIDE).contains(&width) || !(1..=MAX_CPU_SIDE).contains(&height) {
                return;
            }
            let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else { return };
            let len = (w as usize) * (h as usize) * 4;
            // SAFETY: CEF passes `width`×`height` BGRA pixels at `buffer`,
            // valid for the duration of this callback; the slice is copied
            // before it returns.
            let bgra = unsafe { std::slice::from_raw_parts(buffer, len) };
            let browser = id(browser);
            let popup = type_ == PaintElementType::POPUP;
            if !popup && super::capture::holds_frame(browser, h) {
                return;
            }
            let view = state::with(|s| {
                let view = s.views.get_mut(&browser)?;
                let pictures = if popup { &mut view.popup } else { &mut view.page };
                copy_cpu(pictures, bgra, (w, h));
                Some(view.id)
            })
            .flatten();
            if let Some(view) = view {
                state::with(|s| s.events.push(EngineEvent::Frame { view, popup }));
            }
        }
    }
}

/// The favicon size asked of CEF: twice the 18 px row icon, for 2× screens.
const FAVICON_REQUEST: u32 = 64;

wrap_download_image_callback! {
    pub struct FaviconReady {
        browser: i32,
        site: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: c_int, image: Option<&mut Image>) {
            let Some((rgba, size)) = image.and_then(|image| bitmap_pixels(image)) else {
                return;
            };
            // The page may have left the site the icon was asked for.
            if page_site(self.browser) != self.site {
                return;
            }
            state::emit(self.browser, |view| EngineEvent::Favicon { view, rgba, size });
        }
    }
}

/// The RGBA pixels of a bitmap CEF decoded, within the favicon bounds.
fn bitmap_pixels(image: &Image) -> Option<(Vec<u8>, (u32, u32))> {
    let (mut width, mut height) = (0, 0);
    let bitmap = image.as_bitmap(
        1.0,
        ColorType::RGBA_8888,
        AlphaType::POSTMULTIPLIED,
        Some(&mut width),
        Some(&mut height),
    )?;
    let len = bitmap.size();
    if len > (FAVICON_MAX * FAVICON_MAX * 4) as usize {
        return None;
    }
    let mut data = vec![0; len];
    let copied = bitmap.data(Some(&mut data), 0);
    data.truncate(copied);
    crate::seam::favicon_pixels(width, height, data)
}

wrap_download_image_callback! {
    pub struct IconReady {
        id: u32,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: c_int, image: Option<&mut Image>) {
            let picture = image.and_then(|image| bitmap_pixels(image));
            let id = FetchId(self.id);
            state::with(|s| s.events.push(EngineEvent::Icon { id, picture }));
        }
    }
}

/// Decodes a vault site icon's bytes in `host`'s renderer (4.4: the main
/// process decodes no image from the network), from a `data:` URL so that
/// nothing is asked of the network again.
pub(super) fn decode_icon(host: &BrowserHost, id: FetchId, bytes: &[u8]) {
    let encoded = CefString::from(&base64_encode(Some(bytes))).to_string();
    // The decoder reads the content, whatever type the label says.
    let url = format!("data:image/png;base64,{encoded}");
    let mut callback = IconReady::new(id.0);
    host.download_image(
        Some(&url.as_str().into()),
        1,
        FAVICON_REQUEST,
        0,
        Some(&mut callback),
    );
}

/// The origin of the page `browser` shows, as far as its address names one.
fn page_site(browser: i32) -> String {
    let mut site = String::new();
    state::with(|s| {
        if let Some(v) = s.views.get(&browser) {
            site = v.url.split('/').take(3).collect::<Vec<_>>().join("/");
        }
    });
    site
}

/// The first http(s) address among a page's icons.
fn favicon_url(icon_urls: Option<&mut CefStringList>) -> Option<String> {
    super::strings(icon_urls, 32)
        .into_iter()
        .find(|url| url.starts_with("https://") || url.starts_with("http://"))
}

wrap_display_handler! {
    pub struct Display;

    impl DisplayHandler {
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            let browser = id(browser);
            let url = url.map(CefString::to_string).unwrap_or_default();
            state::with(|s| {
                if let Some(v) = s.views.get_mut(&browser) {
                    v.url.clone_from(&url);
                }
            });
            state::emit(browser, |view| EngineEvent::Url { view, url });
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title: String = title.map(CefString::to_string).unwrap_or_default().chars().take(1024).collect();
            state::emit(id(browser), |view| EngineEvent::Title { view, title });
        }

        /// The first http(s) icon is fetched by CEF and decoded there into a
        /// bitmap (4.4); a later change replaces it.
        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let Some(browser) = browser else { return };
            let Some(url) = favicon_url(icon_urls) else {
                state::emit(browser.identifier(), |view| EngineEvent::FaviconGone { view });
                return;
            };
            let Some(host) = browser.host() else { return };
            let mut callback = FaviconReady::new(browser.identifier(), page_site(browser.identifier()));
            host.download_image(Some(&url.as_str().into()), 1, FAVICON_REQUEST, 0, Some(&mut callback));
        }

        fn on_loading_progress_change(&self, browser: Option<&mut Browser>, progress: f64) {
            let value = progress as f32;
            state::emit(id(browser), |view| EngineEvent::Progress { view, value });
        }

        fn on_status_message(&self, browser: Option<&mut Browser>, value: Option<&CefString>) {
            let url = value.and_then(|v| page_text(&v.to_string(), STATUS_MAX));
            state::emit(id(browser), |view| EngineEvent::Status { view, url });
        }

        /// Returns 1: Berilo draws the tooltip, not CEF.
        fn on_tooltip(&self, browser: Option<&mut Browser>, text: Option<&mut CefString>) -> c_int {
            let text = text.and_then(|t| page_text(&t.to_string(), TOOLTIP_MAX));
            state::emit(id(browser), |view| EngineEvent::Tooltip { view, text });
            1
        }

        fn on_fullscreen_mode_change(&self, browser: Option<&mut Browser>, fullscreen: c_int) {
            state::emit(id(browser), |view| EngineEvent::Fullscreen {
                view,
                on: fullscreen != 0,
            });
        }

        fn on_media_access_change(&self, browser: Option<&mut Browser>, has_video_access: c_int, has_audio_access: c_int) {
            state::emit(id(browser), |view| EngineEvent::Capturing {
                view,
                camera: has_video_access != 0,
                microphone: has_audio_access != 0,
            });
        }

        fn on_cursor_change(
            &self,
            browser: Option<&mut Browser>,
            _cursor: ::std::os::raw::c_ulong,
            type_: CursorType,
            _custom_cursor_info: Option<&CursorInfo>,
        ) -> c_int {
            let cursor = cursor_of(type_);
            state::emit(id(browser), |view| EngineEvent::Cursor { view, cursor });
            1
        }

        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            _message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: c_int,
        ) -> c_int {
            // A page's console never reaches a log (threat model 8.3).
            1
        }
    }
}

wrap_load_handler! {
    pub struct Load;

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: c_int,
            can_go_back: c_int,
            can_go_forward: c_int,
        ) {
            let browser = id(browser);
            if is_loading == 0 {
                super::world::settled(browser);
            }
            state::emit(browser, |view| EngineEvent::Loading {
                view,
                loading: is_loading != 0,
                can_back: can_go_back != 0,
                can_forward: can_go_forward != 0,
            });
        }

        // After a frame committed a new document, before its contents load.
        fn on_load_start(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            let browser_id = browser.identifier();
            let frame_id = CefString::from(&frame.identifier()).to_string();
            let autoplay = state::with(|s| {
                s.flood.document(browser_id, &frame_id);
                s.policy.autoplay
            });
            super::policy::on_document(frame, autoplay.unwrap_or_default());
            if frame.is_main() == 0 {
                return;
            }
            // The dragged document is gone.
            super::drag::cancel_browser(browser_id);
            let committed = CefString::from(&frame.url()).to_string();
            super::policy::zoom_page(browser, &committed);
            let error = committed_cert_error(browser, &committed);
            let host = super::filters::host_of(&committed);
            state::with(|s| {
                if let Some(passed) = s.http_passed.get_mut(&browser_id) {
                    passed.retain(|h| *h == host);
                }
                if error {
                    s.cert_errors.insert(browser_id);
                } else {
                    s.cert_errors.remove(&browser_id);
                }
            });
            state::emit(browser_id, |view| EngineEvent::CertState { view, error });
        }
    }
}

/// Whether the top frame's committed entry came over a connection whose
/// certificate has an error: the person passed it in this tab, or in any tab
/// of the profile, since Chromium keeps the pass per profile and host.
/// The visible entry can be a pending navigation that is not this document
/// (the person typed another address); then the answer is "error", to fail
/// closed.
fn committed_cert_error(browser: &Browser, committed: &str) -> bool {
    let Some(entry) = browser
        .host()
        .and_then(|host| host.visible_navigation_entry())
    else {
        return true;
    };
    if CefString::from(&entry.url()).to_string() != committed {
        return true;
    }
    entry
        .sslstatus()
        .is_some_and(|ssl| is_cert_status_error(ssl.cert_status()) != 0)
}

wrap_frame_handler! {
    pub struct Frames;

    impl FrameHandler {
        fn on_frame_destroyed(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>) {
            let Some(frame) = frame else { return };
            let frame_id = CefString::from(&frame.identifier()).to_string();
            let browser_id = id(browser);
            state::with(|s| s.flood.document(browser_id, &frame_id));
        }
    }
}

wrap_life_span_handler! {
    pub struct LifeSpan {
        devtools: i32,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if self.devtools == 0 {
                return;
            }
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let placeholder = self.devtools;
            let browser = browser.clone();
            state::with(|s| {
                if let Some(view) = s.views.remove(&placeholder) {
                    let id = view.id;
                    s.views.insert(browser_id, view);
                    super::filters::register(browser_id, id);
                    s.adopt.push((id, browser));
                }
            });
        }

        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: c_int,
            _popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut c_int>,
        ) -> c_int {
            // A new window is always a tab of the same profile, never an OS
            // window. A clicked one is made here, windowless, so the page keeps
            // its opener; Berilo still decides and closes the refused. Any other
            // is cancelled, and Berilo opens its address itself.
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let gesture = user_gesture != 0;
            let background = target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            let float = target_disposition == WindowOpenDisposition::NEW_PICTURE_IN_PICTURE;
            let opener = id(browser);
            let asked = if float {
                super::popups::Asked::Float
            } else {
                super::popups::Asked::Window(&url)
            };
            // A floating window always has one, the page's or the one Berilo
            // lent it (measured).
            let joined = gesture
                && (float || !background && super::popups::adoptable(&url))
                && match (window_info, client, extra_info) {
                    (Some(info), Some(client), Some(extra)) => {
                        super::popups::prepare(opener, asked, info, client, extra)
                    }
                    _ => false,
                };
            let request = if float {
                Request::Float
            } else {
                Request::NewWindow { url, gesture, background, popup: true }
            };
            requests::hold(opener, request, Held::Nothing);
            c_int::from(!joined)
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let browser = id(browser);
            super::drag::forget(browser);
            requests::deny_all(browser);
            super::filters::forget(browser);
            super::page_rules::forget(browser);
            // A page can close itself, in the middle of a shot too.
            super::capture::forget(browser);
            super::world::forget(browser);
            state::with(|s| s.flood.forget(browser));
            state::with(|s| {
                s.phishing_passed.remove(&browser);
                s.http_passed.remove(&browser);
            });
            state::with(|s| s.cert_errors.remove(&browser));
            let view = state::with(|s| {
                let mut gone = s.views.remove(&browser)?;
                if let Some(mut p) = gone.page.gpu.take() {
                    p.destroy();
                }
                if let Some(mut p) = gone.popup.gpu.take() {
                    p.destroy();
                }
                Some(gone.id)
            })
            .flatten();
            if let Some(view) = view {
                state::with(|s| s.events.push(EngineEvent::Closed { view }));
            }
        }
    }
}

wrap_request_handler! {
    pub struct Requests;

    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut cef::Request>,
            _user_gesture: c_int,
            _is_redirect: c_int,
        ) -> c_int {
            // Redirects come here too: every hop of a top-level load is checked.
            let (Some(browser), Some(frame), Some(request)) = (browser, frame, request) else {
                return 0;
            };
            let url = CefString::from(&request.url()).to_string();
            let browser_id = browser.identifier();
            if super::drag::opens_dropped(browser_id, &url) {
                return 1;
            }
            if frame.is_main() == 0 {
                // A frame's listed navigation is cancelled without a sheet
                // (5.5); only the top frame's may be passed.
                let top = browser.main_frame().map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
                if super::filters::phishing(browser_id, &url, Some(&top)) == Verdict::Go {
                    return 0;
                }
                let host = super::filters::host_of(&url);
                tracing::info!(%host, "a frame navigation to a listed host cancelled");
                state::emit(browser_id, |view| EngineEvent::FrameBlocked { view, host });
                return 1;
            }
            if state::with(|s| s.views.get(&browser_id).is_some_and(|v| v.devtools)).unwrap_or(false) {
                // DevTools is never navigated; a link it opens becomes an
                // ordinary tab through Berilo.
                if url.starts_with("devtools://") {
                    return 0;
                }
                requests::hold(browser_id, Request::NewWindow { url, gesture: true, background: false, popup: false }, Held::Nothing);
                return 1;
            }
            let held = match super::filters::phishing(browser_id, &url, None) {
                Verdict::Go => None,
                Verdict::Ask => Some(Held::Phishing(browser.clone(), url.clone())),
                Verdict::Refuse => Some(Held::Nothing),
            };
            if let Some(held) = held {
                requests::hold(browser_id, Request::Phishing { url }, held);
                return 1;
            }
            let (refused, held) = match super::filters::http(browser_id, &url) {
                Verdict::Go => {
                    let why = Some(berilo_world::CaptureError::Interrupted);
                    super::capture::abort(browser_id, why, false);
                    super::world::leaving(browser_id);
                    return 0;
                }
                Verdict::Ask => (false, Held::Http(browser.clone(), url.clone())),
                Verdict::Refuse => (true, Held::Nothing),
            };
            requests::hold(browser_id, Request::Http { url, refused }, held);
            1
        }

        /// A middle or Ctrl click on a link comes here, not as a popup.
        fn on_open_urlfrom_tab(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: c_int,
        ) -> c_int {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let browser = id(browser);
            // Chromium's own answer to an untaken file drop comes here.
            if super::drag::opens_dropped(browser, &url) {
                return 1;
            }
            if target_disposition == WindowOpenDisposition::CURRENT_TAB {
                return 0;
            }
            let gesture = user_gesture != 0;
            let background = target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            requests::hold(browser, Request::NewWindow { url, gesture, background, popup: false }, Held::Nothing);
            1
        }

        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: c_int,
            _error_string: Option<&CefString>,
        ) {
            let browser = id(browser);
            super::drag::cancel_browser(browser);
            super::world::crashed(browser);
            state::emit(browser, |view| EngineEvent::Crashed { view });
        }

        fn on_certificate_error(
            &self,
            browser: Option<&mut Browser>,
            cert_error: Errorcode,
            request_url: Option<&CefString>,
            ssl_info: Option<&mut Sslinfo>,
            callback: Option<&mut Callback>,
        ) -> c_int {
            let error = requests::cert_error(cert_error.get_raw());
            let url = request_url.map(CefString::to_string).unwrap_or_default();
            let fingerprint = ssl_info.and_then(|info| requests::fingerprint(info));
            let request = Request::Certificate { url, error, fingerprint };
            // A final error is cancelled now and only reported.
            let held = match (error, callback) {
                (CertError::Final(_), _) | (_, None) => {
                    requests::hold(id(browser), request, Held::Nothing);
                    return 0;
                }
                (_, Some(callback)) => Held::Certificate(callback.clone()),
            };
            requests::hold(id(browser), request, held);
            1
        }

        fn auth_credentials(
            &self,
            browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            is_proxy: c_int,
            host: Option<&CefString>,
            _port: c_int,
            realm: Option<&CefString>,
            _scheme: Option<&CefString>,
            callback: Option<&mut AuthCallback>,
        ) -> c_int {
            let Some(callback) = callback else { return 0 };
            let text = |s: Option<&CefString>| s.map(CefString::to_string).unwrap_or_default();
            let request = Request::Auth {
                origin: text(origin_url),
                host: text(host),
                realm: text(realm),
                proxy: is_proxy != 0,
            };
            // Called on CEF's IO thread; the shared state is the UI thread's.
            let browser = id(browser);
            let callback = state::SendAuth(callback.clone());
            state::on_ui(move || requests::hold(browser, request, Held::Auth(callback.0)));
            1
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut cef::Request>,
            _is_navigation: c_int,
            _is_download: c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(Resources::new())
        }
    }
}

wrap_resource_request_handler! {
    pub struct Resources;

    impl ResourceRequestHandler {
        // The binding's default answer is `RV_CANCEL`: every request would
        // be cancelled. Runs on CEF's IO thread.
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut cef::Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            match super::filters::verdict(id(browser), frame, request) {
                ResourceVerdict::Block => ReturnValue::CANCEL,
                ResourceVerdict::Rewrite(url) => {
                    // CEF turns a changed URL into a redirect.
                    request.set_url(Some(&url.as_str().into()));
                    ReturnValue::CONTINUE
                }
                ResourceVerdict::Allow => ReturnValue::CONTINUE,
            }
        }

        fn on_protocol_execution(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut cef::Request>,
            allow_os_execution: Option<&mut c_int>,
        ) {
            // CEF never hands a URL to the system: Berilo asks, then runs
            // `xdg-open` itself with the URL as one argument.
            if let Some(allow) = allow_os_execution {
                *allow = 0;
            }
            // Only the top frame may ask (5.6); a frame without a known
            // place counts as not the top one.
            if !frame.is_some_and(|f| f.is_main() != 0) {
                tracing::info!("an external protocol from a frame refused");
                return;
            }
            let url = request.map(|r| CefString::from(&r.url()).to_string()).unwrap_or_default();
            let Some(scheme) = url::Url::parse(&url).ok().map(|u| u.scheme().to_owned()) else {
                return;
            };
            // Called on CEF's IO thread; the shared state is the UI thread's.
            let browser = id(browser);
            state::on_ui(move || {
                requests::hold(browser, Request::ExternalProtocol { url, scheme }, Held::Nothing)
            });
        }
    }
}

wrap_jsdialog_handler! {
    pub struct Dialogs;

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            suppress_message: Option<&mut c_int>,
        ) -> c_int {
            let Some(callback) = callback else {
                if let Some(suppress) = suppress_message {
                    *suppress = 1;
                }
                return 0;
            };
            let text = |s: Option<&CefString>| {
                s.map(CefString::to_string).unwrap_or_default().chars().take(MAX_DIALOG_CHARS).collect()
            };
            let request = Request::Dialog {
                origin: text(origin_url),
                kind: requests::dialog_kind(dialog_type),
                message: text(message_text),
                default: text(default_prompt_text),
            };
            requests::hold(id(browser), request, Held::Dialog(callback.clone()));
            1
        }

        fn on_before_unload_dialog(
            &self,
            browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            is_reload: c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> c_int {
            // Held until Berilo's sheet answers: without an answer a page's
            // beforeunload blocks every later navigation (the spike's Figma).
            let Some(callback) = callback else { return 0 };
            let request = Request::BeforeUnload { reload: is_reload != 0 };
            requests::hold(id(browser), request, Held::Dialog(callback.clone()));
            1
        }
    }
}

wrap_permission_handler! {
    pub struct Permissions;

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> c_int {
            let Some(callback) = callback else { return 1 };
            let Some((kinds, bits)) = requests::media_kinds(requested_permissions) else {
                tracing::info!(requested_permissions, "a media request denied without asking");
                callback.cancel();
                return 1;
            };
            let origin = requesting_origin.map(CefString::to_string).unwrap_or_default();
            let request = Request::Permission { origin, kinds };
            requests::hold(id(browser), request, Held::Media(callback.clone(), bits));
            1
        }

        fn on_show_permission_prompt(
            &self,
            browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> c_int {
            let Some(callback) = callback else { return 1 };
            let Some(kinds) = requests::prompt_kinds(requested_permissions) else {
                tracing::info!(requested_permissions, "a permission denied without asking");
                callback.cont(PermissionRequestResult::DENY);
                return 1;
            };
            let origin = requesting_origin.map(CefString::to_string).unwrap_or_default();
            let request = Request::Permission { origin, kinds };
            requests::hold(id(browser), request, Held::Prompt(callback.clone()));
            1
        }
    }
}

wrap_dev_tools_message_observer! {
    pub struct DevToolsResults;

    impl DevToolsMessageObserver {
        fn on_dev_tools_message(&self, browser: Option<&mut Browser>, message: Option<&[u8]>) -> c_int {
            c_int::from(super::world::received(id(browser), message.unwrap_or_default()))
        }

        fn on_dev_tools_method_result(
            &self,
            browser: Option<&mut Browser>,
            message_id: c_int,
            success: c_int,
            result: Option<&[u8]>,
        ) {
            let call = u32::try_from(message_id).unwrap_or(0);
            let result = if success != 0 {
                Ok(result.unwrap_or_default().to_vec())
            } else {
                Err(crate::seam::CdpError::Failed(
                    String::from_utf8_lossy(result.unwrap_or_default()).chars().take(200).collect(),
                ))
            };
            state::emit(id(browser), |view| EngineEvent::Cdp { view, call, result });
        }
    }
}

wrap_context_menu_handler! {
    pub struct Menus;

    impl ContextMenuHandler {
        /// Berilo draws the menu: the engine's is emptied, so it never opens.
        fn on_before_context_menu(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            if let Some(model) = model {
                model.clear();
            }
            let Some(params) = params else { return };
            let text = |raw: CefStringUserfree| CefString::from(&raw).to_string();
            let some = |url: String| (!url.is_empty()).then_some(url);
            let image = params.media_type() == ContextMenuMediaType::IMAGE
                && params.has_image_contents() != 0;
            type Flag = sys::cef_context_menu_edit_state_flags_t;
            let state: Flag = params.edit_state_flags().into();
            let can = |flag: Flag| state.0 & flag.0 != 0;
            let menu = PageMenu {
                link: some(text(params.unfiltered_link_url())),
                image: some(text(params.source_url())).filter(|_| image),
                selection: text(params.selection_text()).chars().take(MENU_TEXT_MAX).collect(),
                edit: (params.is_editable() != 0).then(|| EditState {
                    cut: can(Flag::CM_EDITFLAG_CAN_CUT),
                    copy: can(Flag::CM_EDITFLAG_CAN_COPY),
                    select_all: can(Flag::CM_EDITFLAG_CAN_SELECT_ALL),
                }),
            };
            state::emit(id(browser), |view| EngineEvent::ContextMenu { view, menu });
        }
    }
}

/// The longest side of a gallery's thumbnail, px.
const THUMBNAIL_MAX: u32 = 256;

wrap_download_image_callback! {
    pub struct ThumbnailReady {
        browser: i32,
        id: u32,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: c_int, image: Option<&mut Image>) {
            let picture = image.and_then(|image| bitmap_pixels(image));
            let id = self.id;
            state::emit(self.browser, |view| EngineEvent::Thumbnail { view, id, picture });
        }
    }
}

/// Fetches the image at `url` for a thumbnail, as CEF asks a favicon: no
/// cookie is sent or kept.
pub(super) fn thumbnail(browser: &Browser, url: &str, id: u32) {
    let Some(host) = browser.host() else { return };
    let mut callback = ThumbnailReady::new(browser.identifier(), id);
    host.download_image(Some(&url.into()), 1, THUMBNAIL_MAX, 0, Some(&mut callback));
}

/// The longest side a copied image keeps, px; CEF scales a larger one down.
const COPY_IMAGE_MAX: u32 = 4096;

wrap_download_image_callback! {
    pub struct ImageReady {
        browser: i32,
        id: u32,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: c_int, image: Option<&mut Image>) {
            // Empty: no picture, which whoever waits is told.
            let png = image.and_then(|image| png_of(image)).unwrap_or_default();
            let id = self.id;
            state::emit(self.browser, |view| EngineEvent::ImagePng { view, id, png });
        }
    }
}

fn png_of(image: &Image) -> Option<Vec<u8>> {
    let (mut width, mut height) = (0, 0);
    let bytes = image.as_png(1.0, 1, Some(&mut width), Some(&mut height))?;
    let len = bytes.size();
    if len > crate::bridge::MAX_PNG {
        return None;
    }
    let mut png = vec![0; len];
    let copied = bytes.data(Some(&mut png), 0);
    png.truncate(copied);
    Some(png)
}

/// Fetches the image at `url` for the clipboard. Without `cookies` it is asked
/// as CEF asks a favicon, and past the cache: no cookie is sent or kept, and no
/// signed-in answer kept from before is handed over.
pub(super) fn copy_image(browser: &Browser, url: &str, id: u32, cookies: bool) {
    let Some(host) = browser.host() else { return };
    let mut callback = ImageReady::new(browser.identifier(), id);
    let bare = i32::from(!cookies);
    host.download_image(
        Some(&url.into()),
        bare,
        COPY_IMAGE_MAX,
        bare,
        Some(&mut callback),
    );
}

wrap_client! {
    pub struct ViewClient {
        render: RenderHandler,
        display: DisplayHandler,
        load: LoadHandler,
        life_span: LifeSpanHandler,
        requests: RequestHandler,
        dialogs: JsdialogHandler,
        permissions: PermissionHandler,
        downloads: DownloadHandler,
        choosers: DialogHandler,
        frames: FrameHandler,
        menus: ContextMenuHandler,
    }

    impl Client {
        fn render_handler(&self) -> Option<cef::RenderHandler> {
            Some(self.render.clone())
        }
        fn display_handler(&self) -> Option<cef::DisplayHandler> {
            Some(self.display.clone())
        }
        fn load_handler(&self) -> Option<cef::LoadHandler> {
            Some(self.load.clone())
        }
        fn life_span_handler(&self) -> Option<cef::LifeSpanHandler> {
            Some(self.life_span.clone())
        }
        fn request_handler(&self) -> Option<cef::RequestHandler> {
            Some(self.requests.clone())
        }
        fn jsdialog_handler(&self) -> Option<cef::JsdialogHandler> {
            Some(self.dialogs.clone())
        }
        fn permission_handler(&self) -> Option<cef::PermissionHandler> {
            Some(self.permissions.clone())
        }
        fn download_handler(&self) -> Option<cef::DownloadHandler> {
            Some(self.downloads.clone())
        }
        fn dialog_handler(&self) -> Option<cef::DialogHandler> {
            Some(self.choosers.clone())
        }
        fn context_menu_handler(&self) -> Option<cef::ContextMenuHandler> {
            Some(self.menus.clone())
        }
        fn frame_handler(&self) -> Option<cef::FrameHandler> {
            Some(self.frames.clone())
        }
        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> c_int {
            match (browser.as_deref(), frame.as_deref(), message.as_deref()) {
                (Some(browser), Some(frame), Some(message)) => {
                    c_int::from(
                        super::share::acked(browser, message)
                            || super::page_rules::shield_applied(browser, message)
                            || super::bridge_cef::received(browser, frame, message),
                    )
                }
                _ => 0,
            }
        }
    }
}

/// A client for one new view; `devtools` is the placeholder key of a
/// DevTools view CEF creates later, 0 for an ordinary view.
pub fn new_client(devtools: i32) -> Client {
    ViewClient::new(
        Render::new(),
        Display::new(),
        Load::new(),
        LifeSpan::new(devtools),
        Requests::new(),
        Dialogs::new(),
        Permissions::new(),
        super::downloads::DownloadsHandler::new(),
        super::downloads::Choosers::new(),
        Frames::new(),
        Menus::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_web_icon_of_the_page_is_fetched() {
        let mut list = CefStringList::new();
        assert!(list.append("data:image/png;base64,AAAA"));
        assert!(list.append("https://www.youtube.com/s/desktop/favicon.ico"));
        assert!(list.append("https://www.youtube.com/favicon_32x32.png"));
        assert_eq!(
            favicon_url(Some(&mut list)).as_deref(),
            Some("https://www.youtube.com/s/desktop/favicon.ico")
        );
        let mut none = CefStringList::new();
        assert!(none.append("data:image/png;base64,AAAA"));
        assert_eq!(favicon_url(Some(&mut none)), None);
        assert_eq!(favicon_url(None), None);
    }
}
