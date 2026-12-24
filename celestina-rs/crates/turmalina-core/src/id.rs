//! DeviceId: stable, bounded, lowercase identity string of a peripheral.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Longest id in bytes.
pub const ID_MAX: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdError {
    Empty,
    TooLong,
    /// A byte outside `[a-z0-9:._-]`.
    BadByte(char),
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdError::Empty => write!(f, "device id is empty"),
            IdError::TooLong => write!(f, "device id is longer than {ID_MAX} bytes"),
            IdError::BadByte(c) => {
                write!(f, "device id has a character outside [a-z0-9:._-]: {c:?}")
            }
        }
    }
}

impl std::error::Error for IdError {}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(String);

fn ok_byte(c: char) -> bool {
    matches!(c, 'a'..='z' | '0'..='9' | ':' | '.' | '_' | '-')
}

impl DeviceId {
    pub fn parse(s: &str) -> Result<DeviceId, IdError> {
        if s.is_empty() {
            return Err(IdError::Empty);
        }
        if s.len() > ID_MAX {
            return Err(IdError::TooLong);
        }
        if let Some(c) = s.chars().find(|c| !ok_byte(*c)) {
            return Err(IdError::BadByte(c));
        }
        Ok(DeviceId(s.to_string()))
    }

    /// Logitech: model id plus unit id from HID++ feature `0x0003`.
    pub fn logitech(model: u32, unit: u32) -> DeviceId {
        DeviceId(format!("logi:{model:08x}:{unit:08x}"))
    }

    /// Bluetooth address, any case; stored lowercase.
    pub fn bluetooth(addr: &str) -> Result<DeviceId, IdError> {
        DeviceId::parse(&format!("bt:{}", addr.to_ascii_lowercase()))
    }

    /// `vendor:product`, plus the serial when there is one. A serial's other characters become
    /// `_` and the id is cut at 64 bytes.
    pub fn usb(vendor: u16, product: u16, serial: Option<&str>) -> DeviceId {
        let mut id = format!("usb:{vendor:04x}:{product:04x}");
        if let Some(serial) = serial.filter(|s| !s.is_empty()) {
            id.push(':');
            for c in serial.chars() {
                let c = c.to_ascii_lowercase();
                id.push(if ok_byte(c) { c } else { '_' });
            }
            id.truncate(ID_MAX);
        }
        DeviceId(id)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for DeviceId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for DeviceId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        DeviceId::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// A device control's id (HID++ cid). A string on the wire (`"0x00c3"`) so it can key a TOML table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ControlId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlIdError;

impl fmt::Display for ControlIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "control id must look like \"0x00c3\"")
    }
}

impl std::error::Error for ControlIdError {}

impl fmt::Display for ControlId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:04x}", self.0)
    }
}

impl std::str::FromStr for ControlId {
    type Err = ControlIdError;
    fn from_str(s: &str) -> Result<ControlId, ControlIdError> {
        let hex = s.strip_prefix("0x").ok_or(ControlIdError)?;
        u16::from_str_radix(hex, 16)
            .map(ControlId)
            .map_err(|_| ControlIdError)
    }
}

impl Serialize for ControlId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ControlId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_rejects_other_bytes() {
        assert_eq!(DeviceId::parse(""), Err(IdError::Empty));
        assert_eq!(DeviceId::parse("AB"), Err(IdError::BadByte('A')));
        assert_eq!(DeviceId::parse("a b"), Err(IdError::BadByte(' ')));
        assert_eq!(DeviceId::parse("\u{f1}"), Err(IdError::BadByte('\u{f1}')));
        assert_eq!(DeviceId::parse(&"a".repeat(65)), Err(IdError::TooLong));
        assert!(DeviceId::parse(&"a".repeat(64)).is_ok());
        assert!(serde_json::from_str::<DeviceId>("\"X\"").is_err());
        assert!(DeviceId::parse("usb:046d:c52b_1.0-x").is_ok());
    }

    #[test]
    fn constructors_build_valid_ids() {
        let id = DeviceId::logitech(0xb034, 0x1234abcd);
        assert_eq!(DeviceId::parse(id.as_str()).as_ref(), Ok(&id));
        let bt = DeviceId::bluetooth("AA:BB:CC:DD:EE:FF").unwrap();
        assert_eq!(bt.as_str(), "bt:aa:bb:cc:dd:ee:ff");
        let usb = DeviceId::usb(0x054c, 0x0ce6, Some("AB 12/\u{e9}"));
        assert!(DeviceId::parse(usb.as_str()).is_ok());
        let long = DeviceId::usb(1, 2, Some(&"z".repeat(200)));
        assert_eq!(long.as_str().len(), ID_MAX);
    }
}
