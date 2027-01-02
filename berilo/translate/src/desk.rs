//! Asking for models and following their download: no file is named to the engine before the person's yes.
//! One question or download at a time for the whole browser. State alone: the caller fetches and keeps.

use crate::{
    catalogue::{File, Model, Route},
    Lang, Rule,
};

/// What the models are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// To translate the page in front.
    Page,
    /// For a new "always translate" rule, in the place of one into
    /// `replaces`.
    Rule { replaces: Option<Lang> },
    /// A rule that waits for its download: the yes was given with it, so
    /// nothing is asked nor shown.
    Waiting,
}

/// Why a download ended without its models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Offline,
    /// The server answered something else than the file, for now.
    Server,
    /// The server says it will not give the file: asking again changes
    /// nothing.
    Refused,
    /// What came is not the catalogue's file, or the server sent Berilo to
    /// another host. Nothing of it was kept.
    Wrong,
    /// The file could not be written.
    Disk,
}

impl Trouble {
    /// Whether a rule keeps waiting after it: trying again may work.
    pub fn passes(self) -> bool {
        matches!(self, Self::Offline | Self::Server)
    }
}

/// What came of asking for the models of a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// They are all on disk.
    Ready,
    /// The card asks the person.
    Asked,
    /// A waiting rule's download started.
    Started,
    /// Another question or download is up, or the disk was not read yet.
    Busy,
    /// There is no way between the two languages.
    Impossible,
}

/// What the card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub from: Lang,
    pub to: Lang,
    pub reason: Reason,
    /// The models that are not whole on disk, and the whole route's.
    pub missing: usize,
    pub models: usize,
    /// What is left to download, in bytes.
    pub bytes: u64,
    pub step: Step,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A yes downloads, or only changes the rule when nothing is missing.
    Asks,
    /// Bytes so far of [`Shown::bytes`].
    Downloading(u64),
    Failed(Trouble),
}

/// A question that got what it asked for, or a download that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    pub from: Lang,
    pub to: Lang,
    pub reason: Reason,
    pub result: Result<(), Trouble>,
}

impl Ended {
    /// The rule to keep now, if this was for one.
    pub fn rule(&self) -> Option<Rule> {
        let (from, to) = (self.from, self.to);
        let rule = |waiting| Some(Rule { from, to, waiting });
        match (self.reason, self.result) {
            (Reason::Page, _) => None,
            (_, Ok(())) => rule(false),
            (_, Err(trouble)) if trouble.passes() => rule(true),
            // A waiting rule stays, without its yes.
            (Reason::Waiting, Err(_)) => rule(false),
            (Reason::Rule { .. }, Err(_)) => None,
        }
    }
}

#[derive(Debug)]
struct Job {
    route: Route,
    reason: Reason,
    missing: Vec<&'static File>,
    stage: Stage,
}

#[derive(Debug, PartialEq, Eq)]
enum Stage {
    Asks,
    Downloading {
        /// Files kept, of `missing`.
        kept: usize,
        /// The file after them was handed out.
        out: bool,
        /// Bytes of it so far.
        part: u64,
    },
    Failed(Trouble),
}

const START: Stage = Stage::Downloading {
    kept: 0,
    out: false,
    part: 0,
};

/// The models on disk and the one question or download about more.
#[derive(Debug, Default)]
pub struct Desk {
    /// `None` until the disk was read.
    have: Option<Vec<&'static File>>,
    job: Option<Job>,
}

impl Desk {
    /// What [`crate::store::scan`] found.
    pub fn found(&mut self, files: Vec<&'static File>) {
        self.have = Some(files);
    }

    fn has(&self, file: &File) -> bool {
        self.have.iter().flatten().any(|f| *f == file)
    }

    fn missing(&self, route: &Route) -> Vec<&'static File> {
        route.files().filter(|f| !self.has(f)).collect()
    }

    /// Whether every model between the two languages is on disk.
    pub fn ready(&self, from: Lang, to: Lang) -> bool {
        Route::between(from, to).is_some_and(|r| self.missing(&r).is_empty())
    }

    /// Whether the disk was read.
    pub fn known(&self) -> bool {
        self.have.is_some()
    }

    /// Whether a new question has to wait: for another one, a download or the
    /// disk.
    pub fn busy(&self) -> bool {
        let free = |job: &Job| matches!(job.stage, Stage::Failed(_));
        self.have.is_none() || !self.job.as_ref().is_none_or(free)
    }

    /// The models that are whole on disk, for the settings page.
    pub fn models(&self) -> impl Iterator<Item = &'static Model> + '_ {
        let all = crate::catalogue::models().iter();
        all.filter(|m| m.files().iter().all(|f| self.has(f)))
    }

    /// A model left the disk: the person deleted it, or it was not the
    /// catalogue's when it was read.
    pub fn lost(&mut self, model: &Model) {
        if let Some(files) = &mut self.have {
            files.retain(|f| !model.files().contains(f));
        }
    }

    /// Something needs the models between two languages. A failure on show
    /// gives way to a new question. Always asks: only [`Desk::follow`] goes by
    /// an earlier yes.
    pub fn ask(&mut self, from: Lang, to: Lang, reason: Reason) -> Next {
        let reason = match reason {
            Reason::Waiting => Reason::Page,
            other => other,
        };
        self.start(from, to, reason)
    }

    /// A page in the language of `rule` is in front. A rule still waiting for
    /// its download goes on with it; one whose model is gone asks again.
    pub fn follow(&mut self, rule: Rule) -> Next {
        let reason = if rule.waiting {
            Reason::Waiting
        } else {
            Reason::Page
        };
        self.start(rule.from, rule.to, reason)
    }

    fn start(&mut self, from: Lang, to: Lang, reason: Reason) -> Next {
        let Some(route) = Route::between(from, to) else {
            return Next::Impossible;
        };
        if self.busy() {
            return Next::Busy;
        }
        let missing = self.missing(&route);
        // A rule that changes another is asked about even with its models.
        let changes = matches!(reason, Reason::Rule { replaces: Some(_) });
        if missing.is_empty() && !changes {
            return Next::Ready;
        }
        let waiting = reason == Reason::Waiting;
        self.job = Some(Job {
            route,
            reason,
            missing,
            stage: if waiting { START } else { Stage::Asks },
        });
        if waiting {
            Next::Started
        } else {
            Next::Asked
        }
    }

    /// The person pressed the card's main button: the download starts, or
    /// starts again after a failure. `Some` when nothing had to be
    /// downloaded.
    pub fn yes(&mut self) -> Option<Ended> {
        let job = self.job.as_ref()?;
        let route = job.route;
        if matches!(job.stage, Stage::Downloading { .. }) {
            return None;
        }
        // What an earlier try kept is not fetched again.
        let missing = self.missing(&route);
        if missing.is_empty() {
            return self.end(Ok(()));
        }
        if let Some(job) = &mut self.job {
            (job.missing, job.stage) = (missing, START);
        }
        None
    }

    /// The person pressed the other button, or the page that asked is gone.
    /// The caller stops the fetch under way; whole files stay.
    pub fn no(&mut self) {
        self.job = None;
    }

    /// The file to fetch now, once.
    pub fn next_file(&mut self) -> Option<&'static File> {
        let job = self.job.as_mut()?;
        let Stage::Downloading { kept, out, .. } = &mut job.stage else {
            return None;
        };
        let file = job.missing.get(*kept).filter(|_| !*out)?;
        *out = true;
        Some(file)
    }

    /// The fetch has `bytes` of its file.
    pub fn received(&mut self, bytes: u64) {
        if let Some(Job {
            stage: Stage::Downloading { part, .. },
            ..
        }) = &mut self.job
        {
            *part = bytes;
        }
    }

    /// The file handed out was checked and kept, or not. `None`: there is
    /// another one in [`Desk::next`], or nobody waits for it any more.
    pub fn kept(&mut self, result: Result<(), Trouble>) -> Option<Ended> {
        let job = self.job.as_mut()?;
        let Stage::Downloading { kept, out, part } = &mut job.stage else {
            return None;
        };
        if !std::mem::take(out) {
            return None;
        }
        if let Err(trouble) = result {
            return self.end(Err(trouble));
        }
        let file = job.missing.get(*kept).copied();
        (*kept, *part) = (*kept + 1, 0);
        let over = *kept >= job.missing.len();
        if let (Some(have), Some(file)) = (&mut self.have, file) {
            have.push(file);
        }
        over.then(|| self.end(Ok(()))).flatten()
    }

    /// A failure stays on show, but for the one a waiting rule gets over by
    /// itself. What is shown of the others is a question of its page.
    fn end(&mut self, result: Result<(), Trouble>) -> Option<Ended> {
        let job = self.job.as_mut()?;
        let ended = Ended {
            from: job.route.from(),
            to: job.route.to(),
            reason: job.reason,
            result,
        };
        match result {
            Err(trouble) if job.reason != Reason::Waiting || !trouble.passes() => {
                if job.reason == Reason::Waiting {
                    job.reason = Reason::Page;
                }
                job.stage = Stage::Failed(trouble);
            }
            _ => self.job = None,
        }
        Some(ended)
    }

    /// The card, if there is one.
    pub fn shown(&self) -> Option<Shown> {
        let job = self.job.as_ref().filter(|j| j.reason != Reason::Waiting)?;
        let lacks = |model: &&Model| model.files().iter().any(|f| job.missing.contains(&f));
        let sizes = |files: &[&File]| files.iter().map(|f| f.size()).sum::<u64>();
        Some(Shown {
            from: job.route.from(),
            to: job.route.to(),
            reason: job.reason,
            missing: job.route.models().filter(lacks).count(),
            models: job.route.models().count(),
            bytes: sizes(&job.missing),
            step: match &job.stage {
                Stage::Asks => Step::Asks,
                Stage::Downloading { kept, part, .. } => {
                    Step::Downloading(sizes(&job.missing[..*kept]) + part)
                }
                Stage::Failed(trouble) => Step::Failed(*trouble),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: Lang = Lang::ENGLISH;
    const ES: Lang = Lang::SPANISH;
    const RULE: Reason = Reason::Rule { replaces: None };

    type Checked = Result<(), &'static str>;

    fn desk() -> Desk {
        let mut desk = Desk::default();
        desk.found(Vec::new());
        desk
    }

    fn lang(code: &str) -> Result<Lang, &'static str> {
        Lang::of(code).ok_or("no language")
    }

    /// Keeps every file the desk names, and what came of it.
    fn download(desk: &mut Desk) -> (usize, Option<Ended>) {
        let mut files = 0;
        while desk.next_file().is_some() {
            files += 1;
            if let Some(ended) = desk.kept(Ok(())) {
                return (files, Some(ended));
            }
        }
        (files, None)
    }

    #[test]
    fn nothing_downloads_without_yes() {
        for reason in [Reason::Page, RULE] {
            let mut desk = desk();
            assert_eq!(desk.next_file(), None);
            assert_eq!(desk.ask(EN, ES, reason), Next::Asked);
            assert_eq!(desk.next_file(), None, "asked, not answered");
            assert_eq!(desk.kept(Ok(())), None);
            desk.no();
            assert_eq!((desk.next_file(), desk.shown()), (None, None));
            desk.ask(EN, ES, reason);
            assert_eq!(desk.yes(), None);
            assert!(desk.next_file().is_some());
            assert_eq!(desk.next_file(), None, "one file at a time");
            // A failure waits for another press.
            desk.kept(Err(Trouble::Offline));
            assert_eq!(desk.next_file(), None);
            desk.yes();
            assert!(desk.next_file().is_some());
        }
    }

    #[test]
    fn nothing_is_asked_before_the_disk_is_read() {
        let mut desk = Desk::default();
        assert_eq!(desk.ask(EN, ES, Reason::Page), Next::Busy);
        assert!(!desk.ready(EN, ES));
    }

    #[test]
    fn a_download_counts_its_bytes_and_ends_ready() -> Checked {
        let mut desk = desk();
        let fr = lang("fr")?;
        desk.ask(fr, ES, Reason::Page);
        let shown = desk.shown().ok_or("no card")?;
        assert_eq!((shown.missing, shown.models), (2, 2));
        assert_eq!(shown.step, Step::Asks);
        desk.yes();
        let first = desk.next_file().ok_or("no file")?;
        desk.received(100);
        let step = |desk: &Desk| desk.shown().map(|s| s.step);
        assert_eq!(step(&desk), Some(Step::Downloading(100)));
        assert_eq!(desk.kept(Ok(())), None);
        assert_eq!(step(&desk), Some(Step::Downloading(first.size())));
        let (_, ended) = download(&mut desk);
        assert_eq!(ended.map(|e| e.result), Some(Ok(())));
        assert_eq!(ended.and_then(|e| e.rule()), None);
        assert!(desk.ready(fr, ES) && desk.ready(EN, ES) && !desk.ready(ES, EN));
        assert_eq!(desk.shown(), None);
        assert_eq!(desk.models().count(), 2);
        assert_eq!(desk.ask(EN, ES, Reason::Page), Next::Ready);
        Ok(())
    }

    #[test]
    fn what_was_kept_is_not_asked_for_again() -> Checked {
        let mut desk = desk();
        desk.ask(EN, ES, Reason::Page);
        let whole = desk.shown().ok_or("no card")?.bytes;
        desk.yes();
        let first = desk.next_file().ok_or("no file")?;
        desk.kept(Ok(()));
        desk.next_file();
        desk.no();
        // Its answer comes after the card closed.
        assert_eq!(desk.kept(Ok(())), None);
        desk.ask(EN, ES, Reason::Page);
        let left = desk.shown().ok_or("no card")?.bytes;
        assert_eq!(left + first.size(), whole);
        // An English model there already leaves one of the two.
        desk.yes();
        download(&mut desk);
        desk.ask(lang("fr")?, ES, Reason::Page);
        let shown = desk.shown().ok_or("no card")?;
        assert_eq!((shown.missing, shown.models), (1, 2));
        Ok(())
    }

    #[test]
    fn a_rule_waits_after_no_network_and_then_asks_nothing() {
        let mut desk = desk();
        desk.ask(EN, ES, RULE);
        desk.yes();
        desk.next_file();
        let ended = desk.kept(Err(Trouble::Offline));
        let rule = |waiting| {
            Some(Rule {
                from: EN,
                to: ES,
                waiting,
            })
        };
        assert_eq!(ended.and_then(|e| e.rule()), rule(true));
        assert_eq!(desk.ask(EN, ES, Reason::Waiting), Next::Asked);
        desk.no();
        let waits = ended.and_then(|e| e.rule());
        assert_eq!(waits.map(|r| desk.follow(r)), Some(Next::Started));
        assert_eq!(desk.shown(), None, "nothing is shown");
        let (_, ended) = download(&mut desk);
        assert_eq!(ended.and_then(|e| e.rule()), rule(false));
        // Its model deleted later, the rule has no yes left.
        desk.found(Vec::new());
        let kept = ended.and_then(|e| e.rule());
        assert_eq!(kept.map(|r| desk.follow(r)), Some(Next::Asked));
        assert_eq!(desk.next_file(), None);
    }

    #[test]
    fn a_wrong_file_ends_the_yes() {
        let waits = (Reason::Waiting, Some(false));
        for ((reason, kept), trouble) in [
            ((RULE, None), Trouble::Wrong),
            (waits, Trouble::Wrong),
            ((RULE, None), Trouble::Refused),
            (waits, Trouble::Refused),
        ] {
            let mut desk = desk();
            if reason == Reason::Waiting {
                desk.follow(Rule {
                    from: EN,
                    to: ES,
                    waiting: true,
                });
            } else {
                desk.ask(EN, ES, reason);
                desk.yes();
            }
            desk.next_file();
            let ended = desk.kept(Err(trouble));
            let rule = ended.and_then(|e| e.rule());
            assert_eq!(rule.map(|r| r.waiting), kept);
            // The person sees it, and only their press tries again.
            let step = desk.shown().map(|s| s.step);
            assert_eq!(step, Some(Step::Failed(trouble)));
            assert_eq!(desk.next_file(), None);
        }
    }

    #[test]
    fn changing_a_rule_is_asked_even_with_its_models() -> Checked {
        let mut desk = desk();
        desk.ask(EN, ES, Reason::Page);
        desk.yes();
        download(&mut desk);
        let fr = lang("fr")?;
        let change = Reason::Rule { replaces: Some(fr) };
        assert_eq!(desk.ask(EN, ES, RULE), Next::Ready);
        assert_eq!(desk.ask(EN, ES, change), Next::Asked);
        assert_eq!(desk.shown().map(|s| s.bytes), Some(0));
        let ended = desk.yes().ok_or("still going")?;
        assert_eq!(ended.rule().map(|r| (r.to, r.waiting)), Some((ES, false)));
        assert_eq!(desk.next_file(), None);
        Ok(())
    }

    #[test]
    fn one_question_at_a_time_and_a_lost_model_is_missing() -> Checked {
        let mut desk = desk();
        desk.ask(EN, ES, Reason::Page);
        assert_eq!(desk.ask(ES, EN, Reason::Page), Next::Busy);
        assert_eq!(desk.ask(EN, EN, Reason::Page), Next::Impossible);
        desk.yes();
        download(&mut desk);
        let model = desk.models().next().ok_or("no model")?;
        desk.lost(model);
        assert!(!desk.ready(EN, ES));
        Ok(())
    }
}
