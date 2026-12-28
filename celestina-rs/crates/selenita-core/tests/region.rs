//! The crop a selected region asks of one output's picture.

use selenita_core::geometry::Geometry;
use selenita_core::niri::Output;
use selenita_core::region::{crop_for, rgba_size, transparent_margins, RegionCrop, RegionError};

fn output(name: &str, logical: &str, mode: (u32, u32), scale120: u32) -> Output {
    Output {
        name: name.to_owned(),
        make: String::new(),
        model: String::new(),
        logical: logical.parse().expect("geometry"),
        mode,
        scale120,
        transformed: false,
    }
}

fn region(text: &str) -> Geometry {
    text.parse().expect("geometry")
}

fn crop(name: &str, left: u32, top: u32, right: u32, bottom: u32) -> RegionCrop {
    RegionCrop {
        output: name.to_owned(),
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn a_scaled_output_crops_in_physical_pixels() {
    let outputs = [output("DP-1", "1920,0 2560x1440", (3840, 2160), 180)];
    assert_eq!(
        crop_for(region("2020,100 400x200"), &outputs),
        Ok(crop("DP-1", 150, 150, 3090, 1710))
    );
}

#[test]
fn an_offset_output_gets_even_sides() {
    let outputs = [output("HDMI-A-1", "0,120 1920x1080", (1920, 1080), 120)];
    assert_eq!(
        crop_for(region("10,130 301x201"), &outputs),
        Ok(crop("HDMI-A-1", 10, 10, 1610, 870))
    );
}

#[test]
fn what_cannot_be_recorded_says_which() {
    let mut outputs = vec![
        output("A", "0,0 1920x1080", (1920, 1080), 120),
        output("B", "1920,0 1920x1080", (1920, 1080), 120),
    ];
    assert_eq!(
        crop_for(region("1800,0 300x300"), &outputs),
        Err(RegionError::SpansOutputs)
    );
    assert_eq!(
        crop_for(region("10,10 1x1"), &outputs),
        Err(RegionError::TooSmall)
    );
    outputs[0].transformed = true;
    assert_eq!(
        crop_for(region("10,10 300x300"), &outputs),
        Err(RegionError::Transformed)
    );
}

#[test]
fn a_shadow_around_a_window_is_the_margin_to_cut() {
    let (w, h) = (10_u32, 8_u32);
    let mut picture = vec![0_u8; (w * h * 4) as usize];
    for y in 1..5 {
        for x in 2..7 {
            picture[((y * w + x) * 4 + 3) as usize] = 255;
        }
    }
    // A faint shadow pixel is not the window.
    picture[3] = 40;
    assert_eq!(transparent_margins(&picture, w, h), [2, 1, 3, 3]);
    assert_eq!(transparent_margins(&picture, w, h + 1), [0; 4]);
    assert_eq!(transparent_margins(&[0; 16], 2, 2), [0; 4]);
}

#[test]
fn a_translucent_window_keeps_its_background() {
    let (w, h) = (10_u32, 8_u32);
    let mut picture = vec![0_u8; (w * h * 4) as usize];
    for y in 1..7 {
        for x in 1..9 {
            picture[((y * w + x) * 4 + 3) as usize] = 240;
        }
    }
    // Solid text on it.
    picture[((3 * w + 3) * 4 + 3) as usize] = 255;
    assert_eq!(transparent_margins(&picture, w, h), [1, 1, 1, 1]);
}

#[test]
fn the_cast_size_is_read_from_what_gstreamer_prints() {
    let log = "x.GstPad:src: caps = video/x-raw, format=(string)BGRA, width=(int)10\n\
        x.GstPad:src: caps = video/x-raw, width=(int)1534, height=(int)1048, format=(string)RGBA\n";
    assert_eq!(rgba_size(log), Some((1534, 1048)));
    assert_eq!(rgba_size("Setting pipeline to PAUSED"), None);
}
