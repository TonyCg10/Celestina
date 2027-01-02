//! The script of Berilo's isolated world that skips the sponsored parts of a watched video.

const SPONSOR: &str = include_str!("../script/sponsor.js");

/// No page but the tab's own on the video site goes further.
const GATE: &str = r#"if (window !== window.top || location.protocol !== "https:" || !["www.youtube.com", "youtube.com", "m.youtube.com"].includes(location.hostname)) return;"#;

/// The source to run at document start, in a world of Berilo's own.
///
/// `report` is a JavaScript expression for a function that takes one word
/// (see [`crate::Report::parse`]); `hear`, one for a function that takes the
/// function to call with each text of [`crate::text`]. They are code:
/// `'static` keeps them Berilo's own constants, never text of a page.
pub fn script(report: &'static str, hear: &'static str) -> String {
    format!(
        "(() => {{\n{GATE}\nconst report = {report};\nconst hear = {hear};\n{SPONSOR}\nstart();\n}})();\n"
    )
}
