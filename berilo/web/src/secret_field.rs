//! The vault menu's masked field over the toolkit's `SecretInput` (locked size, wiped on drop, dots only; the pinentry's approach), filled with the value being edited.

use celestina_app::{
    controls::{secret_text_field_of_enabled, text_field_of},
    Key, SecretInput, ViewCx,
};
use celestina_ui::View;
use zeroize::Zeroizing;

use berilo_vault_io::menu::Text;

/// What the field holds.
pub fn read(input: &SecretInput) -> Text {
    let mut bytes = buffer();
    // Writing to a `Vec` cannot fail.
    let _ = input.write_to(&mut *bytes);
    Text::new(std::str::from_utf8(&bytes).unwrap_or_default())
}

/// Whether the field holds `value`.
pub fn holds(input: &SecretInput, value: &str) -> bool {
    let mut bytes = buffer();
    let _ = input.write_to(&mut *bytes);
    bytes.as_slice() == value.as_bytes()
}

/// Sized past a `Secret`, so that it never moves and leaves no copy.
fn buffer() -> Zeroizing<Vec<u8>> {
    Zeroizing::new(Vec::with_capacity(1024))
}

/// The field: dots, or the `revealed` value; typing goes to `input` either way.
pub fn view(input: &SecretInput, revealed: Option<&str>, cx: &ViewCx<'_>) -> View {
    let key: Key = input.key();
    match revealed {
        Some(value) => text_field_of(key, value, "", None, true, cx),
        None => secret_text_field_of_enabled(key, input.state(), "", None, true, cx),
    }
}
