//! The pages that are not a capability group: a device with no driver, an
//! offline one and the window with no device; and the mouse's rows.

pub mod buttons;
pub mod earbuds;
pub mod empty;
pub mod gamepad;
pub mod generic;
pub mod keyboard;
pub mod offline;
pub mod parts;
pub mod pointer;
pub mod rows;

/// The value a row of the keyboard, earbuds or gamepad pages sets for
/// `edit`, when it means one.
pub fn set_of(
    device: &turmalina_core::Device,
    part: parts::Part,
    edit: &crate::app::Edit,
) -> Option<turmalina_core::SetValue> {
    keyboard::set(device, part, edit)
        .or_else(|| earbuds::set(device, part, edit))
        .or_else(|| gamepad::set(device, part, edit))
}
