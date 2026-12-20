//! Runner identity (a Wine/Proton build chosen for a program).

use serde::{Deserialize, Serialize};

/// A runner's id as the runner catalog names it; empty means none chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunnerId(pub String);
