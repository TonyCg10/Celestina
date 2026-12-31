//! Harness cases of the sign-up report (threat model 6.1): which forms and which real input make the page script tell Berilo of a new account, and when it says the form is gone.

use std::time::Duration;

use berilo_engine::{bridge::BridgeMessage, Engine, EngineEvent, InputEvent, Mods, ViewId};

use super::{click_at, serve, title, Harness};

const WAIT: Duration = Duration::from_secs(5);
/// Long enough for a second report, or for one that must not come.
const QUIET: Duration = Duration::from_millis(1500);
/// Where [`STYLE`] puts the button, the field and nothing at all.
const BUTTON: (f32, f32) = (60.0, 20.0);
const FIELD: (f32, f32) = (60.0, 60.0);
const EMPTY: (f32, f32) = (300.0, 190.0);

/// What the page of `of` said, in order: `user/password`, or `gone`.
fn said(events: &[EngineEvent], of: ViewId) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            EngineEvent::Bridge { view, message, .. } if *view == of => match message {
                BridgeMessage::Signup { user, password } => {
                    Some(format!("{}/{}", user.as_str(), password.as_str()))
                }
                BridgeMessage::SignupGone => Some("gone".to_owned()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Everything said in [`QUIET`].
fn heard(h: &mut Harness, view: ViewId) -> Vec<String> {
    let mut all = Vec::new();
    h.spin(QUIET, |_, events| {
        all = said(events, view);
        false
    });
    all
}

fn expect(h: &mut Harness, view: ViewId, what: &str, want: &[&str]) -> Result<(), String> {
    let got = heard(h, view);
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: wanted {want:?}, got {got:?}"))
    }
}

fn open(h: &mut Harness, page: &'static str, query: &str) -> Result<(ViewId, String), String> {
    let url = format!("http://localhost:{}/{query}", serve(page)?);
    let view = h.view("trabajo", &url)?;
    title(h, view, "ready", WAIT).ok_or("page not ready")?;
    Ok((view, url))
}

fn enter(h: &mut Harness, view: ViewId) {
    for pressed in [true, false] {
        h.engine.send(
            view,
            InputEvent::Key {
                keysym: 0xff0d,
                native: 36,
                text: pressed.then(|| "\r".to_owned()),
                mods: Mods::default(),
                pressed,
                repeat: false,
            },
        );
    }
}

const SIGNUP_PAGE: &str = "<body style='margin:0'><style>\
    button { position:absolute; left:20px; top:5px; width:160px; height:30px }\
    #p { position:absolute; left:20px; top:45px; width:160px; height:30px; box-sizing:border-box }\
    </style><form><input name=nombre value=Ana><input type=email value=ana@a.example>\
    <input id=p type=password autocomplete=new-password value='cla ve&ntilde;'>\
    <input id=c type=password autocomplete=new-password value='cla ve&ntilde;'>\
    <button>Crear</button></form><script>\
    const form = document.querySelector('form');\
    form.addEventListener('submit', (e) => { e.preventDefault(); form.p.disabled = true;\
      setTimeout(() => { form.p.disabled = false; }, 300); });\
    addEventListener('hashchange', () => { form.className = 'x'; form.style.display = 'none'; });\
    document.title = 'ready';</script></body>";

/// One report for a click and its submit, and one for Enter; a site that
/// keeps its form is no form gone, one that hides it is.
pub fn signup_page_reports_once(h: &mut Harness) -> Result<(), String> {
    let (view, url) = open(h, SIGNUP_PAGE, "")?;
    expect(h, view, "untouched", &[])?;
    let pair = "ana@a.example/cla ve\u{f1}";
    click_at(h, view, BUTTON.0, BUTTON.1);
    expect(h, view, "the button", &[pair])?;
    click_at(h, view, FIELD.0, FIELD.1);
    expect(h, view, "a click in the field", &[])?;
    enter(h, view);
    expect(h, view, "Enter", &[pair])?;
    h.engine.navigate(view, &format!("{url}#fuera"));
    expect(h, view, "the form hidden", &["gone"])
}

const REFUSED_PAGE: &str = "<body style='margin:0'><style>\
    button { position:absolute; left:20px; top:5px; width:160px; height:30px }\
    </style><form><input type=email value=ana@a.example></form><script>\
    const form = document.querySelector('form');\
    const add = (mark, value) => { const i = document.createElement('input');\
      i.type = 'password'; i.autocomplete = mark; i.value = value; form.append(i); };\
    const fields = { distintas: [['new-password', 'una'], ['new-password', 'otra']],\
      repetida: [['new-password', 'una'], ['', 'otra']],\
      sinmarca: [['', 'una'], ['', 'otra']],\
      vacia: [['new-password', '']], incompleta: [['new-password', 'una']],\
      entrar: [['current-password', 'una']], simple: [['', 'una']],\
      cambio: [['current-password', 'una'], ['new-password', 'otra']],\
      cambiosinmarca: [['', 'una'], ['new-password', 'una']] };\
    for (const f of fields[location.search.slice(1)]) add(...f);\
    form.insertAdjacentHTML('beforeend', '<button>Enviar</button>');\
    if (location.search === '?incompleta') form.insertAdjacentHTML('beforeend', '<input required>');\
    form.addEventListener('submit', (e) => { e.preventDefault(); document.title = 'sent'; });\
    document.title = 'ready';</script></body>";

/// The page sends its form on a click and the script says nothing.
fn sent_in_silence(h: &mut Harness, forms: &[&str]) -> Result<(), String> {
    for form in forms {
        let (view, _) = open(h, REFUSED_PAGE, &format!("?{form}"))?;
        click_at(h, view, BUTTON.0, BUTTON.1);
        expect(h, view, form, &[])?;
        title(h, view, "sent", WAIT).ok_or_else(|| format!("{form}: not sent"))?;
    }
    Ok(())
}

pub fn mismatched_passwords_report_nothing(h: &mut Harness) -> Result<(), String> {
    sent_in_silence(h, &["distintas", "repetida", "sinmarca", "vacia"])
}

/// The browser holds the form: a required field is empty.
pub fn a_signup_the_browser_holds_reports_nothing(h: &mut Harness) -> Result<(), String> {
    let (view, _) = open(h, REFUSED_PAGE, "?incompleta")?;
    click_at(h, view, BUTTON.0, BUTTON.1);
    expect(h, view, "a required field empty", &[])
}

pub fn a_login_form_reports_no_signup(h: &mut Harness) -> Result<(), String> {
    sent_in_silence(h, &["entrar", "simple", "cambio", "cambiosinmarca"])
}

const SCRIPTED_PAGE: &str = "<body style='margin:0'><form><input type=email value=ana@a.example>\
    <input id=p type=password autocomplete=new-password value=clave><button>Crear</button></form>\
    <script>const form = document.querySelector('form'), button = document.querySelector('button');\
    let sent = 0, clicks = 0;\
    form.addEventListener('submit', (e) => { e.preventDefault(); sent++; });\
    addEventListener('click', (e) => { if (e.isTrusted) clicks++; });\
    const mouse = (t) => new MouseEvent(t, { bubbles: true, cancelable: true });\
    const key = (t) => new KeyboardEvent(t, { key: 'Enter', keyCode: 13, bubbles: true });\
    setInterval(() => { form.requestSubmit(); form.requestSubmit(button); button.click();\
      button.dispatchEvent(mouse('click')); form.p.focus(); form.p.dispatchEvent(key('keydown'));\
      form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));\
      if (sent > 9) document.title = clicks ? 'clicked' : 'ready'; }, 100);</script></body>";

/// Whatever the page sends or clicks by itself, also right after a person's
/// click elsewhere.
pub fn a_scripted_submit_reports_nothing(h: &mut Harness) -> Result<(), String> {
    let (view, _) = open(h, SCRIPTED_PAGE, "")?;
    expect(h, view, "no input", &[])?;
    click_at(h, view, EMPTY.0, EMPTY.1);
    expect(h, view, "a click elsewhere", &[])?;
    title(h, view, "clicked", WAIT).ok_or("the click did not arrive")?;
    Ok(())
}

const FORMLESS_PAGE: &str = "<body style='margin:0'><style>\
    #ojo { position:absolute; left:20px; top:45px; width:160px; height:30px }\
    #crear { position:absolute; left:20px; top:5px; width:160px; height:30px }\
    #lejos { position:absolute; left:20px; top:85px; width:160px; height:30px }\
    </style><main><section><input name=usuario value=ana>\
    <div><input type=password value=clave></div>\
    <div><input type=password value=clave><button id=ojo aria-label=Ver></button></div>\
    <button id=crear>Crear</button></section></main><footer><button id=lejos>Suscribir</button></footer>\
    <script>document.getElementById('crear').onclick = () =>\
      setTimeout(() => document.querySelector('section').remove(), 1200);\
    document.title = 'ready';</script></body>";

/// Without a form: the named button beside the fields counts, the eye of a
/// field and a button elsewhere do not. Two equal unmarked passwords are a
/// sign-up.
pub fn formless_signup_takes_the_button_beside_it(h: &mut Harness) -> Result<(), String> {
    let (view, _) = open(h, FORMLESS_PAGE, "")?;
    click_at(h, view, 60.0, 60.0);
    expect(h, view, "the eye", &[])?;
    click_at(h, view, 60.0, 100.0);
    expect(h, view, "a button elsewhere", &[])?;
    click_at(h, view, BUTTON.0, BUTTON.1);
    let mut all = Vec::new();
    h.spin(WAIT, |_, events| {
        all = said(events, view);
        all.len() >= 2
    });
    if all == ["ana/clave", "gone"] {
        Ok(())
    } else {
        Err(format!("the button: {all:?}"))
    }
}

const FETCHING_PAGE: &str = "<body style='margin:0'><style>\
    button, #envia { position:absolute; left:20px; width:160px; height:30px }\
    #crear { top:5px } #ver { top:45px } #dentro { top:85px } #envia { top:125px }\
    #cancelar { top:165px }\
    </style><form><input type=email value=ana@a.example>\
    <div><input type=password autocomplete=new-password value=clave>\
    <button type=button id=dentro>Mostrar</button></div>\
    <button type=button id=ver>Mostrar</button></form><script>\
    const form = document.querySelector('form'), at = location.search;\
    form.insertAdjacentHTML('beforeend', at === '?papel' ? '<div id=envia role=button>Crear</div>'\
      : '<button type=button id=crear>Crear</button>');\
    if (at === '?cancelar') form.insertAdjacentHTML('beforeend',\
      '<button type=button id=cancelar>Cancelar</button>');\
    if (at === '?vacio') form.insertAdjacentHTML('beforeend',\
      '<button type=button id=vacio aria-label=Ver style=top:165px></button>');\
    if (at === '?envio') form.insertAdjacentHTML('afterbegin', '<button id=envia>Enviar</button>');\
    addEventListener('click', (e) => { document.title = 'on ' + e.target.id; });\
    document.title = 'ready';</script></body>";

/// A form its page sends by itself: with no submit button, any named button
/// after the fields counts, since nothing tells which one sends. With a
/// submit button, no other counts.
pub fn a_signup_sent_by_a_plain_button_is_reported(h: &mut Harness) -> Result<(), String> {
    const PAIR: &[&str] = &["ana@a.example/clave"];
    for (query, y, id, want) in [
        ("?", 60.0, "ver", PAIR),
        ("?", 100.0, "dentro", PAIR),
        ("?", 20.0, "crear", PAIR),
        ("?vacio", 180.0, "vacio", &[]),
        ("?cancelar", 20.0, "crear", PAIR),
        ("?cancelar", 180.0, "cancelar", PAIR),
        ("?papel", 140.0, "envia", PAIR),
        ("?envio", 20.0, "crear", &[]),
    ] {
        let (view, _) = open(h, FETCHING_PAGE, query)?;
        click_at(h, view, 60.0, y);
        expect(h, view, &format!("{query} {id}"), want)?;
        title(h, view, &format!("on {id}"), WAIT).ok_or_else(|| format!("{id}: no click"))?;
    }
    Ok(())
}

const LEAVING_PAGE: &str = "<body style='margin:0'><script>\
    const at = location.search, say = (t) => { parent.document.title = t; };\
    if (at === '?marco') document.write(\"<iframe src='/?alta' style='border:0;width:300px;\
      height:150px'></iframe>\");\
    else if (at === '?alta') { document.write(\"<form action='/'><input name=q value=hecho type=hidden>\
      <input autocomplete=username value=ana><input type=password autocomplete=new-password \
      value=clave><button style='position:absolute;left:20px;top:5px;width:160px;height:30px'>\
      Crear</button></form>\"); say('ready'); }\
    else say('sent');</script></body>";

/// A form the browser itself sends is reported before its document goes, and
/// Berilo learns that it went: from the page script, or from the new
/// document in the same frame.
pub fn a_signup_goes_with_its_document(h: &mut Harness) -> Result<(), String> {
    for query in ["?alta", "?marco"] {
        let (view, _) = open(h, LEAVING_PAGE, query)?;
        click_at(h, view, BUTTON.0, BUTTON.1);
        let mut trace = Vec::new();
        let left = h.spin(WAIT, |_, events| {
            trace = events.iter().filter_map(step).collect();
            let signed = trace.iter().position(|(what, _)| *what == "signup");
            signed.is_some_and(|at| {
                let (_, frame) = &trace[at];
                trace[at..].iter().any(|(what, of)| match *what {
                    "document" => query == "?alta",
                    "gone" | "ready" => of == frame,
                    _ => false,
                })
            })
        });
        if !left {
            return Err(format!("{query}: {trace:?}"));
        }
    }
    Ok(())
}

/// What bears on a report's life, with the frame it is of.
fn step(event: &EngineEvent) -> Option<(&'static str, String)> {
    match event {
        EngineEvent::Bridge { frame, message, .. } => match message {
            BridgeMessage::Signup { .. } => Some(("signup", frame.id.clone())),
            BridgeMessage::SignupGone => Some(("gone", frame.id.clone())),
            _ => None,
        },
        EngineEvent::FrameReady { frame, .. } => Some(("ready", frame.id.clone())),
        EngineEvent::CertState { .. } => Some(("document", String::new())),
        _ => None,
    }
}
