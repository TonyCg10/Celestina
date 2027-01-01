// Berilo's image zoom (house package): an image held under the pointer for
// 300 ms opens large beside it, without a click, never past its own pixels.
// Then a sharper original is looked for: the page's own names for it, the
// linked page, and what Berilo answers to `berilo-zoom-find`. Berilo keeps the
// size: the viewer says when it is up (`berilo-viewer`), again every BEAT
// while it is, and is told the size (`berilo-viewer-size`).
(() => {
  "use strict";
  const DELAY = 300;
  // Berilo forgets a viewer that is quiet for two seconds.
  const BEAT = 500;
  // Each `ask` is a bridge message, and a flood of them mutes the page's bridge.
  const ASK_EVERY = 500;
  const IMAGE = /\.(avif|gif|jpe?g|png|webp)(\?.*)?$/i;
  const PLAIN = ["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"];
  const MIN_SIDE = 32;
  const URL_BYTES = 4096;
  const PAGE_BYTES = 2 * 1024 * 1024;
  const PAGE_TIMEOUT = 5000;
  // Berilo acts only within 2 s of pointer motion; a slower page waits for the next rest.
  const PAGE_WAIT = 1200;
  // Berilo drops a search it may not act on without a word. One that holds a
  // name of the page's own is answered within 3 s, give or take its timer.
  const FOUND_WAIT = 4000;
  // A candidate that never answers must not hold back the next one.
  const PROBE_TIMEOUT = 8000;
  const KINDS = ["link", "srcset", "linked-page", "rewrite", "rules"];
  const FORMATS = /^image\/(avif|gif|jpeg|png|webp|svg\+xml)\b/i;
  let timer = 0;
  let shown = null;
  // Percent of the window the picture fills; Berilo answers it.
  let size = 50;
  let open = false;
  let beat = 0;
  let lastAsk = -ASK_EVERY;
  let pointer = { x: 0, y: 0 };
  // Both off until Berilo answers: nothing is searched or fetched by default.
  let originals = false;
  let linkedPage = false;
  let token = 0;
  // The picture now up and its search; a late answer finds another here.
  let current = null;
  const pages = new Map();

  const say = (state) => document.dispatchEvent(new CustomEvent("berilo-viewer", { detail: state }));
  const send = (name, data) => document.dispatchEvent(new CustomEvent(name, { detail: JSON.stringify(data) }));
  // The page can send these events too: anything but a small object is nothing.
  const read = (e) => {
    if (typeof e.detail !== "string" || e.detail.length > 65536) return {};
    try { return JSON.parse(e.detail) || {}; } catch { return {}; }
  };

  // Whether + and \u2212 may belong to something that types; Berilo is then
  // not told the viewer is open, so it leaves the keys alone. A frame inside
  // this one, or a focus elsewhere in the page, cannot be looked into.
  const typing = () => {
    if (window !== window.top && !document.hasFocus()) return true;
    let el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    if (!el) return false;
    return document.designMode === "on" || el.isContentEditable
      || ["TEXTAREA", "SELECT", "IFRAME", "FRAME"].includes(el.tagName)
      || (el.tagName === "INPUT" && !PLAIN.includes(el.type));
  };
  const sync = () => {
    const now = !!shown && !typing();
    if (shown) shown.lastChild.style.visibility = now ? "visible" : "hidden";
    if (now === open) return;
    open = now;
    clearInterval(beat);
    if (now) beat = setInterval(still, BEAT);
    say(now ? "open" : "closed");
  };

  // The page may have thrown the picture away with the rest of its body.
  const still = () => {
    if (shown && !shown.isConnected) hide(); else sync();
    if (open) say("open");
  };

  // `url` made absolute, when it is an http(s) address Berilo will take.
  const web = (url, base) => {
    if (typeof url !== "string" || !url) return "";
    try {
      const u = new URL(url, base);
      if (u.protocol !== "http:" && u.protocol !== "https:") return "";
      return new TextEncoder().encode(u.href).length <= URL_BYTES ? u.href : "";
    } catch { return ""; }
  };

  // The largest entry of the image's `srcset` and of its `<picture>`.
  const largest = (img) => {
    const parent = img.parentElement;
    const sources = parent && parent.tagName === "PICTURE" ? Array.from(parent.querySelectorAll("source")) : [];
    const width = img.getBoundingClientRect().width || img.naturalWidth;
    let best = "", most = 0, seen = 0;
    for (const el of sources.concat(img)) {
      const type = el.getAttribute("type");
      if (type && !FORMATS.test(type)) continue;
      const text = el.getAttribute("srcset") || "";
      // A URL may hold commas, so the list cannot simply be split on them.
      const head = /[\s,]*(\S+)/y, rest = /[^,]*/y;
      let at = 0, m;
      while (seen++ < 64 && (head.lastIndex = at, m = head.exec(text))) {
        at = head.lastIndex;
        let end = m[1].length, descriptor = "";
        if (m[1].endsWith(",")) {
          while (m[1][end - 1] === ",") end--;
        } else {
          rest.lastIndex = at;
          descriptor = rest.exec(text)[0].trim();
          at = rest.lastIndex;
        }
        const n = parseFloat(descriptor) || 1;
        const pixels = descriptor.endsWith("w") ? n : n * width;
        const url = web(m[1].slice(0, end), img.baseURI);
        if (url && pixels > most) { best = url; most = pixels; }
      }
    }
    return best;
  };

  // What to show at once for `img`, and the link when it names an image.
  const look = (img) => {
    const a = img.closest("a[href]");
    const href = a ? web(a.href, img.baseURI) : "";
    const link = IMAGE.test(href) ? href : "";
    const src = img.currentSrc || img.src;
    const r = img.getBoundingClientRect();
    const own = /^https?:/i.test(src) && r.width >= MIN_SIDE && r.height >= MIN_SIDE;
    return { src: own ? src : link, own, href, link };
  };

  const ENTITY = /&(?:#(\d{1,7})|#x([\da-f]{1,6})|(amp|quot|apos|lt|gt));/gi;
  const NAMES = { amp: "&", quot: '"', apos: "'", lt: "<", gt: ">" };
  const decode = (text) => text.replace(ENTITY, (all, dec, hex, name) => {
    if (name) return NAMES[name.toLowerCase()];
    const code = dec ? parseInt(dec, 10) : parseInt(hex, 16);
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : all;
  });

  // The attributes of the tag whose name ends at `at`, and where they end.
  const TAG_MAX = 16384;
  const attributes = (text, at) => {
    const tag = text.slice(at, at + TAG_MAX);
    const one = /[\s/]*([^\s/>=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+)))?/y;
    const found = new Map();
    let end = 0, m;
    while ((m = one.exec(tag))) {
      end = one.lastIndex;
      const name = m[1].toLowerCase();
      if (!found.has(name)) found.set(name, decode(m[2] ?? m[3] ?? m[4] ?? ""));
    }
    return { found, end: at + end };
  };

  // The `og:image` and `image_src` addresses in a page's HTML, in order, at
  // most four. Read from the text: a parser is a Trusted Types sink, which
  // throws on the pages that demand them. Every step goes on from where the
  // last one ended, so hostile text costs no more than its length.
  const pictures = (text) => {
    const next = /<!--|<(meta|link|script|style|title|textarea|template)(?=[\s/>])/gi;
    const urls = [];
    let m;
    while (urls.length < 4 && (m = next.exec(text))) {
      const name = (m[1] || "").toLowerCase();
      if (!name) {
        const end = text.indexOf("-->", m.index + 2);
        if (end < 0) break;
        next.lastIndex = end + 3;
      } else if (name === "meta" || name === "link") {
        const { found, end } = attributes(text, next.lastIndex);
        next.lastIndex = end;
        if (name === "meta" && found.get("property") === "og:image") urls.push(found.get("content"));
        if (name === "link" && (found.get("rel") || "").toLowerCase() === "image_src") urls.push(found.get("href"));
      } else {
        // What these hold is no part of the page's own head.
        const close = new RegExp(`</${name}`, "gi");
        close.lastIndex = next.lastIndex;
        if (!close.exec(text)) break;
        next.lastIndex = close.lastIndex;
      }
    }
    return urls;
  };

  // The pictures the linked page names for itself; same origin only.
  const fetchPage = async (href) => {
    const stop = new AbortController();
    const deadline = setTimeout(() => stop.abort(), PAGE_TIMEOUT);
    try {
      // No cookies: a resting pointer must not act in the person's session (`/logout`, `/cart/add`).
      const res = await fetch(href, { method: "GET", mode: "same-origin", credentials: "omit", signal: stop.signal });
      if (!res.ok || !/html/i.test(res.headers.get("content-type") || "")) return [];
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let text = "", got = 0;
      while (got < PAGE_BYTES) {
        const { done, value } = await reader.read();
        if (done) break;
        text += decoder.decode(value.subarray(0, PAGE_BYTES - got), { stream: true });
        got += value.length;
      }
      reader.cancel().catch(() => {});
      return pictures(text).map((url) => web(url, res.url || href)).filter(Boolean);
    } catch {
      return [];
    } finally {
      clearTimeout(deadline);
    }
  };

  const linked = (seen) => {
    const here = (url) => url.split("#")[0];
    if (!linkedPage || seen.link || !seen.href || new URL(seen.href).origin !== location.origin
      || here(seen.href) === here(location.href)) return Promise.resolve([]);
    const key = here(seen.href);
    if (!pages.has(key)) {
      if (pages.size >= 64) pages.delete(pages.keys().next().value);
      pages.set(key, fetchPage(key));
    }
    return pages.get(key);
  };

  const load = (url) => new Promise((done) => {
    const img = new Image();
    const deadline = setTimeout(() => done(null), PROBE_TIMEOUT);
    img.onload = () => { clearTimeout(deadline); done(img); };
    img.onerror = () => { clearTimeout(deadline); done(null); };
    img.referrerPolicy = "same-origin";
    img.alt = "";
    img.src = url;
  });

  const dress = (img) => Object.assign(img.style, {
    display: "block", borderRadius: "12px",
    boxShadow: "0 12px 40px rgba(0,0,0,.45)", background: "#101115",
  });

  // The first candidate that is larger in both sides replaces the picture,
  // once in a session: a later list finds it done.
  const upgrade = async (session, candidates) => {
    for (const { url, kind } of candidates) {
      if (current !== session || session.done) return;
      if (session.tried.has(url)) continue;
      session.tried.add(url);
      const img = await load(url);
      if (current !== session) return;
      if (!img) continue;
      const w = img.naturalWidth, h = img.naturalHeight;
      if (!(w > session.width && h > session.height)) continue;
      // The page names its link and `srcset` for this image; the rest are guesses.
      const named = kind === "link" || kind === "srcset";
      if (!named && !(Math.abs(w * session.height / (h * session.width) - 1) <= 0.02)) continue;
      session.done = true;
      dress(img);
      shown.replaceChild(img, shown.firstChild);
      resize();
      if (session.sent) send("berilo-zoom-used", { token: session.token, kind });
      return;
    }
  };
  // One list at a time, so that two never both replace the picture.
  const queue = (session, candidates) => {
    session.work = session.work.then(() => upgrade(session, candidates));
  };

  // The real pixels of the picture on show. The page's own element gives other
  // numbers when a `srcset` is scaled; the viewer's has none.
  const measure = (img) => new Promise((done) => {
    const size = () => done([img.naturalWidth, img.naturalHeight]);
    if (img.complete && img.naturalWidth) return size();
    img.addEventListener("load", size, { once: true });
    img.addEventListener("error", () => done([0, 0]), { once: true });
  });

  const search = async (session, img, seen) => {
    const link = seen.link ? [{ url: seen.link, kind: "link" }] : [];
    const src = web(seen.src, img.baseURI);
    const wide = originals && seen.own && !!src;
    // The page is read while the picture loads: both count in the 2 s of PAGE_WAIT.
    let wait = 0;
    const reading = wide ? Promise.race([
      linked(seen),
      new Promise((done) => { wait = setTimeout(done, PAGE_WAIT, []); }),
    ]) : [];
    [session.width, session.height] = await measure(shown.firstChild);
    if (current !== session) return clearTimeout(wait);
    if (!wide) return queue(session, link.filter((c) => c.url !== seen.src));
    const set = largest(img);
    session.named = link.concat(set ? [{ url: set, kind: "srcset" }] : []).filter((c) => c.url !== src);
    // A picture that does not load has no size to ask with.
    if (!session.width || !session.height) {
      clearTimeout(wait);
      return queue(session, session.named);
    }
    const page = await reading;
    clearTimeout(wait);
    if (current !== session) return;
    session.sent = true;
    const own = (kind) => session.named.filter((c) => c.kind === kind).map((c) => c.url);
    send("berilo-zoom-find", {
      token: session.token, shown: src, width: session.width, height: session.height,
      link: own("link")[0] || "", named: own("srcset"), page,
    });
    setTimeout(() => { if (!session.answered) queue(session, session.named); }, FOUND_WAIT);
  };

  const place = () => {
    if (!shown) return;
    const pad = 16;
    const w = shown.offsetWidth, h = shown.offsetHeight;
    let x = pointer.x + pad, y = pointer.y + pad;
    if (x + w > innerWidth) x = Math.max(pad, pointer.x - w - pad);
    if (y + h > innerHeight) y = Math.max(pad, innerHeight - h - pad);
    shown.style.left = x + "px";
    shown.style.top = y + "px";
  };

  const hide = () => {
    clearTimeout(timer);
    if (shown) { shown.remove(); shown = null; }
    // While the keys were the page's, Berilo never heard of this viewer; it
    // still has to hear that nobody waits for the search.
    if (current && current.sent && !current.answered && !open) say("closed");
    current = null;
    sync();
  };

  const resize = () => {
    if (!shown) return;
    const img = shown.firstChild;
    const nw = img.naturalWidth, nh = img.naturalHeight;
    // Never past its own pixels; until it loads, only capped.
    const k = nw && nh ? Math.min(innerWidth * size / 100 / nw, innerHeight * size / 100 / nh, 1) : 0;
    Object.assign(img.style, k
      ? { width: Math.round(nw * k) + "px", height: Math.round(nh * k) + "px", maxWidth: "", maxHeight: "" }
      : { maxWidth: size + "vw", maxHeight: size + "vh" });
    shown.lastChild.textContent = (k === 1 ? "tama\u00f1o real" : size + " %") + " \u00b7 + / \u2212";
    place();
  };

  const show = (src) => {
    hide();
    const img = document.createElement("img");
    img.src = src;
    img.alt = "";
    img.referrerPolicy = "same-origin";
    dress(img);
    const badge = document.createElement("div");
    Object.assign(badge.style, {
      width: "max-content", margin: "8px auto 0", padding: "6px 12px", borderRadius: "999px",
      font: "600 13px/1.2 sans-serif", color: "#fff", background: "rgba(16,17,21,.85)",
    });
    const box = document.createElement("div");
    Object.assign(box.style, {
      position: "fixed", zIndex: "2147483647", pointerEvents: "none", width: "max-content",
    });
    box.append(img, badge);
    document.documentElement.appendChild(box);
    shown = box;
    img.addEventListener("load", resize, { once: true });
    resize();
    sync();
  };

  document.addEventListener("pointerover", (e) => {
    const img = e.target instanceof HTMLImageElement ? e.target : null;
    if (!img) return;
    clearTimeout(timer);
    // Size and settings are asked now, so the answers are here when the viewer opens.
    const now = performance.now();
    if (now - lastAsk >= ASK_EVERY && look(img).src) {
      lastAsk = now;
      say("ask");
    }
    // A pointer the page made up shows a picture but searches nothing.
    const real = e.isTrusted;
    timer = setTimeout(() => {
      const seen = look(img);
      if (!seen.src) return;
      show(seen.src);
      token = (token + 1) >>> 0;
      current = {
        token, width: 0, height: 0, named: [], tried: new Set(),
        sent: false, answered: false, done: false, work: Promise.resolve(),
      };
      if (real) search(current, img, seen);
    }, DELAY);
  }, true);
  document.addEventListener("pointerout", (e) => {
    if (e.target instanceof HTMLImageElement) hide();
  }, true);
  document.addEventListener("pointermove", (e) => { pointer = { x: e.clientX, y: e.clientY }; place(); }, { passive: true, capture: true });
  document.addEventListener("berilo-viewer-size", (e) => {
    const asked = Number(e.detail);
    if (!(asked >= 20 && asked <= 90)) return;
    size = asked;
    resize();
  });
  document.addEventListener("berilo-zoom-settings", (e) => {
    const asked = read(e);
    originals = asked.originals === true;
    linkedPage = asked.linked_page === true;
  });
  document.addEventListener("berilo-zoom-found", (e) => {
    const session = current;
    const found = read(e);
    if (!session || !session.sent || session.answered || found.token !== session.token
      || !Array.isArray(found.urls)) return;
    session.answered = true;
    const candidates = found.urls.slice(0, 8)
      .map((c) => ({ url: web(c && c.url, document.baseURI), kind: c && c.kind }))
      .filter((c) => c.url && KINDS.includes(c.kind));
    // Berilo answers https only; what the page itself names is tried after.
    queue(session, candidates.concat(session.named));
  });
  document.addEventListener("focusin", sync, true);
  document.addEventListener("focusout", () => setTimeout(sync, 0), true);
  addEventListener("pagehide", hide);
  addEventListener("scroll", hide, { passive: true, capture: true });
  addEventListener("keydown", (e) => { if (e.key === "Escape") hide(); }, true);
})();
