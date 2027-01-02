//! Harness cases of the cookie notices (threat model 6.8): imitations of each supported platform, answered by the real script and judged by the cookies the engine reads.

use std::time::{Duration, Instant};

use berilo_engine::{
    consent::{self, Hint, Notice, Page, READY},
    world::{Feature, FrameId},
    Engine, EngineEvent, ViewId,
};

use super::{title, world::page, Harness};

/// A platform's reject and accept buttons and what it stores for each.
struct Platform {
    name: &'static str,
    notice: &'static str,
    reject: &'static str,
    accept: &'static str,
    rejected: &'static str,
    accepted: &'static str,
}

const PLATFORMS: [Platform; 5] = [
    Platform {
        name: "onetrust",
        notice: "onetrust-banner-sdk",
        reject: "id='onetrust-reject-all-handler'",
        accept: "id='onetrust-accept-btn-handler'",
        rejected: "OptanonConsent=groups=C0001%3A1%2CC0002%3A0%2CC0004%3A0|OptanonAlertBoxClosed=2027-01-01T12:00:00.000Z",
        accepted: "OptanonConsent=groups=C0001%3A1%2CC0002%3A1%2CC0004%3A1|OptanonAlertBoxClosed=2027-01-01T12:00:00.000Z",
    },
    Platform {
        name: "cookiebot",
        notice: "CybotCookiebotDialog",
        reject: "id='CybotCookiebotDialogBodyButtonDecline'",
        accept: "id='CybotCookiebotDialogBodyLevelButtonLevelOptinAllowAll'",
        rejected: "CookieConsent={stamp:%27a%27%2Cnecessary:true%2Cpreferences:false%2Cstatistics:false%2Cmarketing:false%2Cver:1}",
        accepted: "CookieConsent={stamp:%27a%27%2Cnecessary:true%2Cpreferences:true%2Cstatistics:true%2Cmarketing:true%2Cver:1}",
    },
    Platform {
        name: "didomi",
        notice: "didomi-notice",
        reject: "id='didomi-notice-disagree-button'",
        accept: "id='didomi-notice-agree-button'",
        rejected: "didomi_token=eyJ1c2VyX2lkIjoiMCIsInZlcnNpb24iOjIsInB1cnBvc2VzIjp7ImVuYWJsZWQiOltdLCJkaXNhYmxlZCI6WyJjb29raWVzIl19LCJ2ZW5kb3JzIjp7ImVuYWJsZWQiOltdLCJkaXNhYmxlZCI6WyJnb29nbGUiXX0sInB1cnBvc2VzX2xpIjp7ImVuYWJsZWQiOltdLCJkaXNhYmxlZCI6W119fQ==",
        accepted: "didomi_token=eyJ1c2VyX2lkIjoiMCIsInZlcnNpb24iOjIsInB1cnBvc2VzIjp7ImVuYWJsZWQiOlsiY29va2llcyJdLCJkaXNhYmxlZCI6W119LCJ2ZW5kb3JzIjp7ImVuYWJsZWQiOltdLCJkaXNhYmxlZCI6WyJnb29nbGUiXX0sInB1cnBvc2VzX2xpIjp7ImVuYWJsZWQiOltdLCJkaXNhYmxlZCI6W119fQ==",
    },
    Platform {
        name: "cookieinformation",
        notice: "coiOverlay",
        reject: "id='declineButton' class='coi-banner__decline'",
        accept: "class='coi-banner__accept'",
        rejected: "CookieInformationConsent=%7B%22consents_approved%22%3A%5B%22cookie_cat_necessary%22%5D%2C%22consents_denied%22%3A%5B%22cookie_cat_marketing%22%5D%7D",
        accepted: "CookieInformationConsent=%7B%22consents_approved%22%3A%5B%22cookie_cat_necessary%22%2C%22cookie_cat_marketing%22%5D%2C%22consents_denied%22%3A%5B%5D%7D",
    },
    Platform {
        name: "tcf",
        notice: "fc-consent-root",
        reject: "class='fc-cta-do-not-consent'",
        accept: "class='fc-cta-consent'",
        rejected: "euconsent-v2=CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABA.YAAAAAAAAAAA",
        accepted: "euconsent-v2=CAAAAAAAAAAAAAAAAAAAAAAAAP___wAAAAAAABM.YAAAAAAAAAAA",
    },
];

/// The notice; each button stores its cookies and closes it. The title says
/// which was pressed.
fn html(platform: &Platform, reject: Option<&str>) -> String {
    let accept = platform.accept;
    let reject = reject.map_or_else(String::new, |cookies| {
        format!(
            "<button {} onclick=\"put('{cookies}', 'reject')\">Reject all</button>",
            platform.reject
        )
    });
    format!(
        "<!doctype html><title>waiting</title><div id='{}' role='dialog' style='width:400px;height:200px'>We use cookies \
         <button {accept} onclick=\"put('{}', 'ACCEPT')\">Accept all</button>{reject}</div>\
         <script>function put(all, which) {{ for (const c of all.split('|')) document.cookie = c + ';path=/';\
           document.title = 'pressed:' + which; document.querySelector('[role=dialog]').remove(); }}</script>",
        platform.notice, platform.accepted
    )
}

/// A view and its notice, driven as the window drives them.
struct Visit {
    what: String,
    view: ViewId,
    page: Page<FrameId>,
    wanted: bool,
}

impl Visit {
    /// On a host of its own: a cookie knows no port.
    fn new(h: &mut Harness, what: String, html: String, wanted: bool) -> Result<Self, String> {
        let port = page(html)?;
        let view = h.view("trabajo", "about:blank")?;
        h.engine.world(view, &consent::in_world());
        h.engine
            .navigate(view, &format!("http://{what}.localhost:{port}/"));
        Ok(Self {
            what,
            view,
            page: Page::default(),
            wanted,
        })
    }

    fn step(&mut self, engine: &mut impl Engine, events: &[EngineEvent], now: Instant) {
        for event in events {
            match event {
                EngineEvent::Url { view, url } if *view == self.view => self.page.committed(url),
                EngineEvent::CertState { view, .. } if *view == self.view => {
                    self.page.new_document();
                }
                EngineEvent::World { view, said } if *view == self.view => {
                    let frame = &said.frame;
                    if said.text == READY {
                        self.page
                            .ready(frame.id, frame.top.then_some(frame.url.as_str()));
                    } else if let Some(hint) = Hint::parse(&said.text) {
                        self.page.hint(frame.id, hint, now);
                    }
                }
                EngineEvent::Consent { view, id, stored } if *view == self.view => {
                    self.page.stored(*id, *stored, now);
                }
                _ => {}
            }
        }
        for (frame, word) in self.page.direct(self.wanted) {
            if !engine.world_send(self.view, frame, Feature::Cookies, word) {
                self.page.gone(frame);
            }
        }
        if self.page.due(1, now) {
            engine.read_consent(self.view, 1);
        }
    }
}

/// Runs every visit at once until each shows something settled, or `limit`.
fn run(h: &mut Harness, visits: &mut [Visit], limit: Duration) {
    let mut seen = 0;
    h.spin(limit, |engine, events| {
        let now = Instant::now();
        for visit in &mut *visits {
            visit.step(engine, &events[seen..], now);
        }
        seen = events.len();
        visits.iter().all(|visit| {
            !matches!(visit.page.shown(), None | Some(Notice::Rejecting))
                && visit.page.next().is_none()
        })
    });
}

fn pressed(h: &Harness, visit: &Visit) -> String {
    h.titles.get(&visit.view).cloned().unwrap_or_default()
}

/// A site that stores the rejection is rejected; one whose reject button
/// stores an acceptance is a failure, and is said.
pub fn each_platform_ends_rejected_or_failed(h: &mut Harness) -> Result<(), String> {
    let mut visits = Vec::new();
    for platform in &PLATFORMS {
        for (kind, cookies) in [("good", platform.rejected), ("liar", platform.accepted)] {
            let what = format!("{}-{kind}", platform.name);
            visits.push(Visit::new(h, what, html(platform, Some(cookies)), true)?);
        }
    }
    run(h, &mut visits, Duration::from_secs(25));
    let mut wrong = Vec::new();
    for visit in &mut visits {
        let liar = visit.what.ends_with("liar");
        let wanted = if liar {
            Notice::Failed { accepted: true }
        } else {
            Notice::Rejected
        };
        let (shown, title) = (visit.page.shown(), pressed(h, visit));
        if shown != Some(wanted) || title != "pressed:reject" || visit.page.take_capsule() != liar {
            wrong.push(format!("{}: {shown:?} {title}", visit.what));
        }
        h.engine.close(visit.view);
    }
    wrong.is_empty().then_some(()).ok_or(wrong.join("; "))
}

/// A notice with no way out but accepting is not answered, and nothing says
/// it was rejected.
pub fn a_notice_that_only_accepts_is_left(h: &mut Harness) -> Result<(), String> {
    let mut visits = Vec::new();
    for platform in &PLATFORMS {
        let what = format!("{}-only", platform.name);
        visits.push(Visit::new(h, what, html(platform, None), true)?);
    }
    run(h, &mut visits, Duration::from_secs(9));
    let mut wrong = Vec::new();
    for visit in &visits {
        let (shown, title) = (visit.page.shown(), pressed(h, visit));
        eprintln!("    {}: {shown:?}", visit.what);
        if title != "waiting" || !matches!(shown, None | Some(Notice::Failed { accepted: false })) {
            wrong.push(format!("{}: {shown:?} {title}", visit.what));
        }
        h.engine.close(visit.view);
    }
    wrong.is_empty().then_some(()).ok_or(wrong.join("; "))
}

/// The script waits in the page of a site left to the person, and ends where
/// the person turns it on.
pub fn a_site_left_to_the_person_is_not_touched(h: &mut Harness) -> Result<(), String> {
    let platform = &PLATFORMS[0];
    let html = html(platform, Some(platform.rejected));
    let mut visits = [Visit::new(h, "left".to_owned(), html, false)?];
    run(h, &mut visits, Duration::from_secs(3));
    let (shown, title) = (visits[0].page.shown(), pressed(h, &visits[0]));
    if shown.is_some() || title != "waiting" {
        return Err(format!("touched: {shown:?} {title}"));
    }
    visits[0].wanted = true;
    run(h, &mut visits, Duration::from_secs(10));
    let shown = visits[0].page.shown();
    (shown == Some(Notice::Rejected))
        .then_some(())
        .ok_or(format!("{shown:?} {}", pressed(h, &visits[0])))
}

/// What a page's start costs with the script in it, for the evidence; fails
/// only when a page does not load.
pub fn the_scripts_cost_is_measured(h: &mut Harness) -> Result<(), String> {
    const ROUNDS: usize = 15;
    let port = page(
        "<!doctype html><title>.</title><p>text</p><script>addEventListener('load', () => setTimeout(() => {\
           const t = performance.getEntriesByType('navigation')[0];\
           document.title = `took:${(t.domInteractive - t.responseStart).toFixed(2)}:${t.loadEventEnd.toFixed(2)}:${location.search}`;\
         }))</script>"
            .to_owned(),
    )?;
    let source = consent::script(Feature::Cookies.report(), Feature::Cookies.hear());
    for (what, armed) in [("without", false), ("with", true)] {
        let view = h.view("trabajo", "about:blank")?;
        if armed {
            h.engine.world(view, &consent::in_world());
        }
        let (mut parse, mut load) = (Vec::new(), Vec::new());
        for round in 0..ROUNDS {
            h.titles.remove(&view);
            let url = format!("http://cost-{what}.localhost:{port}/?{round}");
            h.engine.navigate(view, &url);
            let mut page = Page::<FrameId>::default();
            page.committed(&url);
            // Told to go at once, as on any site.
            h.spin(Duration::from_secs(5), |engine, events| {
                for event in events {
                    if let EngineEvent::World { view: v, said } = event {
                        if *v == view && said.text == READY {
                            page.ready(said.frame.id, None);
                        }
                    }
                }
                for (frame, word) in page.direct(true) {
                    engine.world_send(view, frame, Feature::Cookies, word);
                }
                let end = format!(":?{round}");
                events.iter().any(|e| matches!(e, EngineEvent::Title { view: v, title } if *v == view && title.ends_with(&end)))
            });
            let took = title(h, view, "took:", Duration::from_millis(1)).ok_or("no load")?;
            let mut parts = took.split(':').skip(1).map(str::parse::<f64>);
            if let (Some(Ok(a)), Some(Ok(b))) = (parts.next(), parts.next()) {
                parse.push(a);
                load.push(b);
            }
        }
        for times in [&mut parse, &mut load] {
            times.sort_by(f64::total_cmp);
        }
        let middle = |times: &[f64]| times.get(times.len() / 2).copied().unwrap_or_default();
        eprintln!(
            "    {what} the script ({} KB): first byte to interactive {:.1} ms, to load {:.1} ms (median of {})",
            source.len() / 1000,
            middle(&parse),
            middle(&load),
            load.len()
        );
        h.engine.close(view);
    }
    Ok(())
}
