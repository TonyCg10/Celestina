// Berilo's page turner: on the person's `>`, `<` or `v` gesture it follows the page's own next or previous page or presses its "load more". With several controls it numbers them and waits for the person's click or Berilo's `pick`. Runs in Berilo's world of the top page.
"use strict";
const WORDS = {
  next: /^(?:(?:go to|ir a la|ir a|la) )?(?:(?:p[aá]gina )?siguiente(?: p[aá]gina)?|next(?: page)?|older(?: posts)?|suivante?|weiter)$/,
  prev: /^(?:(?:go to|ir a la|ir a|la) )?(?:(?:p[aá]gina )?anterior(?: p[aá]gina)?|prev(?:ious)?(?: page)?|newer(?: posts)?|pr[eé]c[eé]dente?|zur[uü]ck)$/,
};
const ARROW = { next: /^[›→>]$/, prev: /^[‹←<]$/ };
// On many sites the double arrow is the first or last page: it counts only when no single one does.
const DOUBLE = { next: /^(?:»|>>)$/, prev: /^(?:«|<<)$/ };
const ENDS = /(?:^|\s)(?:first|last|primera?|[uúÚ]ltim[ao])(?:$|\s)/i;
const CAROUSEL = '[class*="carousel" i], [class*="slider" i], [class*="swiper" i], [class*="slick" i], [class*="calendar" i], [class*="datepicker" i], [class*="lightbox" i]';
// "pagination", "paginator", "paginación", "paginador", or "pager" as a word; never "pagina", which is just a page.
const PAGER_NAME = /pagina(?:t|ci[oó]n|dor)|(?:^|[\s_-])pager(?:$|[\s_-])/i;

const isPager = (el) => !["BODY", "HTML", "MAIN"].includes(el.tagName)
  && ["class", "id", "aria-label"].some((name) => PAGER_NAME.test(el.getAttribute(name) || ""))
  && !el.querySelector('textarea, input:not([type="hidden"]):not([type="number"])');

const usable = (el) => !el.disabled && el.getAttribute("aria-disabled") !== "true"
  && !el.closest('.disabled, [aria-disabled="true"]') && el.getClientRects().length > 0
  // An `<a>` with no address and no role of a control does nothing.
  && !(el.tagName === "A" && !el.hasAttribute("href") && !el.hasAttribute("tabindex")
    && el.getAttribute("role") !== "button")
  // A button that submits a form is the form's, not a pager's.
  && !(el.tagName === "BUTTON" && el.type === "submit" && el.form);

const labels = (el) => [el.getAttribute("aria-label"), el.getAttribute("title"), el.textContent]
  .map((text) => (text || "").trim().replace(/\s+/g, " ").toLowerCase()).filter(Boolean);

// 2: named so by a word or a single arrow; 1: by a double arrow alone; 0: not.
const rank = (el, way, arrows) => {
  const said = labels(el);
  if (said.some((text) => ENDS.test(text))) return 0;
  const bare = said.map((text) => text.replace(/^[‹«←<›»→>\s]+|[‹«←<›»→>\s]+$/g, ""));
  if (bare.some((text) => WORDS[way].test(text))) return 2;
  if (!arrows) return 0;
  if (said.some((text) => ARROW[way].test(text))) return 2;
  return said.some((text) => DOUBLE[way].test(text)) ? 1 : 0;
};

// Outside a pager: a link that leads to another address.
const elsewhere = (link) => {
  const href = link.getAttribute("href");
  if (href.startsWith("#") || /^javascript:/i.test(href)) return false;
  return link.href.split("#")[0] !== location.href.split("#")[0];
};

const pagers = () => [...document.querySelectorAll('[class], [id], [aria-label]')].filter(isPager);

// The links beside each marked current page, by its number.
const numbered = (way, within) => {
  // What is marked for assistive technology, and by a class.
  const marked = [...document.querySelectorAll('[aria-current="page"]'),
    ...[...document.querySelectorAll('[class*="pagina" i] .active, [class*="pagina" i] .current, [class*="pagina" i][class*="active" i]')]
      .filter((el) => !/in(?:ter)?active/i.test(el.getAttribute("class")))];
  const out = [];
  for (const here of marked) {
    const at = Number(here.textContent.trim());
    if (!Number.isInteger(at) || at < 1 || !within.some((pager) => pager.contains(here))) continue;
    const want = String(way === "next" ? at + 1 : at - 1);
    // Out from the current page, as far as its outermost pager.
    for (let box = here.parentElement; box && box !== document.body; box = box.parentElement) {
      const found = [...box.querySelectorAll('a, button, [role="button"]')]
        .find((el) => el.textContent.trim() === want && usable(el) && !el.closest(CAROUSEL));
      if (found) {
        out.push(found);
        break;
      }
      if (!within.some((pager) => pager !== box && pager.contains(box))) break;
    }
  }
  return out;
};

const CLICKABLE = 'a, button, [role="button"], input[type="button"]';
const MOST = 9;

// The paginator a control is of, or the block it sits in. A wrapper of one
// control alone (`li.pagination-next`) is not one.
const boxOf = (el) => {
  let box = el.parentElement;
  while (box && box !== document.body && !isPager(box)) box = box.parentElement;
  if (!box || box === document.body) return el.parentElement;
  while (box.querySelectorAll(CLICKABLE).length < 2 && box.parentElement && isPager(box.parentElement)) {
    box = box.parentElement;
  }
  return box;
};

// A paginator's place: tags with the ids and classes that name it, never one
// with a digit or that says a state.
const NAME = /^[\p{L}_-]+$/u;
const STATE = /^(?:is|has)-|active|disabled|current|loading|hidden|visible|open|first|last/i;
const named = (name) => NAME.test(name) && !STATE.test(name);
const step = (el) => el.localName.replace(/[^a-z0-9-]/g, "")
  + (named(el.id) ? `#${el.id}` : "")
  + [...el.classList].filter(named).map((name) => `.${name}`).join("");
// The nearest part, within what Berilo keeps of a signature.
const bytes = (text) => new TextEncoder().encode(text).length;
const pathOf = (box) => {
  const steps = [];
  for (let el = box; el && el !== document.body && el !== document.documentElement; el = el.parentElement) {
    steps.unshift(step(el));
  }
  let path = steps.join(">");
  while (bytes(path) > 420) path = path.slice(16);
  return path;
};

// Every element at `path`, in document order.
const at = (path) => {
  const tag = /^[a-z0-9-]+/.exec(path.split(">").pop())?.[0] || "body";
  return [...document.querySelectorAll(tag)].filter((el) => pathOf(el) === path);
};
// Which of several alike, and of how many: one that goes changes the rest.
const nth = (mark, k, of) => (of > 1 ? `${mark}${k}/${of}` : "");

// The best control of each paginator, or each "load more", and one of each
// address; in document order, each with its signature.
const chosen = (found, kind) => {
  const best = new Map();
  for (const item of found) {
    const box = boxOf(item.el);
    const key = kind === "more" ? item.el : box;
    const held = best.get(key);
    if (!held || item.tier > held.tier) best.set(key, { ...item, box });
  }
  // A paginator inside another is one with it.
  if (kind !== "more") {
    for (const [box, item] of [...best]) {
      let outer = box.parentElement;
      while (outer && !(best.has(outer) && isPager(outer))) outer = outer.parentElement;
      if (!outer) continue;
      best.delete(box);
      if (item.tier > best.get(outer).tier) best.set(outer, { ...item, box: outer });
    }
  }
  const addresses = new Set();
  const out = [];
  for (const item of [...best.values()].sort((a, b) => b.tier - a.tier)) {
    const address = item.el.tagName === "A" && item.el.hasAttribute("href") && elsewhere(item.el) ? item.el.href : null;
    if (address && addresses.has(address)) continue;
    if (address) addresses.add(address);
    out.push(item);
  }
  out.sort((a, b) => (a.el.compareDocumentPosition(b.el) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
  for (const item of out) {
    const path = pathOf(item.box);
    const boxes = at(path);
    const mates = kind === "more" ? found.filter((other) => other.word === item.word && boxOf(other.el) === item.box) : [];
    item.sig = `${path}|${item.word ? `${kind}:${item.word}` : kind}${nth("~", boxes.indexOf(item.box), boxes.length)}`
      + nth("+", mates.findIndex((other) => other.el === item.el), mates.length);
  }
  return out;
};

// Whether the remembered box is there with no control this way at all.
const emptied = (sig, list) => {
  const boxes = at(sig.slice(0, sig.lastIndexOf("|")));
  const [, k, of] = /~(\d+)\/(\d+)/.exec(sig) || [null, 0, 1];
  const box = boxes.length === Number(of) && boxes[Number(k)];
  return Boolean(box) && !list.some((item) => item.box === box);
};

const turns = (way) => {
  const within = pagers();
  const inside = within.flatMap((pager) => [...pager.querySelectorAll('a, button, [role="button"]')])
    .filter((el) => usable(el) && !el.closest(CAROUSEL));
  // A button outside a pager is more likely a carousel's than the page's.
  let found = [
    ...[...document.querySelectorAll(`a[rel~="${way}"][href]`)].filter(usable).map((el) => ({ el, tier: 5 })),
    ...numbered(way, within).map((el) => ({ el, tier: 4 })),
    ...inside.filter((el) => el.classList.contains(way) || el.parentElement.classList.contains(way))
      .map((el) => ({ el, tier: 3 })),
    ...inside.map((el) => ({ el, tier: rank(el, way, true) })).filter((item) => item.tier),
  ];
  // The double arrow is a first or last page wherever a single one shows.
  if (found.some((item) => item.tier > 1)) found = found.filter((item) => item.tier > 1);
  if (!found.length) {
    found = [...document.querySelectorAll("a[href]")]
      .filter((el) => usable(el) && !el.closest(CAROUSEL) && elsewhere(el) && rank(el, way, false))
      .map((el) => ({ el, tier: 0 }));
  }
  return chosen(found, "pager");
};

// "load more" and its like, with a noun or two after it at most.
const MORE = /^((?:cargar|ver|mostrar) m[aá]s|m[aá]s resultados|(?:load|show|see) more|more results)(?: \p{L}+){0,3}$/u;
const SEE_MORE = /^(?:ver m[aá]s|see more)$/;

const moreWords = (el) => [...labels(el), (el.value || "").trim().toLowerCase()]
  .map((text) => text.replace(/[\s.…›»→↓⌄▾+]+$/g, ""))
  .find((text) => text.length <= 40 && MORE.test(text));

const mores = () => chosen([...document.querySelectorAll(CLICKABLE)].flatMap((el) => {
  const words = usable(el) && !el.closest(CAROUSEL) && moreWords(el);
  // "See more" that leads elsewhere is a link to another page, not more of this one.
  if (!words || (SEE_MORE.test(words) && el.tagName === "A" && el.hasAttribute("href") && elsewhere(el))) return [];
  return [{ el, tier: 1, word: MORE.exec(words)[1] }];
}), "more");

// A `<link>` of the head is followed only where no control shows.
const follow = (el) => {
  if (el.tagName !== "LINK") return el.click();
  if (/^https?:$/.test(new URL(el.href, location.href).protocol)) location.assign(el.href);
  else report("none");
};

// The question: a numbered frame over each control, the page not dimmed.
let asking = null;

const close = () => {
  if (!asking) return;
  removeEventListener("scroll", asking.place, true);
  removeEventListener("resize", asking.place);
  asking.host.remove();
  asking = null;
};

const pick = (at) => {
  const item = asking?.list[at];
  if (!item) return;
  close();
  if (!item.el.isConnected || !usable(item.el)) return report("closed");
  // Said first: following it may end this document.
  report(`picked ${item.sig}`);
  follow(item.el);
};

const framed = (number, { accent, ink }) => {
  const frame = document.createElement("div");
  frame.dataset.n = number;
  Object.assign(frame.style, {
    position: "fixed", boxSizing: "border-box", border: `2px solid ${accent}`,
    borderRadius: "8px", pointerEvents: "auto", cursor: "pointer",
  });
  const badge = document.createElement("div");
  badge.textContent = number;
  Object.assign(badge.style, {
    position: "absolute", left: "-10px", top: "-10px", minWidth: "20px", height: "20px",
    borderRadius: "10px", background: accent, color: ink, textAlign: "center",
    font: "700 12px/20px sans-serif",
  });
  frame.append(badge);
  return frame;
};

const ask = (list, colours) => {
  close();
  const host = document.createElement("div");
  // Through the object model: a page's style policy refuses the attribute.
  host.style.cssText = "all: initial; position: fixed; inset: 0; pointer-events: none; z-index: 2147483647";
  const root = host.attachShadow({ mode: "closed" });
  const frames = list.map((_, at) => framed(at + 1, colours));
  root.append(...frames);
  const place = () => list.forEach(({ el }, at) => {
    const box = el.getBoundingClientRect();
    Object.assign(frames[at].style, {
      display: box.width ? "block" : "none", left: `${box.left - 4}px`, top: `${box.top - 4}px`,
      width: `${box.width + 8}px`, height: `${box.height + 8}px`,
    });
  });
  addEventListener("scroll", place, true);
  addEventListener("resize", place);
  asking = { list, host, root, frames, place };
  document.documentElement.append(host);
  place();
  report(`ask ${list.length}`);
};

// Registered at the document's start, before the page's own: the person's
// click on a frame is Berilo's, and never the page's.
const pressed = (event) => {
  if (!asking || !event.isTrusted) return;
  if (event.target !== asking.host) {
    if (event.type !== "pointerdown") return;
    close();
    return report("closed");
  }
  event.preventDefault();
  event.stopImmediatePropagation();
  if (event.type !== "click") return;
  const at = asking.root.elementFromPoint(event.clientX, event.clientY)?.closest("[data-n]");
  if (at) pick(Number(at.dataset.n) - 1);
};
for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click", "auxclick", "dblclick"]) {
  addEventListener(type, pressed, true);
}

const go = ({ go: way, sig, accent, ink }) => {
  close();
  if (way !== "next" && way !== "prev" && way !== "more") return;
  const list = (way === "more" ? mores() : turns(way)).slice(0, MOST);
  const remembered = typeof sig === "string" && list.find((item) => item.sig === sig);
  const take = (item) => {
    if (way === "more") report("more");
    follow(item.el);
  };
  if (remembered) return take(remembered);
  if (typeof sig === "string") {
    // The remembered paginator is here with nothing this way: never another one.
    if (emptied(sig, list)) return report("none");
    report("lost");
    return list.length ? ask(list, { accent, ink }) : report("none");
  }
  if (list.length > 1) return ask(list, { accent, ink });
  if (list.length) return take(list[0]);
  const head = way !== "more" && document.querySelector(`link[rel~="${way}"][href]`);
  return head ? follow(head) : report("none");
};

hear((text) => {
  if (text === "cancel") return close();
  let word;
  try { word = JSON.parse(text); } catch { return; }
  if (Number.isInteger(word?.pick)) return pick(word.pick - 1);
  if (word) go(word);
});
addEventListener("pagehide", close);
// A page brought back whole does not run this again.
addEventListener("pageshow", (e) => {
  if (!e.isTrusted || !e.persisted) return;
  close();
  report("ready");
});
report("ready");
