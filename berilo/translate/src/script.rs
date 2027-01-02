//! The script of Berilo's isolated world for page translation: it reads a page's text and puts the translation in its place.

const TRANSLATE: &str = include_str!("../script/translate.js");

/// The source to run at document start, in a world of Berilo's own.
///
/// `report` is a JavaScript expression for a function that takes one text
/// (see [`crate::message::Report::parse`]); `hear`, one for a function that
/// takes the function to call with each text of [`crate::message::text`].
/// They are code: `'static` keeps them Berilo's own constants, never text of
/// a page.
pub fn script(report: &'static str, hear: &'static str) -> String {
    format!(
        "(() => {{\nconst report = {report};\nconst hear = {hear};\n{TRANSLATE}\nstart();\n}})();\n"
    )
}
