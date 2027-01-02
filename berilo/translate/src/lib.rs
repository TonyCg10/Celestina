//! Page translation without the page's view (threat model 6.14 to 6.16): which models exist, which languages a page
//! and the person's rules are in, the models kept on disk, the yes each download needs, each page's
//! translation, the script that reads and writes the page, the text waiting for the translator and the engine it runs.

#![forbid(unsafe_code)]

pub mod catalogue;
pub mod desk;
pub mod language;
pub mod message;
pub mod page;
pub mod queue;
pub mod rules;
pub mod script;
pub mod store;
pub mod translator;

pub use catalogue::{may_fetch, File, Kind, Model, Route};
pub use desk::{Desk, Ended, Next, Reason, Shown, Step, Trouble};
pub use language::{page_language, Lang};
pub use page::{Arrival, Card, Ends, Fault, Found, Offers, Page, Stage};
pub use queue::{Batch, BatchId, Block, Failure, Told};
pub use rules::{Adding, Rule, Rules};
