// Berilo's image zoom (house package): an image held under the pointer for
// 300 ms opens large beside it, without a click, never past its own pixels. A
// video shown small opens too, muted and looping, and takes the video keys
// (`berilo-video-target`); a GIF or a video is copied as its address.
// Pinned (`F`), it stays and shows its buttons; `C` copies and `G` saves: the
// keys are Berilo's (`berilo-viewer-do`, `berilo-viewer-done`), which is told
// what is on show (`berilo-viewer-source`) and gives the words.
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
  const TYPES_ROLE = /^(textbox|searchbox|combobox|spinbutton)$/;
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
  // Berilo's product words; until they come a label stays empty.
  let words = {};
  let pinned = false;
  // The page's element the viewer is of, and a video's own address.
  let source = null;
  let address = "";
  // What came of a copy or a save, in place of the badge for a while.
  let note = "";
  let noteTimer = 0;
  // Berilo's pause: said after its settings, which end it.
  let paused = false;
  // The spinner shown in the picture's place, until the larger one is here.
  let waiting = null;
  // Past the read of the page and Berilo's longest answer.
  const HOLD_MAX = 7500;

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
      || (el.tagName === "INPUT" && !PLAIN.includes(el.type))
      || TYPES_ROLE.test((el.getAttribute && el.getAttribute("role")) || "")
      // A custom element that keeps its focus to itself (a closed shadow root)
      // may hold a field.
      || (el.localName.includes("-") && !el.shadowRoot && !el.querySelector("video"));
  };
  const moving = () => shown.firstChild.tagName === "VIDEO";
  const onShow = () => moving() ? address : shown.firstChild.currentSrc || shown.firstChild.src || "";
  const media = () => moving() ? "video" : /\.gif([?#]|$)/i.test(onShow()) ? "gif" : "image";
  const pieces = () => onShow().startsWith("blob:");
  // The address, or its scheme alone when Berilo cannot take it.
  const tell = () => {
    if (!open || !shown) return;
    const url = onShow();
    send("berilo-viewer-source", { url: web(url) || url.slice(0, url.indexOf(":") + 1), media: media() });
  };

  const sync = () => {
    const now = !!shown && !typing();
    // The badge and the buttons: Berilo hears of neither while one types.
    if (shown) for (const el of [shown.children[1], shown.lastChild]) el.style.visibility = now || (waiting && el === shown.lastChild) ? "visible" : "hidden";
    if (now === open) return;
    open = now;
    clearInterval(beat);
    if (now) beat = setInterval(still, BEAT);
    say(now ? "open" : "closed");
    tell();
  };

  // The page may have thrown the picture away with the rest of its body.
  const still = () => {
    if (shown && !shown.isConnected) hide(); else sync();
    if (open) { say("open"); tell(); }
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

  // Its own pixels, once they are known.
  const natural = (el) => [el.naturalWidth || el.videoWidth || 0, el.naturalHeight || el.videoHeight || 0];
  const fit = (w, h) => Math.min(innerWidth * size / 100 / w, innerHeight * size / 100 / h, 1);

  // A video opens only when the viewer would show it clearly larger than the
  // page does: the page's main player is left alone.
  const lookVideo = (video) => {
    const src = video.currentSrc || video.src;
    const r = video.getBoundingClientRect();
    const w = video.videoWidth, h = video.videoHeight;
    const small = w && h && r.width >= MIN_SIDE && r.height >= MIN_SIDE && w * fit(w, h) > r.width * 1.2;
    return { src: small && /^(https?|blob):/i.test(src) ? src : "" };
  };

  const player = (src, of) => {
    const video = document.createElement("video");
    video.muted = true;
    video.loop = true;
    video.playsInline = true;
    video.preload = "auto";
    video.autoplay = !matchMedia("(prefers-reduced-motion: reduce)").matches;
    // A video in pieces plays only in its own element: the viewer mirrors it.
    if (src.startsWith("blob:")) {
      try { video.srcObject = of.captureStream(); } catch { return null; }
    } else {
      video.src = src;
    }
    video.addEventListener("loadedmetadata", () => resize(), { once: true });
    video.addEventListener("error", () => { if (shown && shown.firstChild === video) hide(); }, { once: true });
    for (const type of ["ratechange", "play", "pause"]) video.addEventListener(type, () => label());
    return video;
  };

  const drop = (el) => {
    if (el.tagName !== "VIDEO") return;
    el.pause();
    if (el.srcObject) for (const track of el.srcObject.getTracks()) track.stop();
    el.srcObject = null;
    el.removeAttribute("src");
    el.load();
  };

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
      session.original = [w, h];
      dress(img);
      shown.replaceChild(img, shown.firstChild);
      reveal();
      resize();
      tell();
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

  // A small picture is not shown first: a spinner waits in the badge.
  const spin = () => {
    const spinner = document.createElement("div");
    spinner.setAttribute("role", "img");
    spinner.setAttribute("aria-label", word("searching"));
    Object.assign(spinner.style, {
      width: "14px", height: "14px", borderRadius: "50%", boxSizing: "border-box",
      border: "2px solid rgba(255,255,255,.3)", borderTopColor: "#fff",
    });
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
      spinner.animate({ rotate: ["0deg", "360deg"] }, { duration: 800, iterations: Infinity });
    }
    return spinner;
  };
  const hold = () => {
    const box = shown;
    waiting = { spinner: spin(), deadline: setTimeout(() => { if (shown === box) reveal(); }, HOLD_MAX) };
    box.firstChild.style.display = "none";
    label();
    place();
  };
  const reveal = () => {
    if (!waiting) return;
    clearTimeout(waiting.deadline);
    waiting = null;
    if (!shown) return;
    shown.firstChild.style.display = "block";
    resize();
    sync();
    if (typing()) shown.lastChild.style.visibility = "hidden";
  };
  // Once what is queued has had its turn.
  const settle = (session) => session.work.then(() => { if (current === session) reveal(); });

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
    [session.width, session.height] = await measure(shown.querySelector("img"));
    if (current !== session) return clearTimeout(wait);
    // One that already fills the size asked for is shown while the search goes.
    if (session.width && fit(session.width, session.height) < 1) reveal();
    if (!wide) {
      queue(session, link.filter((c) => c.url !== seen.src));
      return settle(session);
    }
    const set = largest(img);
    session.named = link.concat(set ? [{ url: set, kind: "srcset" }] : []).filter((c) => c.url !== src);
    // A picture that does not load has no size to ask with.
    if (!session.width || !session.height) {
      clearTimeout(wait);
      queue(session, session.named);
      return settle(session);
    }
    const page = await reading;
    clearTimeout(wait);
    if (current !== session) return;
    session.sent = true;
    session.searching = true;
    label();
    const own = (kind) => session.named.filter((c) => c.kind === kind).map((c) => c.url);
    send("berilo-zoom-find", {
      token: session.token, shown: src, width: session.width, height: session.height,
      link: own("link")[0] || "", named: own("srcset"), page,
    });
    setTimeout(() => {
      if (session.answered) return;
      session.searching = false;
      label();
      queue(session, session.named);
      // With no name to try, the small one stays hidden for a late answer.
      if (session.named.length) settle(session);
    }, FOUND_WAIT);
  };

  const place = () => {
    if (!shown) return;
    const pad = 16;
    const w = shown.offsetWidth, h = shown.offsetHeight;
    let x = pointer.x + pad, y = pointer.y + pad;
    // Pinned, it stays where it is and only comes back inside the window.
    if (pinned) {
      x = Math.max(pad, Math.min(parseFloat(shown.style.left) || pad, innerWidth - w - pad));
      y = Math.max(pad, Math.min(parseFloat(shown.style.top) || pad, innerHeight - h - pad));
    } else {
      if (x + w > innerWidth) x = Math.max(pad, pointer.x - w - pad);
      if (y + h > innerHeight) y = Math.max(pad, innerHeight - h - pad);
    }
    shown.style.left = x + "px";
    shown.style.top = y + "px";
  };

  const hide = () => {
    clearTimeout(timer);
    reveal();
    if (shown) {
      drop(shown.firstChild);
      document.dispatchEvent(new CustomEvent("berilo-video-untarget"));
      shown.remove();
      shown = null;
    }
    address = "";
    pinned = false;
    source = null;
    note = "";
    clearTimeout(noteTimer);
    // While the keys were the page's, Berilo never heard of this viewer; it
    // still has to hear that nobody waits for the search.
    if (current && current.sent && !current.answered && !open) say("closed");
    current = null;
    sync();
  };

  const resize = () => {
    if (!shown) return;
    const img = shown.firstChild;
    const [nw, nh] = natural(img);
    // Never past its own pixels; until it loads, only capped.
    const k = nw && nh ? fit(nw, nh) : 0;
    Object.assign(img.style, k
      ? { width: Math.round(nw * k) + "px", height: Math.round(nh * k) + "px", maxWidth: "", maxHeight: "" }
      : { maxWidth: size + "vw", maxHeight: size + "vh" });
    label();
    place();
  };

  const word = (name) => (typeof words[name] === "string" ? words[name] : "");
  const text = () => {
    if (note) return note;
    const img = shown.firstChild;
    if (moving()) {
      return pieces() ? word("parts") : String(img.playbackRate).replace(".", ",") + "\u00d7 \u00b7 " + word("muted");
    }
    if (pinned) return word("pinned");
    if (media() === "gif") {
      return "GIF \u00b7 G " + word("key_save") + " \u00b7 C " + word("key_copy_address");
    }
    const [nw] = natural(img);
    const sizing = nw && img.offsetWidth >= nw && word("natural") ? word("natural") : size + " %";
    if (current && current.searching && !current.done) return word("searching") + " \u00b7 " + sizing;
    if (current && current.original) {
      return word("original") + " " + current.original.join(" \u00d7 ")
        + " \u00b7 C " + word("key_copy") + " \u00b7 G " + word("key_save");
    }
    return sizing + " \u00b7 + / \u2212";
  };
  const label = () => {
    if (!shown) return;
    if (waiting) {
      // Nothing else is up: it shows while one types too.
      shown.lastChild.style.visibility = "visible";
      return shown.lastChild.replaceChildren(waiting.spinner);
    }
    shown.lastChild.textContent = text();
    const [pause, copy, save, unpin] = shown.children[1].children;
    const kind = media();
    pause.style.display = kind === "video" ? "" : "none";
    pause.textContent = word(shown.firstChild.paused ? "play" : "pause");
    copy.textContent = word(kind === "image" ? "copy" : "copy_address");
    save.textContent = word(kind === "image" ? "save_original" : "save");
    // The badge says why.
    save.disabled = kind === "video" && pieces();
    save.style.opacity = save.disabled ? ".5" : "1";
    save.style.cursor = save.disabled ? "default" : "pointer";
    unpin.textContent = word("unpin");
  };

  const pointed = () => {
    if (!source || !source.isConnected) return false;
    const r = source.getBoundingClientRect();
    return pointer.x >= r.left && pointer.x < r.right && pointer.y >= r.top && pointer.y < r.bottom;
  };
  const pin = (on) => {
    if (!shown || on === pinned) return;
    pinned = on;
    shown.children[1].style.display = on ? "flex" : "none";
    label();
    if (!on && !pointed()) hide(); else place();
  };

  // The pinned viewer's buttons. A press keeps the focus where it was, and
  // the page hears none of it.
  const buttons = () => {
    const bar = document.createElement("div");
    Object.assign(bar.style, {
      display: "none", gap: "8px", justifyContent: "center", width: "max-content",
      margin: "8px auto 0", pointerEvents: "auto",
    });
    for (const act of ["pause", "copy", "save", "unpin"]) {
      const b = document.createElement("button");
      b.type = "button";
      Object.assign(b.style, {
        padding: "8px 14px", border: "0", borderRadius: "999px", cursor: "pointer",
        font: "600 13px/1.2 sans-serif", color: "#fff", background: "rgba(16,17,21,.85)",
      });
      b.addEventListener("click", (e) => {
        if (!e.isTrusted) return;
        if (act === "unpin") return pin(false);
        if (act === "pause") {
          const video = shown && shown.firstChild;
          if (video) video.paused ? video.play().catch(() => {}) : video.pause();
          return;
        }
        document.dispatchEvent(new CustomEvent("berilo-viewer-act", { detail: act }));
      });
      bar.append(b);
    }
    for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"]) {
      bar.addEventListener(type, (e) => {
        e.stopPropagation();
        if (type === "mousedown") e.preventDefault();
      });
    }
    return bar;
  };

  const show = (src, of) => {
    hide();
    const video = of instanceof HTMLVideoElement;
    const img = video ? player(src, of) : document.createElement("img");
    if (!img) return;
    source = of;
    if (video) {
      address = src;
    } else {
      img.src = src;
      img.alt = "";
      img.referrerPolicy = "same-origin";
      img.addEventListener("load", () => resize(), { once: true });
    }
    dress(img);
    const badge = document.createElement("div");
    badge.setAttribute("role", "status");
    Object.assign(badge.style, {
      width: "max-content", margin: "8px auto 0", padding: "6px 12px", borderRadius: "999px",
      font: "600 13px/1.2 sans-serif", color: "#fff", background: "rgba(16,17,21,.85)",
    });
    const box = document.createElement("div");
    Object.assign(box.style, {
      position: "fixed", zIndex: "2147483647", pointerEvents: "none", width: "max-content",
    });
    box.append(img, buttons(), badge);
    document.documentElement.appendChild(box);
    shown = box;
    resize();
    // The video keys act on it while it is shown; on the page's own video when
    // the viewer only mirrors it, which has no time or speed to change.
    const keyed = src.startsWith("blob:") ? of : img;
    if (video) keyed.dispatchEvent(new CustomEvent("berilo-video-target", { bubbles: true, composed: true }));
    sync();
  };

  document.addEventListener("pointerover", (e) => {
    const video = e.target instanceof HTMLVideoElement;
    const img = video || e.target instanceof HTMLImageElement ? e.target : null;
    // A pinned viewer stays until it is closed.
    if (!img || pinned) return;
    const see = video ? lookVideo : look;
    clearTimeout(timer);
    // Size and settings are asked now, so the answers are here when the viewer opens.
    const now = performance.now();
    if (now - lastAsk >= ASK_EVERY && see(img).src) {
      lastAsk = now;
      say("ask");
    }
    // A pointer the page made up shows a picture but searches nothing.
    const real = e.isTrusted;
    timer = setTimeout(() => {
      const seen = see(img);
      if (!seen.src || paused) return;
      show(seen.src, img);
      if (!shown) return;
      token = (token + 1) >>> 0;
      current = {
        token, width: 0, height: 0, named: [], tried: new Set(),
        sent: false, answered: false, done: false, work: Promise.resolve(),
      };
      // No original is looked for behind a video.
      if (real && !video) {
        if (seen.link || (originals && seen.own)) hold();
        search(current, img, seen);
      }
    }, DELAY);
  }, true);
  document.addEventListener("pointerout", (e) => {
    if (!pinned && (e.target instanceof HTMLImageElement || e.target instanceof HTMLVideoElement)) hide();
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
    paused = false;
    originals = asked.originals === true;
    linkedPage = asked.linked_page === true;
  });
  document.addEventListener("berilo-zoom-found", (e) => {
    const session = current;
    const found = read(e);
    if (!session || !session.sent || session.answered || found.token !== session.token
      || !Array.isArray(found.urls)) return;
    session.answered = true;
    session.searching = false;
    label();
    const candidates = found.urls.slice(0, 8)
      .map((c) => ({ url: web(c && c.url, document.baseURI), kind: c && c.kind }))
      .filter((c) => c.url && KINDS.includes(c.kind));
    // Berilo answers https only; what the page itself names is tried after.
    queue(session, candidates.concat(session.named));
    settle(session);
  });
  document.addEventListener("berilo-viewer-words", (e) => { words = read(e); label(); });
  document.addEventListener("berilo-viewer-do", (e) => {
    if (e.detail === "pin") pin(!pinned);
    if (e.detail === "close") hide();
    if (e.detail === "off") { paused = true; hide(); }
  });
  document.addEventListener("berilo-viewer-done", (e) => {
    const failed = word("failed") + " \u00b7 G " + word("retry");
    const said = { copied: word("copied"), saved: word("saved"), blob: word("parts"), failed }[e.detail];
    if (!shown || typeof said !== "string") return;
    note = said;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => { note = ""; label(); }, e.detail === "copied" || e.detail === "saved" ? 1500 : 4000);
    label();
  });
  document.addEventListener("focusin", sync, true);
  document.addEventListener("focusout", () => setTimeout(sync, 0), true);
  addEventListener("pagehide", hide);
  addEventListener("resize", () => resize());
  addEventListener("scroll", () => { if (!pinned) hide(); }, { passive: true, capture: true });
  addEventListener("keydown", (e) => { if (e.key === "Escape") hide(); }, true);
})();
