// Berilo's page turner: on the person's `>` or `<` gesture it follows the page's own next or previous page, and says when it finds none. Runs in Berilo's world of the top page.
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

const best = (els, way, arrows) => {
  let weak = null;
  for (const el of els) {
    if (!usable(el) || el.closest(CAROUSEL)) continue;
    const at = rank(el, way, arrows);
    if (at === 2) return el;
    if (at === 1) weak = weak || el;
  }
  return weak;
};

// Outside a pager: a link that leads to another address.
const elsewhere = (link) => {
  const href = link.getAttribute("href");
  if (href.startsWith("#") || /^javascript:/i.test(href)) return false;
  return link.href.split("#")[0] !== location.href.split("#")[0];
};

const pagers = () => [...document.querySelectorAll('[class], [id], [aria-label]')].filter(isPager);

// The link beside the marked current page, by its number.
const numbered = (way, within) => {
  // What is marked for assistive technology first, then by a class.
  const marked = [...document.querySelectorAll('[aria-current="page"]'),
    ...[...document.querySelectorAll('[class*="pagina" i] .active, [class*="pagina" i] .current, [class*="pagina" i][class*="active" i]')]
      .filter((el) => !/in(?:ter)?active/i.test(el.getAttribute("class")))];
  for (const here of marked) {
    const at = Number(here.textContent.trim());
    if (!Number.isInteger(at) || at < 1 || !within.some((pager) => pager.contains(here))) continue;
    const want = String(way === "next" ? at + 1 : at - 1);
    // Out from the current page, as far as its outermost pager.
    for (let box = here.parentElement; box && box !== document.body; box = box.parentElement) {
      const found = [...box.querySelectorAll('a, button, [role="button"]')]
        .find((el) => el.textContent.trim() === want && usable(el) && !el.closest(CAROUSEL));
      if (found) return found;
      if (!within.some((pager) => pager !== box && pager.contains(box))) break;
    }
  }
  return null;
};

const find = (way) => {
  const marked = [...document.querySelectorAll(`a[rel~="${way}"][href]`)].find(usable);
  if (marked) return marked;
  const head = document.querySelector(`link[rel~="${way}"][href]`);
  if (head) return head;
  const within = pagers();
  const counted = numbered(way, within);
  if (counted) return counted;
  // A button outside a pager is more likely a carousel's than the page's.
  const inside = within.flatMap((pager) => [...pager.querySelectorAll('a, button, [role="button"]')]);
  const classed = inside.find((el) => usable(el) && !el.closest(CAROUSEL)
    && (el.classList.contains(way) || el.parentElement.classList.contains(way)));
  if (classed) return classed;
  return best(inside, way, true) || best([...document.querySelectorAll("a[href]")].filter(elsewhere), way, false);
};

hear((way) => {
  if (way !== "next" && way !== "prev") return;
  const found = find(way);
  if (!found) return report("none");
  if (found.tagName !== "LINK") return found.click();
  if (/^https?:$/.test(new URL(found.href, location.href).protocol)) location.assign(found.href);
  else report("none");
});
// A page brought back whole does not run this again.
addEventListener("pageshow", (e) => { if (e.isTrusted && e.persisted) report("ready"); });
report("ready");
