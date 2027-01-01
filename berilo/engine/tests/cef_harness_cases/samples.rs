//! The image zoom's comparison (BER-29) over loopback: a logo never replaces the thumbnail, what answers no picture is none, the view that decodes reaches no network, and the memory both confined views take.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use berilo_engine::{Engine, EngineEvent, Look, Unseen};
use berilo_zoom::{Candidate, Comparison, Kind, Search, PIXELS_MAX};

use super::{accept_each, resolver, Harness};

type Seen = Arc<Mutex<Vec<String>>>;

/// As the window's own wait.
const WITHIN: Duration = Duration::from_secs(5);
/// 200 MB, in KiB: the gate of the resolver's renderer.
const RSS_MAX: u64 = 195_312;
/// The most the view that decodes may hold while it is at the worst picture
/// it takes.
const PEAK_MAX: u64 = 400 * 1024;

fn chunk(file: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    file.extend((body.len() as u32).to_be_bytes());
    let start = file.len();
    file.extend(kind);
    file.extend(body);
    let mut crc = u32::MAX;
    for byte in &file[start..] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    file.extend((!crc).to_be_bytes());
}

/// A PNG of `colour` at each point of the unit square, its data stored as is.
fn png(w: u32, h: u32, colour: impl Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend(colour(x as f32 / w as f32, y as f32 / h as f32));
        }
    }
    let mut data = vec![0x78, 0x01];
    let blocks = raw.chunks(0xffff);
    let last = blocks.len();
    for (n, block) in blocks.enumerate() {
        let length = block.len() as u16;
        data.push(u8::from(n + 1 == last));
        data.extend(length.to_le_bytes());
        data.extend((!length).to_le_bytes());
        data.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    data.extend((b << 16 | a).to_be_bytes());
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = [w.to_be_bytes(), h.to_be_bytes()].concat();
    head.extend([8, 2, 0, 0, 0]);
    chunk(&mut file, b"IHDR", &head);
    chunk(&mut file, b"IDAT", &data);
    chunk(&mut file, b"IEND", &[]);
    file
}

fn photo(x: f32, y: f32) -> [u8; 3] {
    let wave = ((x * 9.0).sin() * (y * 7.0).cos() + 1.0) * 60.0;
    [(x * 200.0) as u8, (y * 200.0) as u8, wave as u8]
}

fn logo(x: f32, y: f32) -> [u8; 3] {
    if (x - 0.5).hypot(y - 0.5) < 0.3 {
        [200, 20, 30]
    } else {
        [255; 3]
    }
}

/// A progressive JPEG of one grey, `side` squared, three whole components:
/// the decoder holds every coefficient of it, 6 bytes a pixel, beside the 4
/// of the picture. Each block is one bit.
fn heavy_jpeg(side: u16) -> Vec<u8> {
    let mut file = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
    file.extend([1; 64]);
    file.extend([0xff, 0xc2, 0, 17, 8]);
    file.extend(side.to_be_bytes());
    file.extend(side.to_be_bytes());
    file.extend([3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]);
    // One code, the bit 0: no difference from the block before.
    file.extend([0xff, 0xc4, 0, 20, 0, 1]);
    file.extend([0; 16]);
    file.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 0, 0]);
    let blocks = usize::from(side).div_ceil(8).pow(2) * 3;
    file.extend(std::iter::repeat_n(0, blocks.div_ceil(8)));
    file.extend([0xff, 0xd9]);
    file
}

/// A loopback server of pictures by path, keeping each request's head.
fn serve() -> Result<(String, Seen), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    let (full, thumb) = (png(1280, 720, photo), png(320, 180, photo));
    let (mark, square) = (png(1280, 720, logo), png(900, 900, photo));
    let heavy = heavy_jpeg(4096);
    accept_each(listener, move |mut stream| {
        let mut buffer = [0u8; 4096];
        let n = stream.read(&mut buffer).unwrap_or(0);
        if n == 0 {
            return;
        }
        let head = String::from_utf8_lossy(&buffer[..n]).into_owned();
        let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
        if let Ok(mut kept) = kept.lock() {
            kept.push(head);
        }
        let (status, extra, body) = match path.as_str() {
            "/thumb.png" => ("200 OK", "", thumb.clone()),
            "/full.png" => ("200 OK", "Set-Cookie: seen=1; Path=/\r\n", full.clone()),
            "/logo.png" | "/other/thumb.png" => ("200 OK", "", mark.clone()),
            "/square.png" => ("200 OK", "", square.clone()),
            "/gone/thumb.png" => ("404 Not Found", "", full.clone()),
            "/html/thumb.png" => ("200 OK", "", b"<!doctype html><title>x</title>".to_vec()),
            // The size of a picture and nothing of it.
            "/cut.png" => ("200 OK", "", full[..40].to_vec()),
            "/hop" => ("302 Found", "Location: /full.png\r\n", Vec::new()),
            "/home" => (
                "302 Found",
                "Location: https://192.168.1.1/f.png\r\n",
                Vec::new(),
            ),
            "/bomb.png" => {
                let mut bomb = full.clone();
                bomb[16..24].copy_from_slice(&[0, 0, 0x75, 0x30, 0, 0, 0x75, 0x30]);
                ("200 OK", "", bomb)
            }
            "/large.png" => {
                let mut large = full.clone();
                large.resize(8 * 1024 * 1024 + 1, 0);
                ("200 OK", "", large)
            }
            "/heavy.jpg" => ("200 OK", "", heavy.clone()),
            "/slow.png" => {
                std::thread::sleep(Duration::from_secs(20));
                return;
            }
            _ => ("404 Not Found", "", Vec::new()),
        };
        let reply = format!(
            "HTTP/1.1 {status}\r\n{extra}Content-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(reply.as_bytes());
        let _ = stream.write_all(&body);
    });
    Ok((format!("http://127.0.0.1:{port}"), seen))
}

fn sample(h: &mut Harness, url: &str, within: Duration) -> Result<(Look, Duration), String> {
    let start = Instant::now();
    let asked = h.engine.sample(url, within);
    let mut found = None;
    h.spin(Duration::from_secs(12), |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Sampled { id, look } if *id == asked => Some(look.clone()),
            _ => None,
        });
        found.is_some()
    });
    let look = found.ok_or_else(|| format!("no sample of {url}"))?;
    Ok((look, start.elapsed()))
}

/// What a search of `base`'s thumbnail answers of `paths`, each a rule's.
fn compared(h: &mut Harness, base: &str, paths: &[&str]) -> Result<Vec<String>, String> {
    let search = Search {
        shown: format!("{base}/thumb.png"),
        width: 320,
        height: 180,
        link: None,
        named: Vec::new(),
        page: Vec::new(),
    };
    let candidates = paths.iter().map(|path| Candidate {
        url: format!("{base}{path}"),
        kind: Kind::Rules,
    });
    let start = Instant::now();
    let mut comparison = Comparison::start(search, candidates.collect(), |url| {
        h.engine.sample(url, WITHIN)
    });
    let mut read = 0;
    h.spin(Duration::from_secs(12), |_, events| {
        for event in &events[read..] {
            if let EngineEvent::Sampled { id, look } = event {
                comparison.heard(*id, look);
            }
        }
        read = events.len();
        comparison.settled()
    });
    eprintln!("    samples: {paths:?} compared in {:?}", start.elapsed());
    if !comparison.settled() {
        return Err(format!("{:?} never came", comparison.pending()));
    }
    let passed = comparison.answer().into_iter();
    Ok(passed.map(|(url, _)| url.replace(base, "")).collect())
}

pub fn a_logo_never_replaces_the_thumbnail(h: &mut Harness) -> Result<(), String> {
    let (base, seen) = serve()?;
    let passed = compared(h, &base, &["/logo.png", "/full.png", "/square.png", "/hop"])?;
    if passed != ["/full.png", "/hop"] {
        return Err(format!("passed: {passed:?}"));
    }
    // Under the thumbnail's own name too, and when the server says 404.
    let tricks = [
        "/other/thumb.png",
        "/gone/thumb.png",
        "/html/thumb.png",
        "/cut.png",
    ];
    let passed = compared(h, &base, &tricks)?;
    if !passed.is_empty() {
        return Err(format!("passed: {passed:?}"));
    }
    for (path, wanted) in [
        ("/gone/thumb.png", Unseen::NoPicture),
        ("/html/thumb.png", Unseen::NoPicture),
        ("/home", Unseen::NoPicture),
        ("/bomb.png", Unseen::Unknown),
        ("/large.png", Unseen::Unknown),
    ] {
        let (look, took) = sample(h, &format!("{base}{path}"), WITHIN)?;
        if look != Err(wanted) || took > Duration::from_secs(3) {
            return Err(format!("{path} gave {look:?} after {took:?}"));
        }
    }
    let (look, took) = sample(h, &format!("{base}/slow.png"), Duration::from_secs(1))?;
    if look != Err(Unseen::Unknown) || took > Duration::from_secs(2) {
        return Err(format!("a silent server gave {look:?} after {took:?}"));
    }
    // One forgotten says nothing, and more than the cap are turned away.
    let gone = h.engine.sample(&format!("{base}/full.png"), WITHIN);
    h.engine.forget_sample(gone);
    let many: Vec<u32> = (0..14)
        .map(|_| h.engine.sample(&format!("{base}/full.png"), WITHIN))
        .collect();
    let mut looks = Vec::new();
    h.spin(Duration::from_secs(3), |_, events| {
        looks = events
            .iter()
            .filter_map(|e| match e {
                EngineEvent::Sampled { id, look } => Some((*id, look.is_ok())),
                _ => None,
            })
            .collect();
        false
    });
    let taken = looks.iter().filter(|(_, ok)| *ok).count();
    if looks.len() != many.len() || taken != 10 || looks.iter().any(|(id, _)| *id == gone) {
        return Err(format!("of {many:?} and not {gone}: {looks:?}"));
    }
    let heads = seen.lock().map(|s| s.clone()).unwrap_or_default();
    let bare = heads.iter().all(|head| {
        let head = head.to_ascii_lowercase();
        !["\ncookie:", "\nauthorization:", "\nreferer:"]
            .iter()
            .any(|field| head.contains(field))
    });
    if !bare {
        return Err(format!("a request said who asks: {heads:?}"));
    }
    Ok(())
}

/// A picture that took the view over reaches nothing, and one that hangs it
/// costs a new view.
pub fn samples_are_decoded_with_no_network(h: &mut Harness) -> Result<(), String> {
    let (base, _) = serve()?;
    let full = format!("{base}/full.png");
    let look = |h: &mut Harness| sample(h, &full, WITHIN);
    let (cold, took) = look(h)?;
    if !cold.as_ref().is_ok_and(|s| s.size == (1280, 720)) {
        return Err(format!("a picture gave {cold:?}"));
    }
    let warm = look(h)?.1;
    eprintln!("    samples: a first one took {took:?}, the next {warm:?}");
    let leaked = resolver::attempted(h, |h, code| h.engine.sampler_script_for_harness(code))?;
    if !leaked.is_empty() {
        return Err(format!("the view reached {leaked:?}"));
    }
    resolver::without_webrtc(h, |h, code| h.engine.sampler_script_for_harness(code))?;
    if look(h)?.0 != cold {
        return Err("the attempts changed what is seen".to_owned());
    }
    h.engine.sampler_script_for_harness("for (;;) {}");
    let (stuck, took) = look(h)?;
    eprintln!("    samples: a stuck view was given up after {took:?}");
    if stuck != Err(Unseen::Unknown) || took > Duration::from_secs(4) {
        return Err(format!("a stuck view gave {stuck:?} after {took:?}"));
    }
    if look(h)?.0 != cold {
        return Err("no new view after a stuck one".to_owned());
    }
    Ok(())
}

pub fn samples_leave_the_resolver_small(h: &mut Harness) -> Result<(), String> {
    let (base, _) = serve()?;
    // The view an earlier case left open closes by itself.
    let closed = h.spin(Duration::from_secs(25), |engine, _| {
        !engine.sampler_script_for_harness("0")
    });
    if !closed {
        return Err("a view with nothing to do stayed open".to_owned());
    }
    resolver::close(h)?;
    let (_, rules) = resolver::born(h, resolver::finds_one)?;
    let rules = rules.ok_or("no renderer of the resolver")?;
    let (_, view) = resolver::born(h, |h| sample(h, &format!("{base}/thumb.png"), WITHIN))?;
    let view = view.ok_or("the samples have no renderer of their own")?;
    eprintln!("    samples: idle, the view {:?}", resolver::memory(view));
    for path in ["/full.png", "/heavy.jpg", "/heavy.jpg", "/heavy.jpg"] {
        let (look, took) = sample(h, &format!("{base}{path}"), WITHIN)?;
        let size = look.map_err(|why| format!("{path}: {why:?}"))?.size;
        if path == "/heavy.jpg" && u64::from(size.0) * u64::from(size.1) != PIXELS_MAX {
            return Err(format!("{size:?} is not the largest picture taken"));
        }
        eprintln!(
            "    samples: {path} {size:?} in {took:?}, the view {:?}",
            resolver::memory(view)
        );
    }
    resolver::finds_one(h)?;
    let held = resolver::memory(rules);
    eprintln!("    samples: the resolver {held:?}");
    if held.peak > RSS_MAX {
        return Err(format!("the resolver held {held:?}"));
    }
    let held = resolver::memory(view);
    if held.peak == 0 || held.peak > PEAK_MAX || held.now > RSS_MAX {
        return Err(format!("the view holds {held:?}"));
    }
    Ok(())
}
