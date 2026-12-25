// Procedural cosmetic filters (adblock JSON: selector operators + action), run in the page's main world.
const runProcedural = (() => {
  const uncurry = Function.prototype.bind.bind(Function.prototype.call);
  const getter = (proto, name) => uncurry(Object.getOwnPropertyDescriptor(proto, name).get);
  const qsa = uncurry(Element.prototype.querySelectorAll);
  const docQsa = uncurry(Document.prototype.querySelectorAll);
  const closest = uncurry(Element.prototype.closest);
  const matchesSel = uncurry(Element.prototype.matches);
  const getAttrNames = uncurry(Element.prototype.getAttributeNames);
  const getAttr = uncurry(Element.prototype.getAttribute);
  const removeAttr = uncurry(Element.prototype.removeAttribute);
  const removeEl = uncurry(Element.prototype.remove);
  const classList = getter(Element.prototype, "classList");
  const classRemove = uncurry(DOMTokenList.prototype.remove);
  const classHas = uncurry(DOMTokenList.prototype.contains);
  const htmlStyle = getter(HTMLElement.prototype, "style");
  const svgStyle = getter(SVGElement.prototype, "style");
  // SVG elements have their own `style`; an element with none is skipped.
  const styleOf = (el) => { try { return htmlStyle(el); } catch { try { return svgStyle(el); } catch { return null; } } };
  const setProp = uncurry(CSSStyleDeclaration.prototype.setProperty);
  const getProp = uncurry(CSSStyleDeclaration.prototype.getPropertyValue);
  const getPrio = uncurry(CSSStyleDeclaration.prototype.getPropertyPriority);
  const text = getter(Node.prototype, "textContent");
  const parentOf = getter(Node.prototype, "parentElement");
  const evaluate = uncurry(Document.prototype.evaluate);
  const snapLen = getter(XPathResult.prototype, "snapshotLength");
  const snapItem = uncurry(XPathResult.prototype.snapshotItem);
  const gcs = window.getComputedStyle.bind(window);
  const parse = JSON.parse.bind(JSON);
  const later = window.setTimeout.bind(window);
  const Re = RegExp, SetC = Set, Arr = Array;
  const MAX_FILTERS = 2000, MAX_BYTES = 4096, MAX_NODES = 5000;
  const BAD_STYLE = /url\(|image-set\(|@import|expression|\\/i;

  // `/re/flags` is a regex; anything else is text (substring, or whole-string glob when `whole`).
  const pattern = (arg, whole) => {
    const m = /^\/(.+)\/([a-z]*)$/.exec(arg);
    if (m) { const re = new Re(m[1], m[2].replace(/[gy]/g, "")); return (s) => re.test(s); }
    if (!whole) return (s) => s.includes(arg);
    const re = new Re("^" + arg.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$");
    return (s) => re.test(s);
  };
  const unquote = (s) => {
    s = s.trim();
    return s.length > 1 && (s[0] === '"' || s[0] === "'") && s[s.length - 1] === s[0] ? s.slice(1, -1) : s;
  };
  // `"name"="value"`, `name=value` or just `name`; either side may be a regex.
  const attrTest = (arg) => {
    const m = /^\s*("[^"]*"|'[^']*'|[^=]*?)\s*(?:=\s*(.*))?$/.exec(arg);
    if (!m) return () => false;
    const name = pattern(unquote(m[1]), true);
    const value = m[2] === undefined ? null : pattern(unquote(m[2]), true);
    return (el) => getAttrNames(el).some((n) => name(n) && (value === null || value(getAttr(el, n) || "")));
  };
  const cssTest = (arg, pseudo) => {
    const i = arg.indexOf(":");
    if (i < 1) return () => false;
    const prop = arg.slice(0, i).trim();
    const value = pattern(unquote(arg.slice(i + 1)), true);
    return (el) => value(getProp(gcs(el, pseudo), prop));
  };
  const unique = (list) => Arr.from(new SetC(list)).slice(0, MAX_NODES);
  const within = (set, sel) => unique(set.flatMap((el) => Arr.from(qsa(el, ":scope" + sel))));

  const select = (ops) => {
    let set = null;
    for (const { type, arg } of ops) {
      if (typeof type !== "string" || typeof arg !== "string") throw 0;
      if (type === "css-selector") {
        set = set === null ? unique(docQsa(document, arg)) : within(set, arg);
        continue;
      }
      if (set === null) set = unique(docQsa(document, "*"));
      if (type === "has-text") { const t = pattern(arg, false); set = set.filter((el) => t(text(el) || "")); }
      else if (type === "matches-attr") set = set.filter(attrTest(arg));
      else if (type === "matches-css") set = set.filter(cssTest(arg, null));
      else if (type === "matches-css-before") set = set.filter(cssTest(arg, "::before"));
      else if (type === "matches-css-after") set = set.filter(cssTest(arg, "::after"));
      else if (type === "matches-path") { if (!pattern(arg, true)(location.pathname + location.search)) set = []; }
      else if (type === "min-text-length") { const n = Number(arg); set = set.filter((el) => (text(el) || "").length >= n); }
      else if (type === "upward") {
        const n = /^\d+$/.test(arg) ? Number(arg) : 0;
        if (n > 255) throw 0;
        set = unique(set.map((el) => {
          if (!n) { const p = parentOf(el); return p ? closest(p, arg) : null; }
          let p = el;
          for (let i = 0; i < n && p; i++) p = parentOf(p);
          return p;
        }).filter(Boolean));
      } else if (type === "xpath") {
        const out = [];
        for (const el of set) {
          const r = evaluate(document, arg, el, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
          for (let i = 0, n = snapLen(r); i < n && out.length < MAX_NODES; i++) {
            const node = snapItem(r, i);
            if (node && node.nodeType === 1) out.push(node);
          }
        }
        set = unique(out);
      } else throw 0;
    }
    return set || [];
  };

  const styled = (el, name, value) => {
    const st = styleOf(el);
    if (st && (getProp(st, name) !== value || getPrio(st, name) !== "important")) setProp(st, name, value, "important");
  };
  const act = (action) => {
    if (!action) return (el) => styled(el, "display", "none");
    const { type, arg } = action;
    if (type === "remove") return removeEl;
    if (type === "remove-attr") return (el) => removeAttr(el, arg);
    // Only a class that is there: a removal would wake the observer again.
    if (type === "remove-class") return (el) => { const l = classList(el); if (classHas(l, arg)) classRemove(l, arg); };
    if (type === "style" && typeof arg === "string" && !BAD_STYLE.test(arg)) {
      const decls = arg.split(";").map((d) => d.split(/:(.*)/s)).filter((d) => d.length > 1 && d[0].trim());
      return (el) => decls.forEach((d) => styled(el, d[0].trim(), d[1].trim()));
    }
    throw 0;
  };
  const apply = (filter) => {
    const f = parse(filter);
    if (!Arr.isArray(f.selector)) return;
    const run = act(f.action);
    for (const el of select(f.selector)) {
      if (el !== document.documentElement && el !== document.body && el !== document.head) run(el);
    }
  };

  let filters = [], observer = null, queued = false, last = 0;
  const runAll = () => {
    queued = false;
    last = Date.now();
    for (const f of filters) { try { apply(f); } catch (e) {} }
  };
  const schedule = () => {
    if (queued) return;
    queued = true;
    later(runAll, Math.max(0, 100 - (Date.now() - last)));
  };
  return (list) => {
    filters = Arr.isArray(list)
      ? list.filter((f) => typeof f === "string" && f.length <= MAX_BYTES).slice(0, MAX_FILTERS)
      : [];
    if (filters.length === 0) return;
    const start = () => {
      schedule();
      if (!observer) {
        observer = new MutationObserver(schedule);
        observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true });
      }
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start, { once: true });
    else start();
  };
})();
