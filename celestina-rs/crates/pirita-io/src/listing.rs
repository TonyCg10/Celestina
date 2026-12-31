//! What a list of programs shows: its scope, the filter over it, how many it
//! hides and why it is empty.

use pirita_core::{Activity, BottleSlug, ListSection, Listing};

use crate::library::{Library, ProgramRef};

/// What the segmented control over the grid picks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Recent,
    MostPlayed,
    /// Only the hidden programs; offered while the list has some.
    Hidden,
}

/// Which programs a grid draws before filtering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Loose,
    /// An environment's page, in its file's order.
    Bottle(BottleSlug),
}

impl Scope {
    /// Which hidden flag the scope's list obeys.
    pub fn section(&self) -> ListSection {
        match self {
            Scope::Everything => ListSection::Library,
            Scope::Loose | Scope::Bottle(_) => ListSection::Own,
        }
    }

    /// The programs of the scope, hidden or not.
    fn all<'a>(&self, library: &'a Library) -> Vec<ProgramRef<'a>> {
        match self {
            Scope::Everything => library.programs(),
            Scope::Loose => library.loose_programs(),
            Scope::Bottle(slug) => library.programs_of(slug),
        }
    }
}

/// How many programs of `scope` are hidden.
pub fn hidden_count(library: &Library, scope: &Scope, activity: &Activity) -> usize {
    scope
        .all(library)
        .iter()
        .filter(|p| activity.lists(p.program, scope.section(), Listing::Hidden))
        .count()
}

/// The programs of `scope` that pass `filter` and `query`, in the order the grid shows.
pub fn visible<'a>(
    library: &'a Library,
    scope: &Scope,
    activity: &Activity,
    filter: Filter,
    query: &str,
) -> Vec<ProgramRef<'a>> {
    let query = query.trim().to_lowercase();
    let listing = match filter {
        Filter::Hidden => Listing::Hidden,
        _ => Listing::Visible,
    };
    let mut found: Vec<ProgramRef<'a>> = scope
        .all(library)
        .into_iter()
        .filter(|p| activity.lists(p.program, scope.section(), listing))
        .filter(|p| query.is_empty() || p.program.name.to_lowercase().contains(&query))
        .collect();
    match filter {
        Filter::All | Filter::Hidden if matches!(scope, Scope::Bottle(_)) => {}
        Filter::All | Filter::Hidden => found.sort_by_key(|p| p.program.name.to_lowercase()),
        Filter::Recent => {
            found.retain(|p| activity.totals_of(&p.program.id).last_unix.is_some());
            found.sort_by_key(|p| std::cmp::Reverse(activity.totals_of(&p.program.id).last_unix));
        }
        Filter::MostPlayed => {
            found.retain(|p| activity.totals_of(&p.program.id).total_secs > 0);
            found.sort_by_key(|p| std::cmp::Reverse(activity.totals_of(&p.program.id).total_secs));
        }
    }
    found
}

/// Why a list shows no program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Empty {
    /// Pirita has no programs at all.
    Library,
    /// The environment, or the loose ones, have none.
    Scope,
    /// The list hides all it has, this many.
    Hidden(usize),
    /// Nothing passes the filter or the search.
    NoMatch,
}

/// What the empty list of `scope` under `query` has to say.
pub fn why_empty(library: &Library, scope: &Scope, activity: &Activity, query: &str) -> Empty {
    if library.programs().is_empty() && !matches!(scope, Scope::Bottle(_)) {
        return Empty::Library;
    }
    let all = scope.all(library);
    if all.is_empty() {
        return Empty::Scope;
    }
    if !query.trim().is_empty() {
        return Empty::NoMatch;
    }
    activity
        .all_hidden(all.iter().map(|p| p.program), scope.section())
        .map_or(Empty::NoMatch, Empty::Hidden)
}
