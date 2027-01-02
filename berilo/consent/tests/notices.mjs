// The script of `berilo_consent::script` run whole on made-up notices, with a stand-in for the page: each case named on the command line checks what was clicked and what was reported.
// language-contract: allow-non-english
// Usage: node notices.mjs SCRIPT CASE. The stand-in answers the selectors a
// case uses and no others, so nothing here needs a browser or the network.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import vm from "node:vm";

const source = readFileSync(process.argv[2], "utf8");

class Node {
    constructor(tag, attributes = {}, children = []) {
        Object.assign(this, {tag, attributes, children, parentElement: null, clicks: 0, offsetHeight: 10});
        this.checked = attributes.checked ?? false;
        this.disabled = attributes.disabled ?? false;
        this.type = attributes.type ?? "";
        this.value = attributes.value ?? "";
        this.onclick = attributes.onclick ?? (() => {});
        this.ownerDocument = {getElementById: () => null};
        this.classList = {add() {}, remove() {}};
        for (const child of children) if (child instanceof Node) child.parentElement = this;
        if (tag === "a") {
            this.href = attributes.href ?? "";
            this.protocol = this.href ? new URL(this.href).protocol : ":";
        }
    }
    get textContent() {
        return this.children.map((child) => child instanceof Node ? child.textContent : child).join(" ");
    }
    get control() {
        return this.all().find((node) => node.tag === "input");
    }
    get labels() {
        const label = this.closest("label");
        return label ? [label] : [];
    }
    getAttribute(name) {
        const value = this.attributes[name];
        return typeof value === "string" ? value : null;
    }
    getRootNode() {
        return this.parentElement ? this.parentElement.getRootNode() : this;
    }
    matches(selectors) {
        return selectors.split(",").some((selector) => this.under(selector.trim().split(/ (?![^[]*\])/)));
    }
    // The last part is this node, the earlier ones its ancestors in order.
    under(parts) {
        if (!this.is(parts.at(-1))) return false;
        return parts.length === 1 || this.ancestors().some((node) => node.under(parts.slice(0, -1)));
    }
    ancestors() {
        return this.parentElement ? [this.parentElement, ...this.parentElement.ancestors()] : [];
    }
    // tag, #id, .class and [name=value], [name*=value i] or [name], joined.
    is(selector) {
        const parts = selector.match(/^[a-z]+|#[\w-]+|\.[\w-]+|\[[^\]]+\]/gi) ?? [];
        return parts.length > 0 && parts.join("") === selector && parts.every((part) => {
            if (part[0] === "#") return this.attributes.id === part.slice(1);
            if (part[0] === ".") return (this.attributes.class ?? "").split(" ").includes(part.slice(1));
            if (part[0] !== "[") return this.tag === part;
            const [, name, sign, value] = part.match(/^\[([\w-]+)(?:(\*?=)["']?(.*?)["']?(?: i)?)?\]$/);
            const own = this.attributes[name];
            if (sign === undefined) return own !== undefined;
            return sign === "=" ? own === value : String(own ?? "").toLowerCase().includes(value);
        });
    }
    closest(selectors) {
        for (let node = this; node; node = node.parentElement) if (node.matches(selectors)) return node;
        return null;
    }
    all() {
        return this.children.filter((child) => child instanceof Node).flatMap((child) => [child, ...child.all()]);
    }
    querySelectorAll(selectors) {
        return this.all().filter((node) => node.matches(selectors));
    }
    querySelector(selectors) {
        return this.querySelectorAll(selectors)[0] ?? null;
    }
    click() {
        this.clicks++;
        if (this.attributes.type === "checkbox") this.checked = !this.checked;
        this.onclick();
    }
    blur() {}
    focus() {}
}

const node = (tag, attributes, ...children) => new Node(tag, attributes, children);
const button = (text, attributes = {}) => node("button", attributes, text);
const box = (text, attributes = {}) =>
    node("label", {}, text, node("input", {type: "checkbox", ...attributes}));

// Runs the script on `notice` and answers what it reported, once the engine
// has had its five seconds of a clock that runs fast. `words` are Berilo's,
// by the time each is sent; "ready" is checked here and left out.
async function visit(notice, {address = "https://news.example/", ancestors = [], words = [[0, "go"]], onTurn = () => {}} = {}) {
    const reports = [];
    const ears = [];
    const html = node("html", {}, node("body", {}, notice));
    const body = html.children[0];
    const document = {
        contentType: "text/html", documentElement: html, body, activeElement: null,
        querySelectorAll: (selectors) => html.querySelectorAll(selectors),
        querySelector: (selectors) => html.querySelector(selectors),
    };
    let now = 0;
    let next = 1;
    const timers = new Map();
    const later = (every) => (run, ms = 0) => {
        timers.set(next, {run, at: now + ms, every: every ? ms : 0});
        return next++;
    };
    const window = {addEventListener() {}, focus() {}, getComputedStyle: () => ({})};
    const url = new URL(address);
    Object.assign(window, {window, top: window, parent: window});
    if (ancestors.length) window.top = window.parent = {};
    const world = {
        ...window, document, URL, HTMLElement: Node, reports, ears,
        location: {
            href: address, hostname: url.hostname, protocol: url.protocol,
            ancestorOrigins: ancestors,
        },
        MutationObserver: class { observe() {} disconnect() {} },
        setTimeout: later(false), setInterval: later(true),
        clearTimeout: (id) => timers.delete(id), clearInterval: (id) => timers.delete(id),
    };
    world.window = Object.assign(window, {location: world.location});
    vm.runInNewContext(source, vm.createContext(world));
    assert.deepEqual(reports.splice(0), ears.length ? ["ready"] : []);
    for (const [at, word] of ears.length ? words : []) world.setTimeout(() => ears[0](word), at);
    while (now < 30000 && timers.size > 0) {
        const [id, timer] = [...timers].reduce((a, b) => (b[1].at < a[1].at ? b : a));
        now = Math.max(now, timer.at);
        if (timer.every) timer.at = now + timer.every;
        else timers.delete(id);
        timer.run();
        // Every promise the timer woke runs before the next timer.
        await new Promise((resolve) => setImmediate(resolve));
        onTurn(ears);
    }
    return reports;
}

// The notice of CookieInformation, whose rule opens the settings, turns three
// switches and saves with a button it falls back to.
function cookieInformation({accept, save, stuck = false, extra = []}) {
    const switches = ["functional", "statistic", "marketing"].map((name) => {
        const input = node("input", {type: "checkbox", checked: true});
        if (stuck && name === "marketing") input.onclick = () => { input.checked = true; };
        return node("div", {id: `switch-cookie_cat_${name}`}, input);
    });
    const controls = [accept, save].filter(Boolean);
    return {
        switches: switches.map((holder) => holder.children[0]),
        notice: node("div", {id: "coiOverlay", role: "dialog"}, ...switches, ...extra, ...controls),
    };
}

// What the page's rules can reach, in a scope of the guard alone.
function guard() {
    const inside = source.replace("\nstart();\n", "\nglobalThis.guard = {reads, judge, switchesOf};\n");
    const world = {location: {protocol: "https:", hostname: "a.example", href: "https://a.example/"}};
    world.window = world.globalThis = world;
    world.top = world.parent = world;
    world.document = {body: null, querySelectorAll: () => []};
    vm.runInNewContext(inside, vm.createContext(world));
    return world.guard;
}

const cases = {
    async an_accept_click_is_refused() {
        // The rule's own way out is the button that today accepts everything.
        const accept = button("Accept all", {class: "coi-banner__accept"});
        const {notice, switches} = cookieInformation({accept});
        const reports = await visit(notice);
        assert.equal(accept.clicks, 0);
        assert.deepEqual(reports, ["rejecting", "refused"]);
        assert.ok(switches.every((input) => !input.checked));

        const {reads, judge} = guard();
        for (const text of ["Accept all", "I agree", "ACEPTAR TODO", "Aceptar y continuar", "Tout accepter",
            "J’accepte", "Alle akzeptieren", "Zustimmen", "Accetta tutti", "Accepteer alles", "Godkend alle",
            "Hyväksy kaikki", "Zaakceptuj wszystko", "Принять все", "同意する", "OK", "Got it!", "Consent",
            "Accept all and save selection", "Accept selected & all others"]) {
            assert.equal(reads(button(text)), "accept", text);
            assert.equal(judge(button(text), {saving: true, answers: ["off"]}), "refuse", text);
        }
        // Words in a language no list has: its id says it.
        assert.equal(reads(button("Ndiyo", {id: "onetrust-accept-btn-handler"})), "accept");
        assert.equal(reads(button("Ndiyo", {class: "btn acceptAll"})), "accept");
        assert.equal(reads(button("Ndiyo", {id: "accept-non-essential"})), "accept");
        // A label inside the button, and a name only a reader hears.
        const inner = node("span", {}, "→");
        node("button", {"aria-label": "Allow all cookies"}, inner);
        assert.equal(judge(inner), "refuse");
    },

    async a_rejecting_text_is_pressed() {
        const {reads, judge} = guard();
        for (const text of ["Reject all", "Rechazar todas", "Continue without accepting →", "Nur notwendige Cookies",
            "Continuer sans accepter", "Do not accept", "Rifiuta", "Avvis alle", "Odrzuć wszystko", "拒否する"]) {
            assert.equal(reads(button(text)), "reject", text);
            assert.equal(judge(button(text)), "press", text);
        }
        assert.equal(reads(button("Settings", {class: "disabled:cursor-not-allowed"})), "other");
        const away = node("a", {href: "https://news.example/opt-out"}, "Reject all");
        assert.equal(judge(away), "refuse");
    },

    async the_reject_button_goes_first() {
        const reject = button("Decline all", {id: "declineButton"});
        const {notice, switches} = cookieInformation({accept: button("Accept all", {class: "coi-banner__accept"}), save: reject});
        assert.deepEqual(await visit(notice), ["rejecting", "sent"]);
        assert.equal(reject.clicks, 1);
        assert.ok(switches.every((input) => input.clicks === 0));

        // The platform's id on a button that now accepts is no reject button.
        const turned = button("Accept all", {id: "declineButton"});
        await visit(node("div", {id: "coiOverlay"}, turned));
        assert.equal(turned.clicks, 0);
    },

    async a_bare_button_of_a_page_is_left() {
        for (const attributes of [{id: "declineButton"}, {class: "rejectAll"}, {class: "cm-btn-decline"}]) {
            for (const around of [{id: "invitation"}, {role: "dialog"}]) {
                const own = button("Decline", attributes);
                assert.deepEqual(await visit(node("div", around, own)), [], JSON.stringify(attributes));
                assert.equal(own.clicks, 0);
            }
        }
        const klaro = button("Decline", {class: "cm-btn-decline"});
        assert.deepEqual(await visit(node("div", {class: "klaro"}, klaro)), ["rejecting", "sent"]);
        assert.equal(klaro.clicks, 1);
    },

    async save_with_a_toggle_on_is_refused() {
        // A switch that turns itself on again, and one the rule does not know.
        for (const broken of [{stuck: true}, {extra: [box("Advertising", {checked: true})]}]) {
            const save = button("Accept selected", {class: "coi-banner__accept"});
            const {notice} = cookieInformation({save, ...broken});
            assert.deepEqual(await visit(notice), ["rejecting", "refused"]);
            assert.equal(save.clicks, 0);
        }
        const {judge} = guard();
        const saving = (...others) => {
            const save = button("Save");
            node("div", {role: "dialog"}, save, ...others);
            return judge(save);
        };
        assert.equal(saving(box("Ads")), "press");
        assert.equal(saving(box("Ads"), box("Strictly necessary", {checked: true})), "press");
        assert.equal(saving(box("Ads"), box("Always on", {checked: true, disabled: true})), "press");
        assert.equal(saving(box("Ads"), box("Non-essential", {checked: true})), "refuse");
        assert.equal(saving(box("Ads"), node("span", {role: "switch", "aria-checked": "true"}, "x")), "refuse");
        assert.equal(saving(box("Ads"), node("span", {role: "switch"}, "x")), "refuse");
        // Nothing was read, so nothing is known to be off.
        assert.equal(saving(), "refuse");
        // A switch is clicked only to turn it off.
        assert.equal(judge(box("Ads").children[1]), "refuse");
        assert.equal(judge(box("Allow ads", {checked: true}).children[1]), "press");
    },

    async a_save_with_every_toggle_off_is_sent() {
        const save = button("Accept selected", {class: "coi-banner__accept"});
        const {notice, switches} = cookieInformation({save});
        assert.deepEqual(await visit(notice), ["rejecting", "sent"]);
        assert.equal(save.clicks, 1);
        assert.ok(switches.every((input) => !input.checked && input.clicks === 1));
    },

    async done_is_not_a_result() {
        // No notice, and one whose rule ends "done" without a click.
        assert.deepEqual(await visit(node("p", {}, "An article")), []);
        assert.deepEqual(await visit(node("div", {id: "coiOverlay", role: "dialog"}, "Cookies")), []);
        assert.ok(!/report\("?(?:rejected|done)/.test(source));
    },

    async pay_wall_is_left() {
        const controls = [
            button("Aceptar y continuar"), button("Rechazar y suscribirse", {id: "declineButton"}),
        ];
        assert.deepEqual(await visit(node("div", {role: "dialog"}, ...controls)), ["pay"]);
        assert.ok(controls.every((control) => control.clicks === 0));
        const price = [button("Accept"), button("Go ad-free for 2,99 €")];
        const inFrame = {address: "https://cdn.privacy-mgmt.com/x", ancestors: ["https://news.example"]};
        assert.deepEqual(await visit(node("div", {}, ...price), inFrame), ["pay"]);
        assert.ok(price.every((control) => control.clicks === 0));
    },

    async ad_frames_get_no_script() {
        const ancestors = ["https://news.example"];
        for (const [address, runs] of [
            ["https://ads.example/", false], ["https://privacy-mgmt.com.ads.example/", false],
            ["https://notprivacy-mgmt.com/", false], ["http://cdn.privacy-mgmt.com/", false],
            ["https://cdn.privacy-mgmt.com/", true], ["https://consentmanager.net./", true],
        ]) {
            const reject = button("Reject all", {class: "rejectAll"});
            const reports = await visit(node("div", {}, reject), {address, ancestors});
            assert.equal(reject.clicks, runs ? 1 : 0, address);
            assert.deepEqual(reports, runs ? ["rejecting", "sent"] : [], address);
        }
    },

    async nothing_runs_before_berilo_says_so() {
        for (const words of [[], [[0, "stop"]], [[0, "stop"], [50, "go"]], [[0, "GO"]]]) {
            const reject = button("Reject all", {id: "onetrust-reject-all-handler"});
            assert.deepEqual(await visit(node("div", {}, reject), {words}), [], JSON.stringify(words));
            assert.equal(reject.clicks, 0);
        }
        // Said twice, it runs once.
        const reject = button("Reject all", {id: "onetrust-reject-all-handler"});
        assert.deepEqual(await visit(node("div", {}, reject), {words: [[0, "go"], [0, "go"]]}), ["rejecting", "sent"]);
        assert.equal(reject.clicks, 1);
    },

    async a_stop_ends_the_run() {
        // Stopped after the first switch: nothing later is clicked or said.
        const save = button("Accept selected", {class: "coi-banner__accept"});
        const {notice, switches} = cookieInformation({save});
        let stop = false;
        switches[0].onclick = () => { stop = true; };
        const reports = await visit(notice, {onTurn: (ears) => { if (stop) ears[0]("stop"); }});
        assert.deepEqual(reports, ["rejecting"]);
        assert.equal(save.clicks, 0);
        assert.equal(switches.filter((input) => input.clicks > 0).length, 1);
    },
};

const run = cases[process.argv[3]];
assert.ok(run, `no case ${process.argv[3]}`);
await run();
