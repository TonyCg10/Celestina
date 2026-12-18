//! `app_icons` (capability 15): the icons of the phone's apps, asked by
//! package and `versionCode` so only new or changed icons travel.

use crate::bound::{self, APP_ICON_SIDE, MAX_APP_ICONS, MAX_APP_ICON_PNG, MAX_PACKAGE};
use crate::codec::{self, required, Map};
use crate::error::DecodeError;

/// One app of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppVersion {
    pub package: String,
    /// The `versionCode` whose icon the desktop holds; 0 for none.
    pub version_code: u64,
}

/// Desktop → phone: the icons of these apps, at most [`MAX_APP_ICONS`]. Kind 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIconsRequest {
    pub apps: Vec<AppVersion>,
}

/// One app of a reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIcon {
    pub package: String,
    /// The installed `versionCode`; 0 when the phone has no such app.
    pub version_code: u64,
    /// A PNG of at most [`APP_ICON_SIDE`] px a side and [`MAX_APP_ICON_PNG`]
    /// bytes; empty when the icon the desktop holds is current, or there is
    /// none. The bytes are the peer's: check [`is_icon_png`] before use.
    pub png: Vec<u8>,
}

/// Phone → desktop: the answer to one request. Kind 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIcons {
    pub entries: Vec<AppIcon>,
}

/// Whether `png` starts as a PNG whose header declares a picture of 1 to
/// [`APP_ICON_SIDE`] px a side, within [`MAX_APP_ICON_PNG`] bytes. The pixels
/// are not decoded here; whoever draws them decodes with its own bounds.
pub fn is_icon_png(png: &[u8]) -> bool {
    const HEAD: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
    let side = |at: usize| {
        png.get(at..at + 4)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(u32::from_be_bytes)
            .filter(|side| (1..=APP_ICON_SIDE).contains(side))
    };
    png.len() <= MAX_APP_ICON_PNG
        && png.starts_with(HEAD)
        && side(HEAD.len()).is_some()
        && side(HEAD.len() + 4).is_some()
}

impl AppIconsRequest {
    pub const KIND: u16 = 1;

    pub fn encode(&self) -> Vec<u8> {
        let mut m = Map::new(1).list(0, self.apps.len());
        for app in &self.apps {
            m = m.item(
                &Map::new(2)
                    .text(0, &app.package)
                    .u64(1, app.version_code)
                    .finish(),
            );
        }
        m.finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut apps = None;
        codec::read(body, "app icons request", |k, d| {
            match k {
                0 => {
                    apps = Some(codec::read_list(d, "apps", MAX_APP_ICONS, |d| {
                        let (mut package, mut version) = (None, 0);
                        codec::read_map(d, "app", |k, d| {
                            match k {
                                0 => package = Some(bound::text(d, "package", MAX_PACKAGE)?),
                                1 => version = bound::u64(d, "version_code")?,
                                _ => return Ok(false),
                            }
                            Ok(true)
                        })?;
                        Ok(AppVersion {
                            package: required(package, "package")?,
                            version_code: version,
                        })
                    })?)
                }
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            apps: required(apps, "apps")?,
        })
    }
}

impl AppIcons {
    pub const KIND: u16 = 2;

    pub fn encode(&self) -> Vec<u8> {
        let mut m = Map::new(1).list(0, self.entries.len());
        for entry in &self.entries {
            m = m.item(
                &Map::new(3)
                    .text(0, &entry.package)
                    .u64(1, entry.version_code)
                    .bytes(2, &entry.png)
                    .finish(),
            );
        }
        m.finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut entries = None;
        codec::read(body, "app icons", |k, d| {
            match k {
                0 => {
                    entries = Some(codec::read_list(d, "entries", MAX_APP_ICONS, |d| {
                        let (mut package, mut version, mut png) = (None, 0, Vec::new());
                        codec::read_map(d, "app icon", |k, d| {
                            match k {
                                0 => package = Some(bound::text(d, "package", MAX_PACKAGE)?),
                                1 => version = bound::u64(d, "version_code")?,
                                2 => png = bound::bytes(d, "png", MAX_APP_ICON_PNG)?,
                                _ => return Ok(false),
                            }
                            Ok(true)
                        })?;
                        Ok(AppIcon {
                            package: required(package, "package")?,
                            version_code: version,
                            png,
                        })
                    })?)
                }
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            entries: required(entries, "entries")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::testing::{hex, unhex};
    use crate::envelope::Envelope;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&height.to_be_bytes());
        png
    }

    #[test]
    fn golden_vectors_round_trip() {
        let request = AppIconsRequest {
            apps: vec![AppVersion {
                package: "a.b".into(),
                version_code: 7,
            }],
        };
        let reply = AppIcons {
            entries: vec![AppIcon {
                package: "a.b".into(),
                version_code: 8,
                png: vec![1, 2],
            }],
        };
        let asked = "a10081a20063612e620107";
        let answered = "a10081a30063612e62010802420102";
        assert_eq!(hex(&request.encode()), asked);
        assert_eq!(AppIconsRequest::decode(&unhex(asked)).unwrap(), request);
        assert_eq!(hex(&reply.encode()), answered);
        assert_eq!(AppIcons::decode(&unhex(answered)).unwrap(), reply);
    }

    #[test]
    fn what_is_over_a_bound_is_refused() {
        let entry = AppIcon {
            package: "a.b".into(),
            version_code: 1,
            png: Vec::new(),
        };
        let many = AppIcons {
            entries: vec![entry.clone(); MAX_APP_ICONS + 1],
        };
        assert_eq!(
            AppIcons::decode(&many.encode()),
            Err(DecodeError::TooMany {
                what: "entries",
                max: MAX_APP_ICONS,
                len: MAX_APP_ICONS + 1
            })
        );
        let large = AppIcons {
            entries: vec![AppIcon {
                png: vec![0; MAX_APP_ICON_PNG + 1],
                ..entry.clone()
            }],
        };
        assert_eq!(
            AppIcons::decode(&large.encode()),
            Err(DecodeError::TooLong {
                what: "png",
                max: MAX_APP_ICON_PNG,
                len: MAX_APP_ICON_PNG + 1
            })
        );
        let long = AppIconsRequest {
            apps: vec![AppVersion {
                package: "a".repeat(MAX_PACKAGE + 1),
                version_code: 0,
            }],
        };
        assert!(AppIconsRequest::decode(&long.encode()).is_err());
    }

    #[test]
    fn the_largest_reply_fits_one_envelope() {
        let reply = AppIcons {
            entries: vec![
                AppIcon {
                    package: "a".repeat(MAX_PACKAGE),
                    version_code: u64::MAX,
                    png: vec![0; MAX_APP_ICON_PNG],
                };
                MAX_APP_ICONS
            ],
        };
        let envelope = Envelope {
            capability: crate::capability::APP_ICONS,
            kind: AppIcons::KIND,
            id: 0,
            body: reply.encode(),
        };
        assert!(envelope.body.len() <= bound::MAX_BYTES);
        assert_eq!(Envelope::decode(&envelope.encode()).unwrap(), envelope);
    }

    #[test]
    fn only_a_small_png_counts_as_an_icon() {
        assert!(is_icon_png(&png(96, 96)));
        assert!(is_icon_png(&png(1, 48)));
        assert!(!is_icon_png(&png(97, 96)));
        assert!(!is_icon_png(&png(0, 1)));
        assert!(!is_icon_png(b"\xff\xd8\xff\xe0 not a png at all....."));
        assert!(!is_icon_png(&png(96, 96)[..20]));
        let mut heavy = png(96, 96);
        heavy.resize(MAX_APP_ICON_PNG + 1, 0);
        assert!(!is_icon_png(&heavy));
    }
}
