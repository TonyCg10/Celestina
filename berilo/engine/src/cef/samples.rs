//! Samples of pictures a page chose (BER-29), for the image zoom to compare: each is fetched ([`fetch`]), its size read
//! from its header, and decoded alone in a confined view of its own that runs no one else's code.

use std::time::{Duration, Instant};

use berilo_zoom::{header, Header, Look, Sample, Unseen, GREY_LEN, PIXELS_MAX};
use cef::*;

use super::{
    bridge_cef::text,
    confined::{self, to_browser, to_renderer, Life, Role, Stage, OPEN_WITHIN},
    fetch, state, CefEngine,
};
use crate::seam::{EngineEvent, FetchError, SAMPLES_MAX};

/// The view's script: a picture's bytes in, its size and its 32 × 32
/// greyscale out, one character a pixel from U+0100 on; nothing when it does
/// not decode. What is transparent counts as mid grey.
pub(super) const SCRIPT: &str = r##"(function () {
  const side = 32;
  const look = async (bytes, done) => {
    const whole = await createImageBitmap(new Blob([bytes]));
    const { width, height } = whole;
    const pen = new OffscreenCanvas(side, side).getContext("2d", { willReadFrequently: true });
    pen.fillStyle = "gray";
    pen.fillRect(0, 0, side, side);
    pen.imageSmoothingQuality = "high";
    pen.drawImage(whole, 0, 0, side, side);
    whole.close();
    const p = pen.getImageData(0, 0, side, side).data;
    let grey = "";
    for (let i = 0; i < p.length; i += 4) {
      grey += String.fromCharCode(256 + ((p[i] * 77 + p[i + 1] * 150 + p[i + 2] * 29) >> 8));
    }
    done(width, height, grey);
  };
  return (bytes, done) => { look(bytes, done).catch(() => done()); };
})()"##;

/// Most bytes of a picture, and the longest its fetch may take.
const MAX_BYTES: usize = 8 * 1024 * 1024;
const FETCH_WITHIN: Duration = Duration::from_secs(5);
/// How long the view may take over one picture before it is closed.
const DECODE_WITHIN: Duration = Duration::from_secs(3);
/// How long the view stays open with nothing to do: it holds a process, and a
/// picture that took it over should not see many others.
const IDLE: Duration = Duration::from_secs(20);

const LOOK: &str = "berilo-sample-look";
const SEEN: &str = "berilo-sample-seen";

enum Step {
    Fetching,
    /// Its bytes wait for the view.
    Waiting(Vec<u8>),
    Decoding,
}

struct Asked {
    id: u32,
    deadline: Instant,
    /// By its header.
    size: (u32, u32),
    step: Step,
}

/// The samples as the handlers see them, in the shared state.
#[derive(Default)]
pub struct Samples {
    next: u32,
    pub(super) life: Life,
    asked: Vec<Asked>,
    /// The picture the view decodes, one at a time, and until when. It stays
    /// while the view is at it, also once nobody asks for it any more.
    busy: Option<(u32, Instant)>,
    /// When the view was asked to open, and when it last had work.
    opened: Option<Instant>,
    used: Option<Instant>,
}

impl Samples {
    fn take(&mut self, id: u32) -> Option<Asked> {
        let at = self.asked.iter().position(|a| a.id == id)?;
        Some(self.asked.remove(at))
    }
}

fn answer(id: u32, look: Look) {
    state::with(|s| {
        if s.samples.take(id).is_some() {
            s.events.push(EngineEvent::Sampled { id, look });
        }
    });
}

/// Nobody waits for sample `id` any more: its fetch stops.
pub(super) fn forget(id: u32) {
    state::with(|s| s.samples.take(id));
    fetch::stop_picture(id);
}

/// The fetch of sample `id` ended.
pub(super) fn fetched(id: u32, result: Result<Vec<u8>, FetchError>) {
    let unseen = match result {
        Ok(bytes) => match header(&bytes) {
            Header::Sized(w, h) if u64::from(w) * u64::from(h) <= PIXELS_MAX => {
                state::with(|s| {
                    if let Some(asked) = s.samples.asked.iter_mut().find(|a| a.id == id) {
                        asked.size = (w, h);
                        asked.step = Step::Waiting(bytes);
                    }
                });
                return;
            }
            Header::Sized(..) | Header::Unbounded => Unseen::Unknown,
            Header::Other => Unseen::NoPicture,
        },
        // The page would show an error's own picture too.
        Err(FetchError::Status(_) | FetchError::NotHttps) => Unseen::NoPicture,
        Err(FetchError::Failed | FetchError::TooLarge | FetchError::TimedOut) => Unseen::Unknown,
    };
    answer(id, Err(unseen));
}

// Browser process.

impl CefEngine {
    pub(super) fn sample_url(&mut self, url: &str, within: Duration) -> u32 {
        let id = state::with(|s| {
            let samples = &mut s.samples;
            // 1 to `i32::MAX`: it crosses to the renderer as a CEF int.
            samples.next = samples.next % 0x7fff_ffff + 1;
            let id = samples.next;
            samples.asked.push(Asked {
                id,
                deadline: Instant::now() + within,
                size: (0, 0),
                step: Step::Fetching,
            });
            (id, samples.asked.len() > SAMPLES_MAX)
        });
        match id {
            None => 0,
            Some((id, true)) => {
                answer(id, Err(Unseen::Unknown));
                id
            }
            Some((id, false)) => {
                fetch::picture(id, url, MAX_BYTES, within.min(FETCH_WITHIN));
                id
            }
        }
    }

    /// Moves the samples on: answers the overdue ones, opens the view at the
    /// first, hands it one picture at a time, and closes it when it dies,
    /// goes silent or has had nothing to do.
    pub(super) fn sampler_step(&mut self) {
        let now = Instant::now();
        let overdue: Vec<u32> = state::with(|s| {
            let late = s.samples.asked.iter().filter(|a| a.deadline <= now);
            late.map(|a| a.id).collect()
        })
        .unwrap_or_default();
        for id in overdue {
            answer(id, Err(Unseen::Unknown));
            fetch::stop_picture(id);
        }
        let (wanted, lost, idle) = state::with(|s| {
            let samples = &mut s.samples;
            let wanted = !samples.asked.is_empty();
            if wanted || samples.busy.is_some() {
                samples.used = Some(now);
            }
            let past = |since: Option<Instant>, limit: Duration| {
                since.is_some_and(|at| now.saturating_duration_since(at) >= limit)
            };
            let opening = matches!(samples.life.stage, Stage::Opening | Stage::Loading);
            let lost = samples.life.stage == Stage::Gone
                || samples.busy.is_some_and(|(_, until)| until <= now)
                || (opening && past(samples.opened, OPEN_WITHIN));
            (wanted, lost, past(samples.used, IDLE))
        })
        .unwrap_or_default();
        if lost || self.sandbox.failed.is_some() {
            self.close_sampler();
            return;
        }
        if idle && self.sampler.is_some() {
            self.close_sampler();
        }
        if !wanted || !self.sandbox_proven() {
            return;
        }
        if self.sampler.is_none() {
            state::with(|s| s.samples.opened = Some(now));
        }
        let held = self.sampler.take();
        self.sampler = self.confine(held, Role::Pictures);
        match self.sampler.as_ref().map(confined::View::frame) {
            Some(Some(frame)) => send_next(&frame, now),
            Some(None) => {}
            None => {
                tracing::warn!("the view that decodes pictures did not open");
                self.close_sampler();
            }
        }
    }

    /// Closes the view. What waited for it is answered as not seen; what is
    /// still being fetched may find the next one.
    pub(super) fn close_sampler(&mut self) {
        if let Some(view) = self.sampler.take() {
            view.close();
        }
        let unseen: Vec<u32> = state::with(|s| {
            s.samples.life.end();
            s.samples.busy = None;
            let asked = s.samples.asked.iter();
            asked
                .filter(|a| !matches!(a.step, Step::Fetching))
                .map(|a| a.id)
                .collect()
        })
        .unwrap_or_default();
        for id in unseen {
            answer(id, Err(Unseen::Unknown));
        }
    }

    /// Runs `code` in the page of the view that decodes, as a picture that
    /// took it over would.
    #[cfg(feature = "harness")]
    pub fn sampler_script_for_harness(&mut self, code: &str) -> bool {
        self.sampler.as_ref().is_some_and(|view| view.run(code))
    }
}

/// Hands the view the next picture, if it is ready and at none.
fn send_next(frame: &Frame, now: Instant) {
    let next = state::with(|s| {
        let samples = &mut s.samples;
        if samples.life.stage != Stage::Ready || samples.busy.is_some() {
            return None;
        }
        let mut asked = samples.asked.iter_mut();
        let asked = asked.find(|a| matches!(a.step, Step::Waiting(_)))?;
        let Step::Waiting(bytes) = std::mem::replace(&mut asked.step, Step::Decoding) else {
            return None;
        };
        samples.busy = Some((asked.id, now + DECODE_WITHIN));
        Some((asked.id, bytes))
    })
    .flatten();
    if let Some((id, bytes)) = next {
        to_renderer(frame, LOOK, |list| {
            list.set_int(0, i32::try_from(id).unwrap_or(0));
            list.set_binary(1, binary_value_create(Some(&bytes)).as_mut());
        });
    }
}

/// The greyscale in the view's answer: exactly one of U+0100 to U+01FF a
/// pixel.
fn grey(text: &str) -> Option<Box<[u8; GREY_LEN]>> {
    let mut grey = Box::new([0; GREY_LEN]);
    let mut said = text.chars();
    for pixel in grey.iter_mut() {
        *pixel = u8::try_from(u32::from(said.next()?).checked_sub(0x100)?).ok()?;
    }
    said.next().is_none().then_some(grey)
}

/// What the view says of a picture whose header gave `size`. A hostile
/// picture may speak for it, so a size that is not the header's, or a
/// greyscale that is none, is no sample.
fn look(size: (u32, u32), said: Option<(i32, i32, &str)>) -> Look {
    let Some((w, h, text)) = said else {
        return Err(Unseen::NoPicture);
    };
    let shown = (u32::try_from(w).unwrap_or(0), u32::try_from(h).unwrap_or(0));
    let turned = (size.1, size.0);
    let grey = grey(text).filter(|_| shown == size || shown == turned);
    let grey = grey.ok_or(Unseen::Unknown)?;
    Ok(Sample { size: shown, grey })
}

/// What the view's renderer says beside its opening.
pub(super) fn heard(run: u32, name: &str, list: &ListValue) {
    if name != SEEN {
        return;
    }
    let id = u32::try_from(list.int(0)).unwrap_or(0);
    let size = state::with(|s| {
        let samples = &mut s.samples;
        if samples.life.run != run || samples.busy.is_none_or(|(at, _)| at != id) {
            return None;
        }
        samples.busy = None;
        let asked = samples.asked.iter().find(|a| a.id == id)?;
        Some(asked.size)
    })
    .flatten();
    let Some(size) = size else { return };
    let grey = (list.size() == 4).then(|| text(list.string(3)));
    let said = grey.as_deref().map(|g| (list.int(1), list.int(2), g));
    answer(id, look(size, said));
}

// Renderer.

/// Calls the script with the picture's bytes as an `ArrayBuffer`.
pub(super) fn asked(name: &str, list: &ListValue) -> Option<()> {
    if name != LOOK {
        return None;
    }
    let id = list.int(0);
    let binary = list.binary(1)?;
    let mut bytes = vec![0; binary.size()];
    let copied = binary.data(Some(&mut bytes), 0);
    bytes.truncate(copied);
    confined::call(|| {
        [
            v8_value_create_array_buffer_with_copy(bytes.as_mut_ptr(), bytes.len()),
            v8_value_create_function(Some(&"done".into()), Some(&mut Done::new(id))),
        ]
    })
}

wrap_v8_handler! {
    struct Done {
        id: i32,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) else { return 1 };
            to_browser(&frame, SEEN, |list| {
                list.set_int(0, self.id);
                if let Some([Some(w), Some(h), Some(grey)]) = arguments {
                    list.set_int(1, w.int_value());
                    list.set_int(2, h.int_value());
                    list.set_string(3, Some(&text(grey.string_value()).as_str().into()));
                }
            });
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(value: u32, count: usize) -> String {
        let pixel = char::from_u32(0x100 + value).unwrap_or('\0');
        std::iter::repeat_n(pixel, count).collect()
    }

    #[test]
    fn a_sample_is_taken_only_as_the_header_and_the_greyscale_allow() {
        let whole = said(200, GREY_LEN);
        let at = |w, h, text: &str| look((640, 360), Some((w, h, text)));
        let seen = at(640, 360, &whole);
        assert!(seen.is_ok_and(|s| s.size == (640, 360) && s.grey.iter().all(|g| *g == 200)));
        // A JPEG on its side.
        assert!(at(360, 640, &whole).is_ok_and(|s| s.size == (360, 640)));
        for (w, h) in [(641, 360), (-640, 360), (0, 0), (360, 360)] {
            assert_eq!(at(w, h, &whole), Err(Unseen::Unknown));
        }
        for text in [
            String::new(),
            said(1, GREY_LEN - 1),
            said(1, GREY_LEN + 1),
            said(256, GREY_LEN),
            "a".repeat(GREY_LEN),
        ] {
            assert_eq!(at(640, 360, &text), Err(Unseen::Unknown));
        }
        assert_eq!(look((640, 360), None), Err(Unseen::NoPicture));
    }
}
