//! Harness cases of the data rows: clearing one site leaves the others, and clearing at exit happens only when the policy asks.

use std::time::Duration;

use berilo_engine::{leftover, DataSession, Engine, Policy};

use super::{serve, title, Harness};

const WAIT: Duration = Duration::from_secs(8);

/// Writes a cookie and a local value when asked, and says what it finds.
const PAGE: &str = "<script>\
    if (location.search === '?set') { document.cookie = 'k=1; max-age=3600'; localStorage.setItem('k', '1'); }\
    document.title = 'data:' + (document.cookie.includes('k=1') ? 'cookie' : '-') + ',' + (localStorage.getItem('k') ? 'storage' : '-');\
    </script>";

fn session(h: &mut Harness, profile: &str) -> Result<DataSession, String> {
    h.engine
        .data_session(&h.root.join(profile))
        .map_err(|e| e.to_string())
}

/// What the page at `url` finds in `profile`, after `?set` when asked.
fn found(h: &mut Harness, profile: &str, url: &str) -> Result<String, String> {
    let view = h.view(profile, url)?;
    let got = title(h, view, "data:", WAIT);
    h.engine.close(view);
    got.ok_or_else(|| format!("no answer from {url}"))
}

fn expect(got: String, wanted: &str, what: &str) -> Result<(), String> {
    (got == wanted)
        .then_some(())
        .ok_or_else(|| format!("{what}: {got}, not {wanted}"))
}

/// `127.0.0.1` and `localhost` are two sites.
pub fn clearing_a_site_leaves_the_others(h: &mut Harness) -> Result<(), String> {
    let port = serve(PAGE)?;
    let (gone, kept) = (
        format!("http://127.0.0.1:{port}/"),
        format!("http://localhost:{port}/"),
    );
    for (profile, url) in [("datos", &gone), ("datos", &kept), ("otros", &gone)] {
        let got = found(h, profile, &format!("{url}?set"))?;
        expect(got, "data:cookie,storage", "written")?;
    }
    let mine = session(h, "datos")?;
    let domains = h.engine.cookie_domains(&mine).ok_or("no answer")?;
    for host in ["127.0.0.1", "localhost"] {
        if !domains.iter().any(|(d, n)| d == host && *n == 1) {
            return Err(format!("listed {domains:?}"));
        }
    }
    let origin = gone.trim_end_matches('/').to_owned();
    if !h
        .engine
        .clear_site(&mine, &["127.0.0.1".to_owned()], &[origin])
    {
        return Err("the clearing did not finish".into());
    }
    expect(found(h, "datos", &gone)?, "data:-,-", "the cleared site")?;
    let other = found(h, "datos", &kept)?;
    expect(other, "data:cookie,storage", "another site")?;
    let other = found(h, "otros", &gone)?;
    expect(other, "data:cookie,storage", "another profile")
}

pub fn clearing_at_exit_follows_the_policy(h: &mut Harness) -> Result<(), String> {
    let port = serve(PAGE)?;
    let url = format!("http://localhost:{port}/");
    found(h, "salida", &format!("{url}?set"))?;
    let dir = h.root.join("salida");
    h.engine.exit_clearing_for_harness();
    if leftover::pending(&dir) {
        return Err("a marker without the setting".into());
    }
    let kept = found(h, "salida", &url)?;
    expect(kept, "data:cookie,storage", "defaults delete nothing")?;

    let ask = |h: &mut Harness, clear_on_exit| {
        h.engine
            .set_policy(&Policy {
                clear_on_exit,
                ..Policy::default()
            })
            .map_err(|e| e.to_string())
    };
    ask(h, true)?;
    if !leftover::pending(&dir) {
        return Err("no marker while the setting asks".into());
    }
    ask(h, false)?;
    if leftover::pending(&dir) {
        return Err("the marker outlived the setting".into());
    }
    ask(h, true)?;
    h.engine.exit_clearing_for_harness();
    let owed = leftover::pending(&dir);
    ask(h, false)?;
    if owed {
        return Err("still owed after a clearing".into());
    }
    let after = found(h, "salida", &url)?;
    expect(after, "data:-,storage", "cookies gone, storage not")
}
