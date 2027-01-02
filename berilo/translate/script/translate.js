// Berilo's page translation, run in its own isolated world: says the page's language, gives its text in blocks, puts translations into the text nodes that are there and gives the page its own text back.
// The builder (src/script.rs) defines `report` and `hear` in the same scope and calls `start()`.

// The same bounds as src/queue.rs, src/page.rs and src/message.rs, which
// hold whatever this script does.
const BLOCK_MAX = 16 * 1024;
const PAGE_BLOCKS_MAX = 16 * 1024;
const PAGE_TEXT_MAX = 4 * 1024 * 1024;
const MESSAGE_BLOCKS_MAX = 500;
const SAMPLE_MAX = 4096;
const LANG_MAX = 64;
// Bytes of a message as the channel writes it: text in JSON in JSON. The
// channel drops it at 256 KiB.
const MESSAGE_MAX = 200 * 1024;
// A run of inline text is cut here, well before a block is too long.
const RUN_NODES_MAX = 100;
const RUN_CHARS_MAX = 4000;
const NODES_MAX = 100000;
// The channel turns deaf to a document over 100 messages a second.
const GIVE_MS = 100;
const SETTLE_MS = 500;
const DIRTY_MAX = 200;
// When the page is looked at for its language, for one its own script draws;
// a page with little text speaks from the third look on.
const LOOKS_MS = [0, 500, 1500, 4000, 10000];
const ENOUGH_LETTERS = 200;

// Fields, media, and text that is not prose.
const CLOSED = new Set(("applet audio canvas code datalist embed frame frameset head iframe input kbd link math meta meter " +
    "noscript object optgroup option output pre progress samp script select style svg template textarea title tt var video").split(" "));
const FIELD_ROLES = new Set(["textbox", "searchbox", "combobox", "spinbutton"]);

// The browser's own members: a form answers `form.translate` with its input
// of that name, and the document does so with some elements.
const own = (proto, key) => {
    const found = Object.getOwnPropertyDescriptor(proto, key);
    return Function.prototype.call.bind(found.get ?? found.value);
};
const nameOf = own(Element.prototype, "localName");
const attributeOf = own(Element.prototype, "getAttribute");
const shadowOf = own(Element.prototype, "shadowRoot");
const rectOf = own(Element.prototype, "getBoundingClientRect");
const editable = own(HTMLElement.prototype, "isContentEditable");
const translatable = own(HTMLElement.prototype, "translate");
const parentOf = own(Node.prototype, "parentNode");
const typeOf = own(Node.prototype, "nodeType");
const connected = own(Node.prototype, "isConnected");
const holds = own(Node.prototype, "contains");
const rootOf = own(Document.prototype, "documentElement");
const modeOf = own(Document.prototype, "designMode");
const stateOf = own(Document.prototype, "readyState");
const walk = own(Document.prototype, "createTreeWalker");

const encoder = new TextEncoder();
const bytes = (text) => encoder.encode(text).length;

// The run under way, and the looks for the language.
let work = null;
let looks = [];
let spoken = null;

// Whether nothing under `element` is read or written.
function closed(element) {
    if (!(element instanceof HTMLElement) || CLOSED.has(nameOf(element))) return true;
    if (editable(element) || !translatable(element)) return true;
    const role = attributeOf(element, "role");
    // The first role known is the one in force: a field's among others is taken for it.
    return role !== null && role.toLowerCase().split(/\s+/).some((one) => FIELD_ROLES.has(one));
}

// Whether `node` is under nothing closed, through its shadow hosts too.
function open(node) {
    if (modeOf(document) === "on") return false;
    for (let at = node; at; at = at instanceof ShadowRoot ? at.host : parentOf(at)) {
        if (typeOf(at) === 1 && closed(at)) return false;
    }
    return true;
}

// The runs of text nodes under `from` that read as one: of one block, with
// nothing but inline elements between them. What the run under way already
// has is left out.
function* runs(from) {
    if (!open(from)) return;
    const places = [from];
    let left = NODES_MAX;
    while (places.length) {
        const root = places.pop();
        const blocks = new Map();
        let run = [];
        let size = 0;
        let block = null;
        let cut = true;
        const ended = () => {
            const whole = run;
            while (whole.length && !whole.at(-1).data.trim()) whole.pop();
            [run, size] = [[], 0];
            return whole;
        };
        const walker = walk(document, root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, (node) => {
            if (typeOf(node) !== 1 || !closed(node)) return NodeFilter.FILTER_ACCEPT;
            cut = true;
            return NodeFilter.FILTER_REJECT;
        });
        for (let node = root; node && left > 0; node = walker.nextNode(), left--) {
            if (typeOf(node) === 1) {
                const display = getComputedStyle(node).display;
                const shadow = shadowOf(node);
                const flows = !shadow && nameOf(node) !== "br" && (display === "inline" || display === "contents");
                blocks.set(node, (flows && blocks.get(parentOf(node))) || node);
                cut ||= !flows;
                if (shadow) {
                    places.push(shadow);
                    work?.observer.observe(shadow, WATCHED);
                }
                continue;
            }
            if (typeOf(node) !== 3) continue;
            if (work?.known.get(node) === node.data) {
                cut = true;
                continue;
            }
            const here = blocks.get(parentOf(node)) ?? root;
            if (cut || here !== block || run.length >= RUN_NODES_MAX || size + node.data.length > RUN_CHARS_MAX) {
                const whole = ended();
                if (whole.length) yield whole;
            }
            [block, cut] = [here, false];
            if (!run.length && !node.data.trim()) continue;
            run.push(node);
            size += node.data.length;
        }
        const whole = ended();
        if (whole.length) yield whole;
    }
}

// Spaces as the page shows them, and no character that is no text.
function tidy(text, lines) {
    const spaced = lines ? text.replace(/[\0-\x08\x0b-\x1f\x7f]+/g, " ") : text.replace(/[\0-\x20\x7f]+/g, " ");
    return spaced.toWellFormed();
}

const escaped = (text) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

// A run as a block: its text as the translator takes it, each node with words
// between marks of its own when there are several.
function made(run) {
    const nodes = run.filter((node) => node.data.trim());
    const lines = getComputedStyle(run[0].parentElement ?? rootOf(document)).whiteSpaceCollapse !== "collapse";
    const last = nodes.length - 1;
    let slot = 0;
    const parts = run.map((node) => {
        if (!node.data.trim()) return " ";
        let text = tidy(node.data, lines);
        if (slot === 0) text = text.trimStart();
        if (slot === last) text = text.trimEnd();
        text = escaped(text);
        return last ? `<span id="${slot++}">${text}</span>` : text;
    });
    const text = parts.join("");
    const wanted = /\p{L}/u.test(nodes.map((node) => node.data).join("")) && bytes(text) <= BLOCK_MAX;
    return wanted ? {nodes, before: nodes.map((node) => node.data), text} : null;
}

// What the person sees goes first, then what is below, above and hidden.
function distance(block) {
    const holder = block.nodes[0].parentElement;
    if (!holder) return 3;
    const {top, bottom, width, height} = rectOf(holder);
    if (!width && !height) return 3;
    if (bottom < 0) return 2;
    return top < innerHeight ? 0 : 1;
}

function collect(roots) {
    const found = [];
    for (const root of roots) {
        for (const run of runs(root)) {
            if (work.count + found.length >= PAGE_BLOCKS_MAX) break;
            const block = made(run);
            if (!block) continue;
            work.size += bytes(block.text);
            if (work.size > PAGE_TEXT_MAX) {
                work.count = PAGE_BLOCKS_MAX;
                break;
            }
            for (const node of block.nodes) work.known.set(node, node.data);
            found.push([distance(block), block]);
        }
    }
    work.count += found.length;
    found.sort((a, b) => a[0] - b[0]);
    for (const [, block] of found) work.queue.push(block);
}

// One message, and the next after a rest.
function give() {
    const mine = work;
    const blocks = [];
    let size = 0;
    while (mine.queue.length && blocks.length < MESSAGE_BLOCKS_MAX) {
        const block = mine.queue[0];
        const cost = bytes(JSON.stringify(JSON.stringify(block.text))) + 32;
        if (blocks.length && size + cost > MESSAGE_MAX) break;
        size += cost;
        mine.queue.shift();
        mine.blocks.set(++mine.last, block);
        blocks.push([mine.last, block.text]);
    }
    const more = mine.queue.length > 0;
    report(JSON.stringify({kind: "blocks", run: mine.run, blocks, more}));
    mine.giving = more ? setTimeout(give, GIVE_MS) : 0;
}

const WATCHED = {subtree: true, childList: true, characterData: true};

function changed(records) {
    for (const {type, target, addedNodes} of records) {
        if (type === "characterData") {
            if (typeOf(target) === 3 && work.known.get(target) !== target.data) forget(target);
            continue;
        }
        for (const node of addedNodes) {
            if (typeOf(node) === 1) soon(node);
            else if (typeOf(node) === 3) soon(parentOf(node));
        }
    }
}

// The page wrote `node` itself: it is read anew.
function forget(node) {
    work.known.delete(node);
    work.written.delete(node);
    soon(parentOf(node));
}

function soon(element) {
    if (!element || work.count >= PAGE_BLOCKS_MAX) return;
    if (work.dirty.size < DIRTY_MAX) work.dirty.add(element);
    else work.dirty = new Set([rootOf(document)]);
    work.settling ||= setTimeout(settle, SETTLE_MS);
}

function settle() {
    work.settling = 0;
    const dirty = [...work.dirty].filter((node) => connected(node));
    work.dirty = new Set();
    collect(dirty.filter((node) => !dirty.some((other) => other !== node && holds(other, node))));
    if (work.queue.length && !work.giving) give();
}

function take(run) {
    restore();
    work = {run, blocks: new Map(), known: new Map(), written: new Map(), queue: [], dirty: new Set(),
        last: 0, count: 0, size: 0, giving: 0, settling: 0, observer: new MutationObserver(changed)};
    work.observer.observe(document, WATCHED);
    try {
        collect([rootOf(document)]);
    } finally {
        // Without an answer Berilo would wait for ever.
        give();
    }
}

const ENTITIES = {"&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": "\"", "&#39;": "'"};
const plain = (text) => text.replace(/&(?:amp|lt|gt|quot|#39);/g, (entity) => ENTITIES[entity]);

// The translation's text for each of `count` nodes. Only the marks `made`
// wrote are marks; anything else, other tags included, is text. Nodes do not
// move, so words that changed places go to the later node: the sentence
// always reads in its order.
function pieces(text, count) {
    if (count === 1) return [plain(text)];
    const all = new Array(count).fill("");
    let slot = 0;
    for (const part of text.split(/(<span id="\d{1,3}">|<\/span>)/)) {
        const mark = /^<span id="(\d+)">$/.exec(part);
        if (mark) slot = Math.max(slot, Math.min(Number(mark[1]), count - 1));
        else if (part !== "</span>") all[slot] += plain(part);
    }
    return all;
}

function put(id, text) {
    const block = work.blocks.get(id);
    if (!block) return;
    work.blocks.delete(id);
    const {nodes, before} = block;
    if (!nodes.every((node, i) => node.data === before[i] && open(parentOf(node)))) {
        for (const node of nodes) forget(node);
        return;
    }
    const texts = pieces(text, nodes.length);
    if (!texts.join("").trim()) return;
    const last = nodes.length - 1;
    texts[0] = /^\s*/.exec(before[0])[0] + texts[0].trimStart();
    texts[last] = texts[last].trimEnd() + /\s*$/.exec(before[last])[0];
    nodes.forEach((node, i) => {
        work.known.set(node, texts[i]);
        work.written.set(node, {before: before[i], after: texts[i]});
        node.data = texts[i];
    });
}

function restore() {
    if (!work) return;
    const {written, observer, giving, settling} = work;
    work = null;
    observer.disconnect();
    clearTimeout(giving);
    clearTimeout(settling);
    for (const [node, {before, after}] of written) {
        // What the page wrote since is the page's.
        if (node.data === after) node.data = before;
    }
}

function speak(turn) {
    const root = rootOf(document);
    if (!root) return;
    let text = "";
    for (const run of runs(root)) {
        text += `${run.map((node) => node.data).join("")}\n`;
        if (text.length >= SAMPLE_MAX * 2) break;
    }
    text = tidy(text, false).trim().slice(0, SAMPLE_MAX).toWellFormed();
    const enough = (text.match(/\p{L}/gu) ?? []).length >= ENOUGH_LETTERS;
    if (!enough && turn < 2) return;
    const lang = attributeOf(root, "lang")?.slice(0, LANG_MAX).toWellFormed() ?? null;
    const word = JSON.stringify({kind: "language", lang, sample: text});
    if (word !== spoken && (text || lang)) report(word);
    spoken = word;
    if (enough) quiet();
}

function quiet() {
    for (const look of looks) clearTimeout(look);
    looks = [];
}

function check() {
    quiet();
    restore();
    spoken = null;
    looks = LOOKS_MS.map((after, turn) => setTimeout(() => speak(turn), after));
}

function start() {
    hear((text) => {
        const command = JSON.parse(text);
        if (command.op === "check") check();
        else if (command.op === "take") {
            quiet();
            take(command.run);
        } else if (work?.run !== command.run) return;
        else if (command.op === "put") put(command.block, command.text);
        else if (command.op === "restore") restore();
    });
    if (stateOf(document) === "loading") addEventListener("DOMContentLoaded", check, {once: true});
    else check();
}
