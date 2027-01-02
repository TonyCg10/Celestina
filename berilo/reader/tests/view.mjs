// The script of `berilo_reader::script` run whole on made-up pages, with a stand-in for the page; the case named on the command line checks what it did.
// Usage: node view.mjs SCRIPT CASE. `isProbablyReaderable` is the vendored
// one; `Readability` is replaced, since its parse needs a whole browser's DOM.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import vm from "node:vm";

const source = readFileSync(process.argv[2], "utf8");

class Text {
    constructor(text) {
        Object.assign(this, {nodeType: 3, textContent: text, parentNode: null});
    }
}

class Style {
    constructor() {
        this.values = new Map();
        this.cssText = "";
    }
    getPropertyValue(name) { return this.values.get(name)?.[0] ?? ""; }
    getPropertyPriority(name) { return this.values.get(name)?.[1] ?? ""; }
    setProperty(name, value, priority = "") { this.values.set(name, [value, priority]); }
    removeProperty(name) { this.values.delete(name); }
    get display() { return this.getPropertyValue("display"); }
}

class Element {
    constructor(localName, attributes = {}, children = []) {
        Object.assign(this, {nodeType: 1, localName, attributes: {...attributes}, childNodes: [], parentNode: null, style: new Style(), focused: 0});
        for (const child of children) this.appendChild(typeof child === "string" ? new Text(child) : child);
    }
    appendChild(node) {
        node.parentNode = this;
        this.childNodes.push(node);
        return node;
    }
    remove() {
        this.parentNode.childNodes = this.parentNode.childNodes.filter((node) => node !== this);
        this.parentNode = null;
    }
    get isConnected() { return this.localName === "html" || Boolean(this.parentNode?.isConnected); }
    get id() { return this.attributes.id ?? ""; }
    get className() { return this.attributes.class ?? ""; }
    get textContent() { return this.childNodes.map((node) => node.textContent).join(""); }
    set textContent(text) {
        this.childNodes = [];
        this.appendChild(new Text(text));
    }
    setAttribute(name, value) { this.attributes[name] = String(value); }
    // `style` is there while the attribute was written or a property is set.
    getAttribute(name) {
        if (name === "style" && this.style.values.size) return "set";
        return this.attributes[name] ?? null;
    }
    hasAttribute(name) { return name in this.attributes; }
    removeAttribute(name) { delete this.attributes[name]; }
    all() {
        return this.childNodes.filter((node) => node.nodeType === 1).flatMap((node) => [node, ...node.all()]);
    }
    matches(selector) {
        return selector === "li p" ? this.localName === "p" && this.parentNode?.localName === "li" : false;
    }
    focus() {
        this.focused += 1;
        document.activeElement = this;
    }
    attachShadow() {
        this.shadow = new Element("shadow");
        return this.shadow;
    }
}

let document;

function page(bodyChildren) {
    const body = new Element("body", {}, bodyChildren);
    const root = new Element("html", {}, [body]);
    document = {
        documentElement: root,
        body,
        activeElement: body,
        readyState: "complete",
        baseURI: "https://news.example/today/story",
        createElement: (name) => new Element(name),
        createTextNode: (text) => new Text(text),
        cloneNode: () => ({}),
        querySelectorAll: (selector) => selector === "div > br" ? [] : root.all().filter((node) => ["p", "pre", "article"].includes(node.localName)),
    };
    return document;
}

const listeners = new Map();
const reports = [];
const window = {
    scrollX: 0,
    scrollY: 0,
    addEventListener: (type, listener) => listeners.set(type, listener),
    removeEventListener: (type) => listeners.delete(type),
    scrollTo({left, top}) { Object.assign(window, {scrollX: left, scrollY: top}); },
};
window.top = window;

// The page's timers, run by hand in the order of their time.
const timers = new Map();
let timer = 0;
const tick = () => {
    const [id, {run}] = [...timers].reduce((a, b) => (b[1].at < a[1].at ? b : a));
    timers.delete(id);
    run();
};

let parsed = null;
function run(doc) {
    timers.clear();
    const sheets = [];
    const context = vm.createContext({
        window,
        document: doc,
        location: {protocol: "https:", hostname: "news.example"},
        reports,
        URL,
        setTimeout: (run, at) => { timers.set(++timer, {run, at}); return timer; },
        clearTimeout: (id) => timers.delete(id),
        Readability: null,
        CSSStyleSheet: class {
            constructor() { sheets.push(this); }
            replaceSync(text) { this.text = text; }
        },
        __parse: () => parsed,
    });
    vm.runInContext(source.replace("\nstart();\n", "\nReadability = function () { this.parse = __parse; };\nstart();\n"), context);
    const send = (command) => context.command(JSON.stringify(command));
    return {send, sheets};
}

const key = (name) => {
    let stopped = false;
    listeners.get("keydown")?.({key: name, isTrusted: true, preventDefault() {}, stopImmediatePropagation() { stopped = true; }});
    return stopped;
};
const words = "A sentence of a long story that goes on and on. ".repeat(20);
const hosts = () => document.documentElement.childNodes.filter((node) => node.localName === "berilo-reader");

const cases = {
    button_only_with_an_article() {
        run(page([new Element("p", {}, ["Short."])]));
        assert.deepEqual(reports.splice(0), ["unreadable"]);
        const {send} = run(page([new Element("p", {}, [words]), new Element("p", {}, [words])]));
        assert.deepEqual(reports.splice(0), ["readable"]);
        // Readability finds nothing after all: nothing is drawn.
        send({op: "enter"});
        assert.deepEqual(reports.splice(0), ["failed"]);
        assert.equal(hosts().length, 0);
    },

    a_page_its_script_draws_is_looked_at_again() {
        const doc = page([new Element("div")]);
        const {send} = run(doc);
        assert.deepEqual(reports.splice(0), ["unreadable"]);
        tick();
        assert.deepEqual(reports.splice(0), [], "nothing changed");
        const story = [new Element("p", {}, [words]), new Element("p", {}, [words])];
        story.forEach((part) => doc.body.appendChild(part));
        tick();
        assert.deepEqual(reports.splice(0), ["readable"]);
        // Another address of the same document, drawn after Berilo asks: the
        // looks start over, and none of the earlier ones is left.
        send({op: "check"});
        assert.deepEqual(reports.splice(0), ["readable"]);
        story.forEach((part) => part.remove());
        const looks = timers.size;
        tick();
        assert.deepEqual(reports.splice(0), ["unreadable"]);
        // A page that changes for ever is left alone in the end.
        for (let count = 1; timers.size; count++) {
            assert.ok(count < looks && looks <= 5);
            doc.body.appendChild(story[0]);
            tick();
        }
        for (let count = 0; count < 50; count++) send({op: "check"});
        assert.equal(timers.size, looks);
    },

    handlers_and_scripts_are_stripped() {
        const hostile = new Element("div", {onclick: "x()"}, [
            new Element("p", {onmouseover: "x()", style: "position:fixed", class: "lead", id: "a"}, ["Kept text"]),
            new Element("script", {}, ["alert(1)"]),
            new Element("style", {}, ["body{}"]),
            new Element("form", {action: "https://evil.example"}, [new Element("input", {type: "password"}), "inside form"]),
            new Element("iframe", {src: "https://evil.example"}),
            new Element("svg", {onload: "x()"}),
            new Element("a", {href: "javascript:alert(1)", onclick: "x()"}, ["bad link"]),
            new Element("a", {href: "../other"}, ["good link"]),
            new Element("img", {src: "data:text/html,x", onerror: "x()"}),
            new Element("img", {src: "/photo.jpg", srcset: "x 2x", alt: "A photo", onerror: "x()"}),
            new Element("custom-box", {onfocus: "x()"}, [new Element("em", {}, ["unwrapped"])]),
        ]);
        parsed = {title: "<img src=x>", byline: "Nora Vidal", textContent: words, content: hostile};
        const {send, sheets} = run(page([new Element("p", {}, [words])]));
        send({op: "enter", look: {face: "sans", size: 999, width: "wide", background: "}; x{"}});
        const [host] = hosts();
        const drawn = host.shadow.all();
        const names = drawn.map((node) => node.localName);
        for (const name of ["script", "style", "form", "input", "iframe", "svg", "custom-box"]) assert.ok(!names.includes(name), name);
        for (const node of drawn) {
            for (const name of Object.keys(node.attributes)) {
                assert.ok(["class", "tabindex", "role", "href", "rel", "src", "alt"].includes(name), `${node.localName} ${name}`);
            }
        }
        const text = host.shadow.textContent;
        assert.ok(text.includes("Kept text") && text.includes("unwrapped") && text.includes("bad link"));
        assert.ok(!text.includes("alert(1)") && !text.includes("inside form"));
        const links = drawn.filter((node) => node.localName === "a");
        assert.deepEqual(links.map((node) => node.attributes.href), [undefined, "https://news.example/other"]);
        const images = drawn.filter((node) => node.localName === "img");
        assert.deepEqual(images.map((node) => node.attributes.src), ["https://news.example/photo.jpg"]);
        assert.equal(drawn.find((node) => node.localName === "h1").textContent, "<img src=x>");
        const css = sheets.at(-1).text;
        assert.ok(css.includes("font-size: 28px") && css.includes("max-width: 800px") && css.includes("#101115") && !css.includes("x{"));
    },

    leaving_restores_the_page() {
        const field = new Element("input");
        const doc = page([field, new Element("p", {}, [words])]);
        doc.activeElement = field;
        doc.documentElement.style.setProperty("overflow", "scroll", "important");
        parsed = {title: "Story", textContent: words, content: new Element("div", {}, [new Element("p", {}, [words])])};
        Object.assign(window, {scrollX: 3, scrollY: 900});
        const {send, sheets} = run(doc);
        send({op: "enter", look: {}});
        send({op: "enter", look: {}});
        assert.equal(hosts().length, 1);
        assert.equal(doc.documentElement.style.getPropertyValue("overflow"), "hidden");
        assert.notEqual(doc.activeElement, field);
        send({op: "look", look: {background: "sepia"}});
        assert.ok(sheets.at(-1).text.includes("#f1e7d3"));
        Object.assign(window, {scrollX: 0, scrollY: 0});
        assert.equal(key("a"), false);
        assert.equal(key("Escape"), true);
        assert.equal(hosts().length, 0);
        assert.equal(listeners.size, 0);
        assert.deepEqual([window.scrollX, window.scrollY], [3, 900]);
        assert.equal(doc.activeElement, field);
        assert.equal(doc.documentElement.style.getPropertyValue("overflow"), "scroll");
        assert.equal(doc.documentElement.style.getPropertyPriority("overflow"), "important");
        // A page that had no style attribute gets none.
        doc.documentElement.style.removeProperty("overflow");
        send({op: "enter", look: {}});
        send({op: "leave"});
        assert.equal(doc.documentElement.getAttribute("style"), null);
        assert.deepEqual(reports.slice(1), ["reading", "reading", "left", "reading", "left"]);
    },
};

cases[process.argv[3]]();
