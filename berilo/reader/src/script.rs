//! The script of Berilo's isolated world for reading mode: the vendored Readability joined with the house view.

const READERABLE: &str = include_str!("../third-party/readability/Readability-readerable.js");
const READABILITY: &str = include_str!("../third-party/readability/Readability.js");
const READER: &str = include_str!("../script/reader.js");

/// No frame but the tab's own web page goes further.
const GATE: &str = r#"if (window !== window.top || !/^https?:$/.test(location.protocol)) return;"#;

/// The source to run at document start, in a world of Berilo's own.
///
/// `report` is a JavaScript expression for a function that takes one word
/// (see [`crate::Message::parse`]); `hear`, one for a function that takes the
/// function to call with each text of [`crate::text`]. They are code:
/// `'static` keeps them Berilo's own constants, never text of a page.
pub fn script(report: &'static str, hear: &'static str) -> String {
    format!(
        "(() => {{\n{GATE}\nconst report = {report};\nconst hear = {hear};\n\
         {READERABLE}\n{READABILITY}\n{READER}\nstart();\n}})();\n"
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sha2::{Digest, Sha256};

    use super::*;

    const SUMS: &str = include_str!("../third-party/readability/SHA256SUMS");

    #[test]
    fn the_vendored_files_are_upstreams_bytes() {
        let sums: BTreeMap<&str, &str> = SUMS
            .lines()
            .filter_map(|line| line.split_once("  "))
            .map(|(sum, name)| (name, sum))
            .collect();
        let here = [
            (
                "LICENSE.md",
                include_str!("../third-party/readability/LICENSE.md"),
            ),
            ("Readability-readerable.js", READERABLE),
            ("Readability.js", READABILITY),
        ];
        assert_eq!(here.len(), sums.len());
        for (name, text) in here {
            let sum: String = Sha256::digest(text)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(sums.get(name), Some(&sum.as_str()), "{name}");
        }
    }
}
