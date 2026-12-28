// language-contract: product-copy
//! What a person reads on the live notice of a file transfer with the phone.

/// Which way the file travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Receive,
    Send,
}

pub(crate) const APP_NAME: &str = "Magnetita";
pub(crate) const CANCEL: &str = "Cancelar";

/// The longest file or device name a notice carries, in characters.
const NAME_CHARS: usize = 80;

fn clip(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(NAME_CHARS)
        .collect()
}

pub(crate) fn summary(direction: Direction, file: &str) -> String {
    let verb = match direction {
        Direction::Receive => "Recibiendo",
        Direction::Send => "Enviando",
    };
    format!("{verb} {}", clip(file))
}

/// `Del Pixel · 410 de 506 MB`, both sizes in the unit of the total.
pub(crate) fn body(direction: Direction, device: &str, done: u64, total: u64) -> String {
    let from = match direction {
        Direction::Receive => "Del",
        Direction::Send => "Al",
    };
    let device = clip(device);
    let amount = if total < 1_000_000 {
        format!("{} de {} KB", done / 1_000, total / 1_000)
    } else if total < 1_000_000_000 {
        format!("{} de {} MB", done / 1_000_000, total / 1_000_000)
    } else {
        let gb = |bytes: u64| {
            let tenths = bytes / 100_000_000;
            format!("{},{}", tenths / 10, tenths % 10)
        };
        format!("{} de {} GB", gb(done), gb(total))
    };
    format!("{from} {device} \u{b7} {amount}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_notice_reads_in_the_unit_of_its_total() {
        assert_eq!(
            summary(Direction::Receive, "VID_2041.mp4"),
            "Recibiendo VID_2041.mp4"
        );
        assert_eq!(
            body(Direction::Receive, "Pixel", 410_000_000, 506_000_000),
            "Del Pixel \u{b7} 410 de 506 MB"
        );
        assert_eq!(
            body(Direction::Send, "Pixel", 500_000_000, 2_500_000_000),
            "Al Pixel \u{b7} 0,5 de 2,5 GB"
        );
    }
}
