//! Turmalina: the suite's hub for peripherals, on `celestina-app`. Product
//! copy is in [`copy`]; the daemon `turmalinad` does every device's IO.
//!
//! [`app::Turmalina`] is the one `App` value: the side list ([`side`]), the
//! top bar and the page of the selected device ([`page`]), whose plates are
//! one per capability group ([`page::Group`]). Its data comes from a
//! [`source::Source`]: the daemon over the bus or the preview's fake devices.
#![forbid(unsafe_code)]

pub mod action_menu;
pub mod app;
pub mod colour;
pub mod copy;
pub mod dialogs;
pub mod look;
pub mod page;
pub mod pages;
pub mod pairing;
pub mod profiles;
pub mod side;
pub mod source;

#[cfg(test)]
mod tests;
