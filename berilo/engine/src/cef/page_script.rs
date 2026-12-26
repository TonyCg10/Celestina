//! Scripts the renderer runs in every frame's main world before the page's
//! own (threat model 5.5): WebAuthn refused at once instead of hanging.

/// `navigator.credentials.create` and `get` with `publicKey` reject with
/// `NotAllowedError`; the two availability probes answer false. Other
/// credential kinds pass through. Properties are frozen so the page cannot
/// put the originals back from this world.
///
/// When the context is created `navigator.credentials` exists but the
/// `CredentialsContainer` and `PublicKeyCredential` globals do not yet (CEF
/// 158): the prototype is taken from the instance, and the probes are
/// replaced on the global's first read.
pub const WEBAUTHN_REFUSED: &str = r#"(() => {
  const C = navigator.credentials && Object.getPrototypeOf(navigator.credentials);
  if (!C) return;
  const refuse = (original) => function (options) {
    if (options && options.publicKey) {
      return Promise.reject(new DOMException("WebAuthn is not available", "NotAllowedError"));
    }
    return original.call(this, options);
  };
  for (const name of ["create", "get"]) {
    Object.defineProperty(C, name, { value: refuse(C[name]), writable: false, configurable: false });
  }
  const quiet = (P) => {
    for (const name of ["isUserVerifyingPlatformAuthenticatorAvailable", "isConditionalMediationAvailable"]) {
      if (P && typeof P[name] === "function") {
        Object.defineProperty(P, name, { value: () => Promise.resolve(false), writable: false, configurable: false });
      }
    }
    return P;
  };
  quiet(globalThis.PublicKeyCredential);
  queueMicrotask(() => quiet(globalThis.PublicKeyCredential));
})();"#;

/// The bridge's page side (threat model 6.1): a function expression the
/// renderer calls with the native `send`; it returns the receiver for
/// Berilo's messages. It runs in the page's main world, so nothing here is
/// trusted by Berilo: every message is a hint.
pub const BRIDGE: &str = concat!(
    r#"(function (send) {
  "use strict";
  const top = window === window.parent;
  let permission = "default";
  const asked = [];
  const post = (...args) => { try { send(...args); } catch (e) {} };

  // Forms: the key lights on a login form.
  let lastForm = "";
  const scanForms = () => {
    const pw = document.querySelectorAll("input[type=password]");
    if (pw.length === 0) return;
    const fresh = Array.from(pw).filter((p) => p.autocomplete === "new-password").length;
    const kind = fresh === 0 ? "login" : pw.length - fresh > 0 ? "change" : "signup";
    const fields = Math.min(document.querySelectorAll("input:not([type=hidden])").length, 64);
    const key = kind + fields;
    if (key !== lastForm) { lastForm = key; post("form", kind, fields); }
  };
  let scanQueued = false;
  const queueScan = () => {
    if (scanQueued) return;
    scanQueued = true;
    setTimeout(() => { scanQueued = false; scanForms(); }, 500);
  };
  document.addEventListener("DOMContentLoaded", () => {
    scanForms();
    new MutationObserver(queueScan).observe(document.documentElement, { childList: true, subtree: true });
  });

  // Unsaved input keeps the tab awake.
  let dirty = false;
  document.addEventListener("input", (e) => {
    if (!dirty && e.target && e.target.form) { dirty = true; post("dirty", true); }
  }, true);
  document.addEventListener("submit", () => { if (dirty) { dirty = false; post("dirty", false); } }, true);

  if (top) {
    let scrollAt = 0;
    window.addEventListener("scroll", () => {
      const now = Date.now();
      if (now - scrollAt > 1000) { scrollAt = now; post("scroll", Math.max(0, window.scrollY)); }
    }, { passive: true });

    // Whether the page is dark by itself: the first opaque background under
    // most of five points; none is the canvas, white unless the page says
    // it supports dark. Auto dark changes the paint, not these styles.
    let probe = null;
    const rgba = (css) => {
      const m = css.match(/^rgba?\(([^)]+)\)/);
      if (m) { const [r, g, b, a = 1] = m[1].split(/[\s,/]+/).map(Number); return [r, g, b, a]; }
      // oklch(), lab(), color(): painted, as Chromium keeps them unconverted.
      probe = probe || new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
      probe.clearRect(0, 0, 1, 1);
      probe.fillStyle = css;
      probe.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = probe.getImageData(0, 0, 1, 1).data;
      return [r, g, b, a / 255];
    };
    const darkAt = (x, y) => {
      for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) {
        const [r, g, b, a] = rgba(getComputedStyle(el).backgroundColor);
        if (a > 0.5) return 0.2126 * r + 0.7152 * g + 0.0722 * b < 110;
      }
      const meta = document.querySelector("meta[name=color-scheme i]");
      return /dark/.test(getComputedStyle(document.documentElement).colorScheme + (meta ? meta.content : ""));
    };
    let lastTheme = null;
    const measure = () => {
      const w = window.innerWidth, h = window.innerHeight;
      if (!document.body || w < 1 || h < 1) return;
      const points = [[0.1, 0.5], [0.5, 0.5], [0.9, 0.5], [0.5, 0.15], [0.5, 0.85]];
      const dark = points.filter(([x, y]) => darkAt(w * x, h * y)).length >= 3;
      if (dark !== lastTheme) { lastTheme = dark; post("theme", dark); }
    };
    document.addEventListener("DOMContentLoaded", measure);
    window.addEventListener("load", () => { measure(); setTimeout(measure, 1500); });
    // A page back from the cache runs no load, and Berilo holds the other's.
    window.addEventListener("pageshow", (e) => { if (e.persisted) { lastTheme = null; measure(); } });
  }

  // Copy and cut: what the page put on the clipboard, or the selection
  // (read before a cut removes it).
  const onCopy = (e) => {
    const data = e.clipboardData;
    let text = data ? data.getData("text/plain") : "";
    let html = data ? data.getData("text/html") : "";
    if (!e.defaultPrevented || (!text && !html)) {
      const sel = document.getSelection();
      text = text || (sel ? sel.toString() : "");
    }
    if (text || html) post("copy", text, html, false);
  };
  window.addEventListener("copy", onCopy);
  window.addEventListener("cut", onCopy);
  if (navigator.clipboard) {
    const writeText = navigator.clipboard.writeText;
    navigator.clipboard.writeText = function (text) {
      post("copy", String(text), "", false);
      return writeText ? writeText.call(this, text).catch(() => undefined) : Promise.resolve();
    };
  }

  // Reading the clipboard through Berilo (6.3): Chromium's own read stays
  // denied. One at a time; the rest wait their turn.
  const reads = [];
  const askRead = () => { if (reads.length) post("clipboard-read", reads[0].images); };
  const readClipboard = (images) => new Promise((resolve, reject) => {
    reads.push({ images, resolve, reject });
    if (reads.length === 1) askRead();
  });
  const ownClipboardReads = () => {
    const proto = navigator.clipboard && Object.getPrototypeOf(navigator.clipboard);
    if (!proto) return;
    const own = { readText: () => readClipboard(false), read: () => readClipboard(true) };
    for (const name of Object.keys(own)) {
      try {
        Object.defineProperty(proto, name, { value: own[name], writable: true, enumerable: true, configurable: true });
      } catch (e) {}
    }
  };
  ownClipboardReads();
  const pngBlob = (base64) => {
    const raw = atob(String(base64));
    const bytes = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
    return new Blob([bytes], { type: "image/png" });
  };
  const readAnswered = (data) => {
    const read = reads.shift();
    if (!read) return;
    if (!data) read.reject(refused());
    else if (!read.images) read.resolve(String(data.text || ""));
    else {
      const blob = data.png ? pngBlob(data.png) : new Blob([String(data.text || "")], { type: "text/plain" });
      read.resolve([new ClipboardItem({ [blob.type]: blob })]);
    }
    askRead();
  };

  // Notifications through Berilo, shown as plain text (threat model 5.6).
  class BeriloNotification extends EventTarget {
    constructor(title, options) {
      super();
      const o = options || {};
      this.title = String(title);
      this.body = o.body ? String(o.body) : "";
      this.tag = o.tag ? String(o.tag).slice(0, 64) : "";
      this.onclick = null; this.onclose = null; this.onerror = null; this.onshow = null;
      if (permission === "granted") post("notify", this.title.slice(0, 1024), this.body.slice(0, 4096), this.tag);
    }
    close() {}
    static get permission() { return permission; }
    static requestPermission(callback) {
      return new Promise((resolve) => {
        if (permission !== "default") { resolve(permission); if (callback) callback(permission); return; }
        asked.push((answer) => { resolve(answer); if (callback) callback(answer); });
        if (asked.length === 1) post("notify-ask");
      });
    }
  }
  // Chromium installs secure-context interfaces after this script runs and
  // would put its own back over a configurable property. In an `about:`
  // document (an empty frame, a srcdoc) Blink may install them again on the
  // same window, and meeting a locked property there ends the renderer, so
  // Chromium's stays; the engine never grants its permission.
  if (location.protocol !== "about:") {
    try {
      Object.defineProperty(window, "Notification", { value: BeriloNotification, writable: true, configurable: false });
    } catch (e) {}
  }

  // Screen share through Berilo (6.4): every check is native; frames come
  // from Berilo's capture into a canvas track.
  let share = null;
  let live = null;
  const refused = () => new DOMException("Permission denied", "NotAllowedError");
  const getDisplayMedia = function (constraints) {
    return new Promise((resolve, reject) => {
      if (share || live) { reject(refused()); return; }
      share = { resolve, reject };
      post("display-media", !!(constraints && constraints.audio));
    });
  };
  // `MediaDevices` is not on the window yet when this runs; the instance's
  // prototype is.
  const ownDisplayMedia = () => {
    const proto = navigator.mediaDevices && Object.getPrototypeOf(navigator.mediaDevices);
    if (!proto || proto.getDisplayMedia === getDisplayMedia) return;
    try {
      Object.defineProperty(proto, "getDisplayMedia", { value: getDisplayMedia, writable: false, configurable: false });
    } catch (e) {}
  };
  ownDisplayMedia();
  const startShare = (width, height) => {
    const canvas = document.createElement("canvas");
    canvas.width = width; canvas.height = height;
    const ctx = canvas.getContext("2d");
    const stream = canvas.captureStream(0);
    const track = stream.getVideoTracks()[0];
    const stop = track.stop.bind(track);
    track.stop = () => { if (live && live.track === track) { live = null; post("display-stop"); } stop(); };
    live = { canvas, ctx, track, stop };
    return stream;
  };
  const drawShare = (buffer, width, height) => {
    if (!live || !(buffer instanceof ArrayBuffer)) return;
    if (live.canvas.width !== width || live.canvas.height !== height) {
      live.canvas.width = width; live.canvas.height = height;
    }
    live.ctx.putImageData(new ImageData(new Uint8ClampedArray(buffer), width, height), 0, 0);
    live.track.requestFrame();
  };

  "#,
    include_str!("procedural.js"),
    r#"
  let style = null;
  const applyCss = (css) => {
    if (!css) return;
    style = style || document.createElement("style");
    style.textContent = css;
    const attach = () => (document.head || document.documentElement).appendChild(style);
    if (document.documentElement) attach(); else document.addEventListener("DOMContentLoaded", attach);
  };

  // Fill targets: visible fields only, never a new-password field (7.5).
  const shown = (el) => {
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    const st = getComputedStyle(el);
    return r.width >= 4 && r.height >= 4 && st.visibility !== "hidden" && st.display !== "none" && Number(st.opacity) > 0.1;
  };
  const loginFields = () => {
    const pw = Array.from(document.querySelectorAll("input[type=password]"))
      .find((p) => p.autocomplete !== "new-password" && shown(p));
    if (!pw) return null;
    const scope = pw.form || document;
    const user = Array.from(scope.querySelectorAll("input[autocomplete=username], input[type=email], input[type=text]"))
      .find(shown) || null;
    return { user, pw };
  };
  const codeField = () => Array.from(document.querySelectorAll(
    "input[autocomplete=one-time-code], input[inputmode=numeric], input[name*=otp i], input[name*=code i]"))
    .find((i) => i.type !== "password" && i.type !== "hidden" && shown(i)) || null;
  const setValue = (input, value) => {
    if (!input) return;
    const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    if (proto && proto.set) proto.set.call(input, value); else input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  };

  return function receive(kind, payload, width, height) {
    if (kind === "share-frame") { drawShare(payload, width, height); return; }
    let data = null;
    try { data = payload ? JSON.parse(payload) : null; } catch (e) { return; }
    if (kind === "config" && data) {
      if (data.notify === "granted" || data.notify === "denied") permission = data.notify;
      applyCss(typeof data.css === "string" ? data.css : "");
      if (Array.isArray(data.procedural)) runProcedural(data.procedural);
    } else if (kind === "notify-answer") {
      permission = data === "granted" ? "granted" : "denied";
      asked.splice(0).forEach((f) => f(permission));
    } else if (kind === "clipboard-answer") {
      readAnswered(data);
    } else if (kind === "fill" && data) {
      const f = loginFields();
      if (f) {
        if (data.user && f.user) setValue(f.user, String(data.user));
        setValue(f.pw, String(data.password || ""));
      }
    } else if (kind === "fill-code" && data) {
      setValue(codeField(), String(data.code || ""));
    } else if (kind === "read-form") {
      const f = loginFields();
      if (f) post("form-values", f.user ? f.user.value : "", f.pw.value);
    } else if (kind === "display-answer") {
      const asked = share;
      share = null;
      if (!asked) return;
      if (data && data.ok) asked.resolve(startShare(data.width, data.height));
      else asked.reject(refused());
    } else if (kind === "display-end") {
      if (live) {
        const ended = live;
        live = null;
        ended.stop();
        ended.track.dispatchEvent(new Event("ended"));
      }
    } else if (kind === "paste" && data) {
      const target = document.activeElement || document.body;
      const dt = new DataTransfer();
      if (data.text) dt.setData("text/plain", String(data.text));
      if (data.html) dt.setData("text/html", String(data.html));
      if (data.png) dt.items.add(new File([pngBlob(data.png)], "image.png", { type: "image/png" }));
      const handled = !target.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
      // Not handled: text is typed where the caret is.
      if (!handled && data.text) document.execCommand("insertText", false, String(data.text));
    }
  };
})"#
);
