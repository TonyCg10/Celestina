//! The Island's live activities: what each can be asked to do and which show
//! beside the time, which below it and what stays as a trace once collapsed.

pub use celestina_settings::island::{Kind, Place, Places};

/// Something that is running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    pub id: u64,
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    /// Percent, when the source gives one.
    pub progress: Option<u8>,
    pub started_ms: u64,
    /// Never takes a side of the time: it shows only as a card below.
    pub wide: bool,
    /// Its source is on hold: a paused recording or player.
    pub paused: bool,
    /// A call nobody has answered: its card stays open by itself.
    pub ringing: bool,
    /// Its discard was pressed once: the next press discards.
    pub armed: bool,
    /// Its source is already ending it: nothing is left to ask of it.
    pub ending: bool,
    /// Its capsule is a bar piece the layout does not have: sent to the bar it
    /// would show nowhere.
    pub no_bar: bool,
}

impl Activity {
    /// Whether it shows on the Island: its kind's place, and a call that
    /// rings whatever was chosen, so no call is missed for an earlier `Hide`.
    #[must_use]
    pub fn on_island(&self, places: &Places) -> bool {
        self.ringing || places.get(self.kind) == Place::Island
    }

    /// Whether a card under the time tells more of it. The kept windows have
    /// none: their segment opens the windows themselves.
    #[must_use]
    pub fn has_card(&self) -> bool {
        self.kind != Kind::Windows
    }

    /// The buttons it has now at `place`: [`actions`] without those its state
    /// gives no use to.
    #[must_use]
    pub fn actions(&self, place: Place) -> Vec<Action> {
        let mut list = actions(self.kind, place);
        list.retain(|action| match action {
            Action::Pause | Action::Resume | Action::Stop | Action::Discard if self.ending => false,
            Action::Pause => !self.paused,
            Action::Resume => self.paused,
            Action::Mute | Action::Answer => self.ringing,
            // A call that rings can be silenced, not put away.
            Action::Hide => !self.ringing,
            Action::ToBar => !self.no_bar,
            _ => true,
        });
        list
    }
}

/// What a button on an activity asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    PlayPause,
    Next,
    Pause,
    Resume,
    Stop,
    Discard,
    Cancel,
    Mute,
    Answer,
    HangUp,
    Hide,
    ToBar,
    ToIsland,
}

/// Where the laid-out activities go, as ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub left: Option<u64>,
    pub right: Option<u64>,
    /// Short activities that found no side and whose card is shut.
    pub overflow: usize,
    /// The one activity whose card is open.
    pub below: Option<u64>,
    /// The first wide activity whose card is shut: nothing but the time stands
    /// for it.
    pub waiting: Option<u64>,
    /// Progress to draw on the collapsed Island, in percent, of the first
    /// activity that shows it nowhere else.
    pub trace: Option<u8>,
}

/// The buttons of an activity of `kind` shown at `place`: what the source
/// takes, then where it can move. Those that depend on its state are all
/// listed; [`Activity::actions`] keeps the ones in use.
#[must_use]
pub fn actions(kind: Kind, place: Place) -> Vec<Action> {
    let mut list = match kind {
        Kind::Call => vec![Action::Mute, Action::Answer, Action::HangUp],
        Kind::Recording => vec![Action::Pause, Action::Resume, Action::Stop, Action::Discard],
        Kind::Transfer => vec![Action::Cancel],
        Kind::Music => vec![Action::PlayPause, Action::Next],
        Kind::Eject | Kind::Progress | Kind::Windows => Vec::new(),
    };
    match place {
        Place::Bar if kind.has_capsule() => list.extend([Action::ToIsland, Action::Hide]),
        Place::Hidden => {
            list.push(Action::ToIsland);
            if kind.has_capsule() {
                list.push(Action::ToBar);
            }
        }
        Place::Island | Place::Bar => {
            if kind.has_capsule() {
                list.push(Action::ToBar);
            }
            list.push(Action::Hide);
        }
    }
    list
}

/// Lays out the activities whose place is the Island, by kind priority and
/// then by age: the first two short ones on the sides, and the ringing, the
/// hovered or the announced one, in that order, as the card below. A short one whose card is
/// open leaves its side empty: nobody takes it meanwhile, so nothing moves
/// under the pointer that opened the card.
#[must_use]
pub fn layout(
    list: &[Activity],
    places: &Places,
    announced: Option<u64>,
    hovered: Option<u64>,
) -> Layout {
    let mut island: Vec<&Activity> = list
        .iter()
        .filter(|activity| activity.on_island(places))
        .collect();
    island.sort_by_key(|activity| (activity.kind, activity.started_ms, activity.id));

    let ringing = island.iter().find(|a| a.ringing).map(|a| a.id);
    let below = [ringing, hovered, announced]
        .into_iter()
        .flatten()
        .find(|id| {
            island
                .iter()
                .any(|activity| activity.id == *id && activity.has_card())
        });
    let shut = |activity: &&&Activity| Some(activity.id) != below;
    let short: Vec<&Activity> = island.iter().copied().filter(|a| !a.wide).collect();
    let side = |index: usize| short.get(index).filter(shut).map(|a| a.id);
    let (left, right) = (side(0), side(1));
    let trace = island
        .iter()
        .filter(|a| below.is_none() && ![left, right].contains(&Some(a.id)))
        .find_map(|a| a.progress)
        .map(|percent| percent.min(100));
    Layout {
        left,
        right,
        overflow: short.iter().skip(2).filter(shut).count(),
        below,
        waiting: island.iter().filter(shut).find(|a| a.wide).map(|a| a.id),
        trace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(id: u64, kind: Kind, started_ms: u64) -> Activity {
        Activity {
            id,
            kind,
            title: String::new(),
            detail: String::new(),
            progress: None,
            started_ms,
            wide: false,
            paused: false,
            ringing: false,
            armed: false,
            ending: false,
            no_bar: false,
        }
    }

    fn wide(id: u64, kind: Kind, progress: Option<u8>) -> Activity {
        Activity {
            wide: true,
            progress,
            ..activity(id, kind, 0)
        }
    }

    #[test]
    fn kept_windows_take_a_side_and_open_no_card() {
        let list = [activity(1, Kind::Windows, 0)];
        let shown = layout(&list, &Places::default(), Some(1), Some(1));
        assert_eq!((shown.left, shown.below), (Some(1), None));
    }

    #[test]
    fn two_short_activities_take_both_sides_by_priority() {
        let list = [
            activity(1, Kind::Music, 0),
            activity(2, Kind::Recording, 50),
        ];
        let shown = layout(&list, &Places::default(), None, None);
        assert_eq!((shown.left, shown.right), (Some(2), Some(1)));
        assert_eq!(shown.overflow, 0);

        // The same kind: the older one first.
        let list = [
            activity(3, Kind::Progress, 20),
            activity(4, Kind::Progress, 10),
        ];
        let shown = layout(&list, &Places::default(), None, None);
        assert_eq!((shown.left, shown.right), (Some(4), Some(3)));
    }

    #[test]
    fn third_counts_as_overflow() {
        let list = [
            activity(1, Kind::Music, 0),
            activity(2, Kind::Call, 0),
            activity(3, Kind::Transfer, 0),
            activity(4, Kind::Windows, 0),
        ];
        let shown = layout(&list, &Places::default(), None, None);
        assert_eq!((shown.left, shown.right), (Some(2), Some(3)));
        assert_eq!(shown.overflow, 2);
    }

    #[test]
    fn hidden_and_bar_are_not_laid_out() {
        let mut places = Places::default();
        places.set(Kind::Recording, Place::Hidden);
        places.set(Kind::Music, Place::Bar);
        let list = [
            activity(1, Kind::Music, 0),
            wide(2, Kind::Recording, Some(10)),
            activity(3, Kind::Eject, 0),
        ];
        let shown = layout(&list, &places, Some(2), Some(2));
        assert_eq!(
            shown,
            Layout {
                left: Some(3),
                ..Layout::default()
            }
        );
    }

    #[test]
    fn wide_goes_below_only_while_announced_or_hovered() {
        let list = [
            wide(1, Kind::Transfer, None),
            wide(2, Kind::Call, None),
            activity(3, Kind::Music, 0),
        ];
        let places = Places::default();
        let collapsed = layout(&list, &places, None, None);
        assert_eq!(collapsed.below, None);
        assert_eq!((collapsed.left, collapsed.overflow), (Some(3), 0));

        assert_eq!(layout(&list, &places, Some(1), None).below, Some(1));
        assert_eq!(layout(&list, &places, None, Some(2)).below, Some(2));
        // The pointer wins over an announcement.
        assert_eq!(layout(&list, &places, Some(2), Some(1)).below, Some(1));
        // One that is gone opens no card.
        assert_eq!(layout(&list, &places, Some(9), None).below, None);
        // The time stands for the first one that is shut.
        assert_eq!(collapsed.waiting, Some(2));
        assert_eq!(layout(&list, &places, Some(2), None).waiting, Some(1));
    }

    #[test]
    fn a_short_one_opens_its_card_and_leaves_its_side_empty() {
        let list = [
            activity(1, Kind::Recording, 0),
            activity(2, Kind::Transfer, 0),
            activity(3, Kind::Music, 0),
        ];
        let places = Places::default();
        let open = layout(&list, &places, None, Some(1));
        assert_eq!(open.below, Some(1));
        assert_eq!((open.left, open.right), (None, Some(2)));
        assert_eq!(open.overflow, 1, "nobody takes the empty side");
        // One without a side leaves the count while its card is open.
        let third = layout(&list, &places, Some(3), None);
        assert_eq!((third.left, third.right), (Some(1), Some(2)));
        assert_eq!((third.below, third.overflow), (Some(3), 0));
    }

    #[test]
    fn a_side_that_shows_its_progress_leaves_no_trace() {
        let mut copy = activity(1, Kind::Progress, 0);
        copy.progress = Some(40);
        assert_eq!(layout(&[copy], &Places::default(), None, None).trace, None);
    }

    #[test]
    fn the_buttons_follow_the_state() {
        let mut recording = activity(1, Kind::Recording, 0);
        assert!(!recording.actions(Place::Island).contains(&Action::Resume));
        recording.paused = true;
        assert!(!recording.actions(Place::Island).contains(&Action::Pause));
        assert!(recording.actions(Place::Island).contains(&Action::Resume));

        let mut call = activity(2, Kind::Call, 0);
        call.ringing = true;
        assert!(call.actions(Place::Island).contains(&Action::Answer));
        call.ringing = false;
        assert_eq!(
            call.actions(Place::Island),
            [Action::HangUp, Action::Hide],
            "an answered call"
        );
    }

    #[test]
    fn a_ringing_call_wins_over_the_pointer() {
        let mut call = wide(1, Kind::Call, None);
        call.ringing = true;
        let list = [call, activity(2, Kind::Recording, 0)];
        let places = Places::default();
        assert_eq!(layout(&list, &places, None, Some(2)).below, Some(1));
    }

    #[test]
    fn nothing_goes_to_a_bar_without_its_piece() {
        let mut music = activity(1, Kind::Music, 0);
        assert!(music.actions(Place::Island).contains(&Action::ToBar));
        music.no_bar = true;
        for place in [Place::Island, Place::Hidden] {
            assert!(!music.actions(place).contains(&Action::ToBar));
        }
    }

    #[test]
    fn ringing_never_collapses() {
        let mut call = wide(1, Kind::Call, None);
        call.ringing = true;
        let mut places = Places::default();
        places.set(Kind::Call, Place::Hidden);
        assert_eq!(
            layout(&[call.clone()], &places, Some(1), None).below,
            Some(1)
        );
        assert!(!call.actions(Place::Island).contains(&Action::Hide));
        assert!(!call.actions(Place::Hidden).contains(&Action::Hide));

        let mut recording = activity(2, Kind::Recording, 0);
        recording.ending = true;
        assert_eq!(
            recording.actions(Place::Island),
            [Action::ToBar, Action::Hide]
        );
    }

    #[test]
    fn trace_is_the_top_progress_when_collapsed() {
        let mut music = activity(1, Kind::Music, 0);
        music.progress = Some(30);
        let list = [
            music,
            wide(2, Kind::Transfer, Some(200)),
            activity(3, Kind::Call, 0),
        ];
        let places = Places::default();
        assert_eq!(layout(&list, &places, None, None).trace, Some(100));
        assert_eq!(layout(&list, &places, Some(2), None).trace, None);
    }

    #[test]
    fn terminate_is_not_hide() {
        let shown = actions(Kind::Recording, Place::Island);
        assert!(shown.contains(&Action::Stop) && shown.contains(&Action::Hide));
        let hidden = actions(Kind::Recording, Place::Hidden);
        assert!(hidden.contains(&Action::Stop) && !hidden.contains(&Action::Hide));
        assert!(hidden.contains(&Action::ToIsland));

        // Only kinds with a capsule of their own go to the bar.
        assert!(actions(Kind::Music, Place::Island).contains(&Action::ToBar));
        for kind in [Kind::Call, Kind::Eject, Kind::Progress, Kind::Windows] {
            assert!(!actions(kind, Place::Island).contains(&Action::ToBar));
            assert!(!actions(kind, Place::Hidden).contains(&Action::ToBar));
        }
        assert_eq!(
            actions(Kind::Transfer, Place::Bar),
            [Action::Cancel, Action::ToIsland, Action::Hide]
        );
    }
}
