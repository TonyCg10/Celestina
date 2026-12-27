//! Reads a `Notify` call's pictures on the server's thread: the pixel hints
//! and, for `image-path` or `app_icon` naming a file, that file through the
//! bounded decoder. Never on the render thread; anything doubtful is no
//! picture.

use std::{collections::HashMap, path::Path};

use celestina_shell::{
    notification_picture::{Pixels, RawPicture, MAX_SOURCE_SIDE, PICTURE_SIDE},
    notifications::Image,
};
use zbus::zvariant::{OwnedValue, Value};

/// The pixel hint's spellings that outrank the files.
const DATA_HINTS: [&str; 2] = ["image-data", "image_data"];
/// The oldest spelling, which ranks under `image-path` and `app_icon`.
const LAST_HINT: &str = "icon_data";
/// The longest pixel array copied out of a hint.
const MAX_DATA: usize = (MAX_SOURCE_SIDE * MAX_SOURCE_SIDE * 4) as usize;
/// The raster kinds decoded in process: no SVG, and nothing that starts a
/// child.
const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// What one call sent to be drawn.
#[derive(Debug, Default)]
pub(super) struct Sent {
    /// The pixel hint, else the `image-path` file.
    pub picture: Option<Pixels>,
    /// The `app_icon` file, read only when `picture` is missing.
    pub icon_picture: Option<Pixels>,
    /// The `icon_data` pixels.
    pub last_picture: Option<Pixels>,
}

/// Reads the pictures of a call; `image_path` is the hint's text.
pub(super) fn sent(
    hints: &HashMap<String, OwnedValue>,
    image_path: Option<&str>,
    app_icon: &str,
) -> Sent {
    let picture = DATA_HINTS
        .iter()
        .find_map(|name| pixels_of(hints.get(*name)?))
        .or_else(|| image_path.and_then(file_of));
    let icon_picture = picture.is_none().then(|| file_of(app_icon)).flatten();
    let last_picture = picture
        .is_none()
        .then(|| pixels_of(hints.get(LAST_HINT)?))
        .flatten();
    Sent {
        picture,
        icon_picture,
        last_picture,
    }
}

/// Reads the hint's `(iiibiiay)`, borrowing until its sizes hold.
fn pixels_of(value: &Value<'_>) -> Option<Pixels> {
    let Value::Structure(fields) = value else {
        return None;
    };
    let [Value::I32(width), Value::I32(height), Value::I32(rowstride), Value::Bool(has_alpha), Value::I32(bits), Value::I32(channels), Value::Array(array)] =
        fields.fields()
    else {
        return None;
    };
    // No more than the rows it announces, checked before a byte is copied.
    let announced = usize::try_from(*rowstride)
        .ok()?
        .checked_mul(usize::try_from(*height).ok()?)?;
    if array.len() > announced.min(MAX_DATA) {
        return None;
    }
    let data: Vec<u8> = array
        .iter()
        .map(|byte| match byte {
            Value::U8(byte) => Some(*byte),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Pixels::from_raw(RawPicture {
        width: *width,
        height: *height,
        rowstride: *rowstride,
        has_alpha: *has_alpha,
        bits_per_sample: *bits,
        channels: *channels,
        data: &data,
    })
}

/// The picture of the file `reference` names, when it names one.
fn file_of(reference: &str) -> Option<Pixels> {
    let Some(Image::Path(path)) = Image::read(reference) else {
        return None;
    };
    let path = Path::new(&path);
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    match celestina_image::decode_icon_file(path, PICTURE_SIDE) {
        Ok(icon) => Pixels::from_rgba(&icon.rgba, icon.width, icon.height),
        Err(err) => {
            tracing::debug!(%err, "a notification picture file was not read");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(width: i32, data: Vec<u8>) -> OwnedValue {
        let value = Value::from((width, 1_i32, width * 4, true, 8_i32, 4_i32, data));
        OwnedValue::try_from(value).expect("owned")
    }

    fn hints(name: &str, value: OwnedValue) -> HashMap<String, OwnedValue> {
        HashMap::from([(name.to_owned(), value)])
    }

    /// A scratch PNG of `width × height`, half transparent, removed on drop.
    struct Png(std::path::PathBuf);

    impl Png {
        fn new(name: &str, width: u32, height: u32) -> Png {
            let path = std::env::temp_dir().join(format!(
                "celestina-notice-{}-{name} \u{e1}.png",
                std::process::id()
            ));
            image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 128]))
                .save(&path)
                .expect("fixture");
            Png(path)
        }

        fn url(&self) -> String {
            let path = self.0.to_str().expect("utf-8");
            format!(
                "file://{}",
                path.replace(' ', "%20").replace('\u{e1}', "%C3%A1")
            )
        }
    }

    impl Drop for Png {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_pixel_hint_is_read_and_a_false_one_is_not() {
        let read = |width, data| sent(&hints("image-data", value(width, data)), None, "").picture;
        assert_eq!(
            read(1, vec![9, 8, 7, 255]).expect("pixels").rgba(),
            &[9, 8, 7, 255]
        );
        assert_eq!(read(4, vec![0; 4]), None, "too short");
        assert_eq!(read(1, vec![0; 64]), None, "longer than its rows");
        let text = OwnedValue::try_from(Value::from("x")).expect("owned");
        assert_eq!(sent(&hints("image-data", text), None, "").picture, None);
    }

    #[test]
    fn a_screenshot_sized_png_behind_an_encoded_url_is_read_with_its_alpha() {
        let png = Png::new("big", 3840, 2160);
        let pixels = file_of(&png.url()).expect("pixels");
        assert_eq!(pixels.side(), PICTURE_SIDE);
        let middle = (PICTURE_SIDE * PICTURE_SIDE / 2 + PICTURE_SIDE / 2) as usize * 4;
        assert_eq!(&pixels.rgba()[middle..middle + 4], &[10, 20, 30, 128]);
    }

    #[test]
    fn the_app_icon_is_read_only_without_a_picture_and_icon_data_ranks_last() {
        let png = Png::new("icon", 8, 8);
        let url = png.url();
        let alone = sent(&hints("icon_data", value(1, vec![1; 4])), None, &url);
        assert!(alone.picture.is_none());
        assert!(alone.icon_picture.is_some() && alone.last_picture.is_some());
        let with = sent(&hints("image_data", value(1, vec![1; 4])), None, &url);
        assert!(with.picture.is_some());
        assert!(with.icon_picture.is_none() && with.last_picture.is_none());
    }

    #[test]
    fn only_a_raster_file_that_exists_is_read() {
        assert_eq!(file_of("firefox"), None);
        assert_eq!(file_of("/nonexistent/a.png"), None);
        assert_eq!(file_of("/dev/zero.png"), None);
        assert_eq!(file_of("/etc/passwd"), None);
    }
}
