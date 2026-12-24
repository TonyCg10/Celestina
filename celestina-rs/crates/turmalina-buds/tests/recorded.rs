//! Tests against the frames recorded from a Galaxy Buds4 Pro (`tests/fixtures/recorded_stream.hex`).

use turmalina_buds::crc::crc16;
use turmalina_buds::frame::{encode_with_flags, Decoder, Frame};
use turmalina_buds::status::{Extended, NoiseMode, Placement};

fn stream() -> Vec<u8> {
    include_str!("fixtures/recorded_stream.hex")
        .split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).expect("hex byte"))
        .collect()
}

fn frames() -> Vec<Frame> {
    Decoder::new().push(&stream())
}

#[test]
fn decodes_the_recorded_stream() {
    let ids: Vec<u8> = frames().iter().filter(|f| !f.alt).map(|f| f.id).collect();
    for id in [0x61, 0x68, 0x77, 0xcd, 0xc2, 0xf4] {
        assert!(ids.contains(&id), "missing {id:#x}");
    }
    let alt = frames().into_iter().filter(|f| f.alt).count();
    assert_eq!(alt, 2);
}

#[test]
fn crc_matches_the_recorded_frames() {
    for (id_and_payload, tail) in [
        (frame_body(0x61), [0xbc, 0xea]),
        (frame_body(0x68), [0xc8, 0x74]),
        (frame_body(0x77), [0x8b, 0xa1]),
    ] {
        assert_eq!(crc16(&id_and_payload).to_le_bytes(), tail);
    }
    for f in frames().iter().filter(|f| !f.alt) {
        let raw = encode_with_flags(f.flags, f.id, &f.payload);
        let found = stream().windows(raw.len()).any(|w| w == raw.as_slice());
        assert!(found, "re-encoded frame {:#x} not in the recording", f.id);
    }
}

fn frame_body(id: u8) -> Vec<u8> {
    let f = frames()
        .into_iter()
        .find(|f| f.id == id && !f.alt)
        .expect("frame");
    let mut body = vec![f.id];
    body.extend(f.payload);
    body
}

#[test]
fn batteries_are_100_100() {
    let f = frames().into_iter().find(|f| f.id == 0x61).expect("0x61");
    let e = Extended::parse(&f.payload).expect("extended status");
    assert_eq!((e.left, e.right, e.case), (100, 100, Some(100)));
    assert_eq!(e.placement_left, Some(Placement::Case));
    assert_eq!(e.noise_mode, Some(NoiseMode::Off));
    assert_eq!(e.touch.map(|t| t.single && t.volume_swipe), Some(true));
}
