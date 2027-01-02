// Berilo's reading mode, run in its own isolated world after Readability: says whether the page has an article, draws it over the page in a closed shadow root and gives the page back as it was.
// The builder (src/script.rs) defines `report`, `hear`, `Readability` and `isProbablyReaderable` in the same scope, and calls `start()`.

// What an article may hold. Everything drawn is made anew from these names, so
// no handler, script, style, form or frame of the page can come along.
const KEPT = new Set(("a abbr b blockquote br caption cite code dd del dl dt em figcaption figure h1 h2 h3 h4 h5 h6 hr i img ins " +
    "kbd li mark ol p pre q s samp small strong sub sup table tbody td tfoot th thead time tr u ul var").split(" "));
// Left out with all they hold; any other unknown element gives up its place to
// its children.
const DROPPED = new Set(("applet audio base button canvas embed form frame frameset iframe input link math meta noscript " +
    "object option script select style svg template textarea video").split(" "));
const ATTRIBUTES = {img: ["alt", "width", "height"], ol: ["start"], td: ["colspan", "rowspan"], th: ["colspan", "rowspan"], abbr: ["title"]};
const URL_OF = {a: "href", img: "src"};
const DEPTH_MAX = 64;
const NODES_MAX = 20000;
const ELEMENTS_MAX = 50000;
const COMMAND_MAX = 1024;
// When a page is looked at again after a check, for one that its own script
// draws. Then no more: a page that never rests costs these looks only.
const AGAIN_MS = [500, 1500, 4000, 10000];

const FACES = {serif: "'Noto Serif', Georgia, serif", sans: "Geist, sans-serif"};
const WIDTHS = {narrow: 560, medium: 680, wide: 800};
const BACKGROUNDS = {dark: ["#101115", "#f7f8fc"], sepia: ["#f1e7d3", "#3b3024"], light: ["#fbfbfa", "#1d1d1f"]};

// The view while it is drawn: its parts and what the page had before.
let view = null;
// The looks to come, and what the last one said.
let again = [];
let readable = null;

function webUrl(value) {
    try {
        const url = new URL(value, document.baseURI);
        return url.protocol === "http:" || url.protocol === "https:" ? url.href : null;
    } catch {
        return null;
    }
}

function copy(from, to, depth, budget) {
    for (const node of from.childNodes) {
        if (--budget.left < 0) return;
        if (node.nodeType === 3) {
            to.appendChild(document.createTextNode(node.textContent));
            continue;
        }
        if (node.nodeType !== 1 || depth >= DEPTH_MAX) continue;
        const name = node.localName.toLowerCase();
        if (DROPPED.has(name)) continue;
        if (!KEPT.has(name)) {
            copy(node, to, depth + 1, budget);
            continue;
        }
        const made = document.createElement(name);
        for (const attribute of ATTRIBUTES[name] ?? []) {
            const value = node.getAttribute(attribute);
            if (value !== null) made.setAttribute(attribute, value);
        }
        const address = URL_OF[name];
        const url = address && node.getAttribute(address) !== null ? webUrl(node.getAttribute(address)) : null;
        if (url) made.setAttribute(address, url);
        if (name === "a") made.setAttribute("rel", "noreferrer noopener");
        if (name === "img" && !url) continue;
        to.appendChild(made);
        copy(node, made, depth + 1, budget);
    }
}

// Readability takes the page apart, so it reads a clone; the serializer hands
// back its element, and no HTML text is ever parsed again.
function article() {
    try {
        const found = new Readability(document.cloneNode(true), {serializer: (element) => element, maxElemsToParse: ELEMENTS_MAX}).parse();
        return found && found.content ? found : null;
    } catch {
        return null;
    }
}

function element(name, text) {
    const made = document.createElement(name);
    if (text) made.textContent = text;
    return made;
}

function styles(look) {
    const size = Math.min(28, Math.max(14, Math.round(Number(look?.size)) || 19));
    const face = FACES[look?.face] ?? FACES.serif;
    const width = WIDTHS[look?.width] ?? WIDTHS.medium;
    const [back, ink] = BACKGROUNDS[look?.background] ?? BACKGROUNDS.dark;
    return `
.page { position: absolute; inset: 0; overflow: auto; outline: none; padding: 32px 24px; background: ${back}; color: ${ink};
    font-family: ${face}; font-size: ${size}px; line-height: 1.65; overflow-wrap: break-word; }
main { max-width: ${width}px; margin: 0 auto; }
h1 { font-size: 32px; line-height: 1.2; margin: 0 0 6px; }
.by { font-size: 13px; opacity: 0.7; }
p, ul, ol, blockquote, pre, table, figure { margin: 16px 0; }
img { max-width: 100%; height: auto; border-radius: 8px; }
figure { margin-left: 0; margin-right: 0; }
figcaption { font-size: 13px; opacity: 0.7; }
blockquote { padding-left: 16px; border-left: 3px solid currentColor; }
pre { overflow: auto; font-size: 0.85em; }
table { border-collapse: collapse; display: block; overflow: auto; }
td, th { border: 1px solid currentColor; padding: 4px 8px; }
a { color: inherit; }
`;
}

function apply(look) {
    view?.sheet.replaceSync(styles(look));
}

function onKey(event) {
    if (!view || !event.isTrusted || event.key !== "Escape" || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    leave();
}

function enter(look) {
    if (view) {
        apply(look);
        report("reading");
        return;
    }
    const found = document.body ? article() : null;
    if (!found) {
        report("failed");
        return;
    }
    const root = document.documentElement;
    const before = {
        x: window.scrollX,
        y: window.scrollY,
        focus: document.activeElement,
        styled: root.getAttribute("style") !== null,
        overflow: root.style.getPropertyValue("overflow"),
        priority: root.style.getPropertyPriority("overflow"),
    };
    // Inline and important, so no rule of the page moves or hides it.
    const host = document.createElement("berilo-reader");
    host.style.cssText = "all: initial !important; position: fixed !important; inset: 0 !important; z-index: 2147483647 !important; display: block !important;";
    const shadow = host.attachShadow({mode: "closed"});
    // A constructed sheet is not held by the page's style policy.
    const sheet = new CSSStyleSheet();
    shadow.adoptedStyleSheets = [sheet];
    const page = element("div");
    page.setAttribute("class", "page");
    page.setAttribute("tabindex", "-1");
    page.setAttribute("role", "article");
    const main = element("main");
    main.appendChild(element("h1", String(found.title ?? "")));
    const words = String(found.textContent ?? "").split(/\s+/).filter(Boolean).length;
    const line = [found.byline, location.hostname, `${Math.max(1, Math.round(words / 220))} min`];
    const by = element("div", line.filter(Boolean).join(" · "));
    by.setAttribute("class", "by");
    main.appendChild(by);
    const body = element("div");
    if (found.dir === "rtl") body.setAttribute("dir", "rtl");
    copy(found.content, body, 0, {left: NODES_MAX});
    main.appendChild(body);
    page.appendChild(main);
    shadow.appendChild(page);
    view = {host, sheet, before};
    apply(look);
    root.appendChild(host);
    root.style.setProperty("overflow", "hidden", "important");
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("popstate", leave);
    page.focus({preventScroll: true});
    report("reading");
}

function leave() {
    if (!view) return;
    const {host, before} = view;
    view = null;
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("popstate", leave);
    host.remove();
    const root = document.documentElement;
    if (before.overflow) root.style.setProperty("overflow", before.overflow, before.priority);
    else root.style.removeProperty("overflow");
    if (!before.styled && !root.getAttribute("style")) root.removeAttribute("style");
    if (before.focus?.isConnected && before.focus !== document.body) before.focus.focus({preventScroll: true});
    window.scrollTo({left: before.x, top: before.y, behavior: "instant"});
    report("left");
}

function hasArticle() {
    try {
        return Boolean(document.body) && isProbablyReaderable(document);
    } catch {
        return false;
    }
}

// Says what is there now, and for a while what it changes to.
function check() {
    again.forEach(clearTimeout);
    readable = hasArticle();
    report(readable ? "readable" : "unreadable");
    again = AGAIN_MS.map((after) => setTimeout(() => {
        const now = hasArticle();
        if (now === readable) return;
        readable = now;
        report(readable ? "readable" : "unreadable");
    }, after));
}

// The one door in: a JSON string Berilo wrote.
function receive(text) {
    if (typeof text !== "string" || text.length > COMMAND_MAX) return;
    let command;
    try {
        command = JSON.parse(text);
    } catch {
        return;
    }
    if (command?.op === "enter") enter(command.look);
    else if (command?.op === "look") apply(command.look);
    else if (command?.op === "leave") leave();
    else if (command?.op === "check") check();
}

function start() {
    hear(receive);
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", check, {once: true});
    else check();
}
