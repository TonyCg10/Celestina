// Berilo's use of the Consent-O-Matic engine: reject buttons first, then the pinned rules with every consent off, each click judged by guard.js (design 3.3).
// Joined after the engine and guard.js in one function scope, with `RULES`,
// `report(word)` and `hear(take)` in it. The vendored classes are wrapped here
// and never edited. `report` says "ready" once, and after Berilo's "go"
// "rejecting", "sent", "refused" or "pay", at most once each: "sent" means
// clicks were made, never that the site took them. Berilo reads what the site
// stored for that.

// Each platform's own reject button; `in` is a host with an open shadow root.
// A name any page could use goes under the platform's container: with `frame`,
// the document itself is one, for no inner frame but a platform's runs this.
const REJECT_BUTTONS = [
    {at: "#onetrust-reject-all-handler, .ot-pc-refuse-all-handler"},
    {at: "#CybotCookiebotDialogBodyButtonDecline, #CybotCookiebotDialogBodyLevelButtonLevelOptinDeclineAll"},
    {at: "#didomi-notice-disagree-button, .didomi-continue-without-agreeing"},
    {at: "#coiConsentBanner #declineButton, #coiOverlay #declineButton, .coi-banner__decline"},
    {at: "#uc-btn-deny-banner, .uc-btn-deny"},
    {in: "#usercentrics-root", at: "[data-testid=uc-deny-all-button]"},
    {in: "#usercentrics-cmp-ui", at: "#deny, .deny"},
    {at: "button.sp_choice_type_13, button.sp_choice_type_REJECT_ALL"},
    {at: "#truste-consent-required"},
    {frame: true, at: ".rejectAll"},
    {at: "#cmpwelcomebtnno a, .cmpboxbtnno"},
    {at: ".iubenda-cs-reject-btn"},
    {at: ".cmplz-deny, .cky-btn-reject, .osano-cm-denyAll, .klaro .cm-btn-decline"},
    {at: "#tarteaucitronAllDenied2, .fc-cta-do-not-consent, #hs-eu-decline-button, #ccc-reject-settings"},
];
// Rules whose notice is a pay-or-accept wall: known, and not answered.
const PAY_RULES = ["contentpass"];
const NOTICE = "dialog,[role=dialog],[role=alertdialog],[aria-modal=true],[id*=consent i],[id*=cookie i]," +
    "[id*=cmp i],[id*=privacy i],[class*=consent i],[class*=cookie i],[class*=cmp i],[class*=paywall i]";
const PRESSABLE = "button,a,[role=button],input[type=button],input[type=submit]";
const NOTICES_MAX = 40;
const PRESSABLE_MAX = 60;
// How often and how long a switch is read after its click.
const SETTLE_TRIES = 10;
const SETTLE_MS = 50;
const AGAIN_MS = 1000;

class Refused extends Error {}

const run = {over: false, clicks: 0, phase: "", answers: [], lastPress: null, seen: false, engine: null};
const said = new Set();

function tell(state) {
    if (said.has(state)) return;
    said.add(state);
    report(state);
}

// The run ends here, whatever the engine still does: no later click passes.
function finish(state) {
    if (run.over) return;
    run.over = true;
    if (run.engine) {
        run.engine.stopObserver();
        clearInterval(run.engine.domScannerIntervalID);
        clearTimeout(run.engine.stopEngineId);
    }
    if (state) tell(state);
}

// The only place of this script that clicks.
function press(el, saving) {
    if (run.over) throw new Refused("the run is over");
    const verdict = judge(el, {saving, answers: run.answers});
    if (verdict !== "press") {
        finish(verdict === "leave" ? "pay" : "refused");
        throw new Refused(verdict);
    }
    run.lastPress = switchOf(el) ? "switch" : reads(el);
    run.clicks++;
    tell("rejecting");
    el.click();
}

function payWall() {
    const notices = Array.from(document.querySelectorAll(NOTICE)).slice(0, NOTICES_MAX)
        .filter((el) => el !== document.documentElement && el !== document.body);
    if (window !== window.parent && document.body) notices.push(document.body);
    return notices.filter(visible).some((notice) => {
        const readings = new Set(Array.from(notice.querySelectorAll(PRESSABLE)).slice(0, PRESSABLE_MAX)
            .filter(visible).map(reads));
        return readings.has("pay") && readings.has("accept") && !readings.has("reject");
    });
}

function rejectButton() {
    for (const {in: host, frame, at} of REJECT_BUTTONS) {
        if (frame && window === window.parent) continue;
        const root = host ? document.querySelector(host)?.shadowRoot : document;
        const button = Array.from(root?.querySelectorAll(at) ?? [])
            .find((el) => visible(el) && !switchOf(el) && reads(el) === "reject" && !leavesPage(el));
        if (button) return button;
    }
    return null;
}

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// --- the engine's classes, bent to the rules above ---

ClickAction.prototype.execute = async function () {
    const {target} = Tools.find(this.config);
    if (target == null) return;
    press(target, run.phase === "SAVE_CONSENT");
    ConsentEngine.singleton.registerClick();
    await pause(this.config.noTimeout === true ? 0 : this.timeout);
};
MultiClickAction.prototype.execute = async function () {
    for (const {target} of Tools.find(this.config, true)) {
        if (target == null) continue;
        press(target, run.phase === "SAVE_CONSENT");
        ConsentEngine.singleton.registerClick();
    }
};
// A drag cannot be judged, and a rule closes no window of the person's.
SlideAction.prototype.execute = CloseAction.prototype.execute = async function () {
    finish("refused");
    throw new Refused("not a click");
};
// The notice stays as the page drew it; only the rules' own mark is kept.
HideAction.prototype.execute = async function () {
    const {target} = Tools.find(this.config);
    if (target != null && this.config.hideFromDetection === true) {
        target.classList.add("ConsentOMatic-CMP-NoDetect");
    }
};

function answerOf(consent) {
    if (consent.enabledMatcher == null) return null;
    try {
        return consent.isEnabled() ? "on" : "off";
    } catch {
        return "absent";
    }
}

// Turns one consent off and notes how it reads afterwards: "off", "on",
// "unread" (nothing says), or "unsure" (a style rule that matched nothing,
// which is also how a missing switch looks).
const turn = Consent.prototype.setEnabled;
Consent.prototype.setEnabled = async function () {
    const before = answerOf(this);
    run.lastPress = null;
    await turn.call(this, false);
    if (run.over) throw new Refused("the run is over");
    let after = answerOf(this);
    for (let tries = 0; after === "on" && tries < SETTLE_TRIES; tries++) {
        await pause(SETTLE_MS);
        after = answerOf(this);
    }
    if (after === "absent") return;
    if (after === null) after = run.lastPress === "reject" ? "off" : "unread";
    else if (after === "off" && before !== "on" && this.enabledMatcher instanceof CssMatcher) after = "unsure";
    run.answers.push(after);
};

const runMethod = CMP.prototype.runMethod;
CMP.prototype.runMethod = async function (name, param) {
    if (run.over && name !== "UTILITY") throw new Refused("the run is over");
    const outer = run.phase;
    if (!this.isCustomMethod(name)) run.phase = name;
    try {
        await runMethod.call(this, name, param);
    } catch (error) {
        // The engine catches every method's error but this one's.
        if (name !== "UTILITY") throw error;
        finish("refused");
    } finally {
        run.phase = outer;
    }
    if (run.over && name !== "UTILITY") throw new Refused("the run is over");
};

const startObserver = ConsentEngine.prototype.startObserver;
ConsentEngine.prototype.startObserver = function () {
    if (!run.over) startObserver.call(this);
};
ConsentEngine.enforceScrollBehaviours = () => {};

// Every look of the engine at the page passes here: a wall is left, a reject
// button is pressed, and a rule waits one look for such a button to show.
const findCMP = ConsentEngine.prototype.findCMP;
ConsentEngine.prototype.findCMP = function () {
    if (run.over) return [];
    if (payWall()) {
        finish("pay");
        return [];
    }
    const button = rejectButton();
    if (button) {
        try {
            press(button, false);
            finish("sent");
        } catch (error) {
            if (!(error instanceof Refused)) finish("refused");
        }
        return [];
    }
    const found = findCMP.call(this);
    if (found.length > 0 && !run.seen) {
        run.seen = true;
        return [];
    }
    return found;
};

// The engine's word that it ended. "Done" with no click is no answer at all.
// Its five-second limit also rings in the middle of a run: that one waits.
function ended({handled, error}) {
    if (run.over) return;
    if (!handled && !error && run.engine.checkRunning) {
        setTimeout(() => ended({handled, error}), AGAIN_MS);
        return;
    }
    if (run.clicks === 0) finish(null);
    else finish(handled ? "sent" : "refused");
}

// Nothing of the page is looked at until Berilo says "go": it knows the sites
// left to the person, and this script does not. "stop" ends a run for good.
function start() {
    if (document.contentType !== "text/html") return;
    hear((word) => {
        if (word === "stop") finish(null);
        else if (word === "go" && !run.over && !run.engine) begin();
    });
    report("ready");
}

function begin() {
    const rules = Object.fromEntries(Object.entries(JSON.parse(RULES)).filter(([name]) => !PAY_RULES.includes(name)));
    const origins = location.ancestorOrigins;
    const top = origins?.length ? origins[origins.length - 1] : location.href;
    ConsentEngine.debugValues = {skipHideMethod: true};
    ConsentEngine.generalSettings = {hideInsteadOfPIP: true};
    ConsentEngine.topFrameUrl = URL.canParse(top) ? new URL(top).host : "";
    const none = {A: false, B: false, D: false, E: false, F: false, X: false};
    run.engine = ConsentEngine.singleton = new ConsentEngine(rules, none, ended);
}
