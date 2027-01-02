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

  // Forms: the key lights on a login form. A page with a code field and no
  // password only says so.
  let lastForm = "";
  const scanForms = () => {
    const pw = document.querySelectorAll("input[type=password]");
    if (pw.length === 0 && !Array.from(document.querySelectorAll(CODES)).some(isCode)) return;
    const fresh = Array.from(pw).filter(isNew).length;
    const kind = pw.length === 0 ? "code" : fresh === 0 ? "login" : pw.length - fresh > 0 ? "change" : "signup";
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
    // Attributes too: a field turned into a password or code field adds no node.
    new MutationObserver(() => {
      if (told && !told.isConnected) fieldGone();
      queueScan();
    }).observe(document.documentElement, {
      childList: true, subtree: true, attributes: true,
      attributeFilter: ["type", "autocomplete", "inputmode", "name"],
    });
  });
  // A page back from the cache runs no load, and Berilo forgot what it said.
  window.addEventListener("pageshow", (e) => { if (e.persisted) { lastForm = ""; scanForms(); } });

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

  // The house image viewer says only that it is up; Berilo keeps its size.
  document.addEventListener("berilo-viewer", (e) => {
    const state = e.detail;
    if (state === "ask" || state === "open" || state === "closed") post("viewer", state);
  });

  // The zoom's own messages: text alone, read by Berilo and not here.
  for (const kind of ["zoom-find", "zoom-used", "viewer-source", "viewer-act"]) {
    document.addEventListener("berilo-" + kind, (e) => {
      const detail = e.detail;
      if (typeof detail === "string" && detail.length <= 65536) post(kind, detail);
    });
  }

  "#,
    include_str!("video_bridge.js"),
    // Runs only on `gallery-find`: no event of the page starts it.
    include_str!("../../../paquetes/galeria/recoger.js"),
    r#"
  // Fill targets: visible fields only, never a new-password field (7.5).
  const shown = (el) => !!el && !el.disabled && !el.readOnly && onScreen(el);
  const onScreen = (el) => {
    const r = el.getBoundingClientRect();
    const st = getComputedStyle(el);
    return r.width >= 4 && r.height >= 4 && st.visibility !== "hidden" && st.display !== "none" && Number(st.opacity) > 0.1;
  };
  const CODES = "input[autocomplete~=one-time-code i], input[inputmode=numeric], input[name*=otp i], input[name*=code i]";
  const marks = (el) => (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/);
  const isNew = (el) => marks(el).includes("new-password");
  const isSureCode = (el) => marks(el).includes("one-time-code");
  const isTyped = (el) => ["text", "email", "tel", "number"].includes(el.type);
  const isCode = (el) => isTyped(el) && el.matches(CODES);
  // The login form of `at`, the focused field unless said, else the first.
  const loginFields = (at = document.activeElement) => {
    const all = Array.from(document.querySelectorAll("input[type=password]"))
      .filter((p) => !isNew(p) && !isSureCode(p) && shown(p));
    const pw = all.find((p) => p === at)
      || (at instanceof HTMLInputElement && all.find((p) => p.form === at.form)) || all[0];
    if (!pw) return null;
    const named = (i) => marks(i).includes("username");
    // By `type`, not `[type=text]`: an input without the attribute is text too.
    const users = Array.from((pw.form || document).querySelectorAll("input")).filter((i) => i.form === pw.form
      && isTyped(i) && !isSureCode(i) && (i.type === "text" || i.type === "email" || named(i)) && shown(i));
    if (pw.form) return { user: users[0] || null, pw };
    // Without a form, the page's first field may be its search box.
    const before = users.filter((i) => i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING);
    return { user: users.find(named) || before.pop() || null, pw };
  };
  const focusedOr = (selector, wanted) => {
    const at = document.activeElement;
    const ok = (i) => i instanceof HTMLInputElement && wanted(i) && shown(i);
    return ok(at) ? at : Array.from(document.querySelectorAll(selector)).find(ok) || null;
  };
  const codeField = () => focusedOr(CODES, isCode);

  // What a field takes and whether its own marks say so; null for the rest.
  const kindOf = (el) => {
    if (!(el instanceof HTMLInputElement) || !shown(el)) return null;
    if (isTyped(el) && isSureCode(el)) return ["code", true];
    const login = loginFields(el);
    const shares = login && login.pw.form === el.form;
    if (shares && (el === login.pw || el === login.user)) return ["login", true];
    if (!isTyped(el)) return null;
    if (shares) return isCode(el) ? ["code", false] : null;
    if (el.form && Array.from(el.form.querySelectorAll("input[type=password]")).some(isNew)) return null;
    if (marks(el).includes("username")) return ["user", true];
    if (el.type === "email") return ["user", false];
    if (isCode(el)) return ["code", false];
    return /user|login|mail|account|usuario|correo|cuenta/i.test(el.name + " " + el.id) ? ["user", false] : null;
  };
  // Never a password field, whatever has the focus.
  const userField = () => focusedOr("input", (i) => {
    const kind = isTyped(i) && kindOf(i);
    return !!kind && kind[0] !== "code";
  });

  // The focused field, so Berilo may show its own list under it (7.5). The
  // page gets nothing back; Berilo checks the input and the frame itself.
  let told = null;
  let toldAt = null;
  const eachWindow = (f) => {
    for (let w = window; ; w = w.parent) { f(w); if (w === w.parent) return; }
  };
  // In fractions of the top viewport. Throws under a parent of another origin.
  const placeOf = (el) => {
    const r = el.getBoundingClientRect();
    let x = r.left, y = r.top, w = window;
    for (; w !== w.parent; w = w.parent) {
      const f = w.frameElement;
      const b = f.getBoundingClientRect();
      const st = w.parent.getComputedStyle(f);
      x += b.left + f.clientLeft + parseFloat(st.paddingLeft);
      y += b.top + f.clientTop + parseFloat(st.paddingTop);
    }
    return [x / w.innerWidth, y / w.innerHeight, r.width / w.innerWidth, r.height / w.innerHeight];
  };
  const fieldGone = () => {
    if (!told) return;
    told = null;
    try {
      eachWindow((w) => { w.removeEventListener("scroll", fieldMoved, true); w.removeEventListener("resize", fieldGone); });
    } catch (e) {}
    post("field-gone");
  };
  // Focusing a field may scroll it into view, and other parts of a page
  // scroll on their own: only a field that moved is gone.
  const fieldMoved = () => {
    if (!told) return;
    try {
      if (placeOf(told).every((v, i) => Math.abs(v - toldAt[i]) < 0.002)) return;
    } catch (e) {}
    fieldGone();
  };
  const tellField = (el) => {
    try {
      const kind = document.activeElement === el && kindOf(el);
      if (!kind) return;
      const at = placeOf(el);
      eachWindow((w) => { w.addEventListener("scroll", fieldMoved, true); w.addEventListener("resize", fieldGone); });
      told = el; toldAt = at;
      post("field", ...kind, ...at);
    } catch (e) {}
  };
  const onField = (e) => {
    const active = navigator.userActivation;
    if (!e.isTrusted || !(e.target instanceof HTMLInputElement) || (active && !active.isActive)) return;
    // After the scroll that brings the field into view.
    setTimeout(tellField, 0, e.target);
  };
  document.addEventListener("focusin", onField, true);
  document.addEventListener("click", onField, true);
  document.addEventListener("focusout", (e) => { if (e.isTrusted) fieldGone(); }, true);
  window.addEventListener("pagehide", fieldGone);

  // A new account (6.1): what the person sends in a sign-up form, so Berilo
  // may offer to keep it. The page gets nothing back.
  const SENDS = "button, input[type=submit], input[type=image], input[type=button], [role=button]";
  const follows = (el, other) => !!(other.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
  // The fields of `form` (`null`: those in no form), when it makes an
  // account and its passwords agree. A field with its text in sight still
  // counts by its mark.
  const signupFields = (form) => {
    const inputs = Array.from(document.querySelectorAll("input")).filter((i) => i.form === form);
    const secrets = inputs.filter((i) => (i.type === "password" || (isTyped(i) && isNew(i))) && !isSureCode(i) && onScreen(i));
    if (secrets.some((i) => marks(i).includes("current-password"))) return null;
    const pw = secrets[0];
    // An unmarked password before the new one is the old one.
    if (!pw || !shown(pw) || !pw.value) return null;
    if (!isNew(pw) && (secrets.length !== 2 || secrets.some(isNew))) return null;
    if (secrets.some((i) => i.value !== pw.value)) return null;
    const users = inputs.filter((i) => isTyped(i) && !secrets.includes(i) && !isSureCode(i) && shown(i));
    const user = users.find((i) => marks(i).includes("username"))
      || users.find((i) => i.type === "email" || marks(i).includes("email"))
      || users.filter((i) => i.type === "text" && follows(pw, i)).pop() || null;
    return { user, pw, last: secrets[secrets.length - 1] };
  };
  const formOf = (button) => (button.form === undefined ? button.closest("form") : button.form);
  const submits = (b) => b.type === "submit" || b.type === "image";
  const hasSubmit = (form) => Array.from(document.querySelectorAll("button, input"))
    .some((b) => b.form === form && submits(b) && !b.disabled && onScreen(b));
  // Where no submit button sends the fields of `form` (`null`: of none),
  // nothing tells which button does: any with a name after the passwords, of
  // that form or, without one, in the smallest box that holds one and every
  // field.
  const sendsByPlace = (button, form, { user, pw, last }) => {
    const sends = (b) => formOf(b) === form && !!(b.value || b.textContent || "").trim() && follows(b, last) && onScreen(b);
    if (!sends(button)) return false;
    if (form) return true;
    for (let box = pw.parentElement; box; box = box.parentElement) {
      if (!box.contains(last) || (user && !box.contains(user))) continue;
      if (Array.from(box.querySelectorAll(SENDS)).some(sends)) return box.contains(button);
    }
    return false;
  };
  let signupAt = -Infinity;
  let pending = null;
  // Berilo forgets a report by then too.
  const SIGNUP_FOR = 30000;
  const signupGone = () => {
    if (!pending) return;
    clearInterval(pending);
    pending = null;
    post("signup-gone");
  };
  // One report for the click or Enter and the submit it brings.
  const tellSignup = (fields, at) => {
    if (!fields || at - signupAt < 1000) return;
    signupAt = at;
    if (pending) clearInterval(pending);
    const { user, pw } = fields;
    post("signup", user ? user.value : "", pw.value);
    // A style sheet hides a field without any change to it.
    let left = SIGNUP_FOR / 250;
    pending = setInterval(() => {
      if (!pw.isConnected || !onScreen(pw)) signupGone();
      else if (--left <= 0) { clearInterval(pending); pending = null; }
    }, 250);
  };
  // The browser will hold a form with a field it finds wrong.
  const goes = (form, button) => form.noValidate || !!(button && button.formNoValidate) || form.matches(":valid");
  // A page's own `requestSubmit` or `click()` gives a trusted submit too:
  // one counts only right after the person acted in that form.
  let acted = { form: null, at: -Infinity };
  // On the window, and first: before the page can change or empty a field.
  const onSignup = (kind, act) => window.addEventListener(kind, (e) => {
    if (!e.isTrusted || !(e.target instanceof Element)) return;
    try { act(e, e.target); } catch (err) {}
  }, true);
  onSignup("click", (e, target) => {
    if (target.closest("input:not([type=submit], [type=image], [type=button]), select, textarea, label")) return;
    acted = { form: target.closest("form"), at: e.timeStamp };
    const button = target.closest(SENDS);
    if (!button) return;
    const form = formOf(button);
    acted.form = form;
    const fields = signupFields(form);
    if (!fields) return;
    const sends = form && submits(button) ? goes(form, button)
      : !(form && hasSubmit(form)) && sendsByPlace(button, form, fields);
    if (sends) tellSignup(fields, e.timeStamp);
  });
  onSignup("keydown", (e, target) => {
    if (e.key !== "Enter" || e.repeat || e.isComposing || !(target instanceof HTMLInputElement)) return;
    if (!isTyped(target) && target.type !== "password") return;
    const form = target.form;
    const fields = signupFields(form);
    if (form) {
      acted = { form, at: e.timeStamp };
      if (goes(form)) tellSignup(fields, e.timeStamp);
    } else if (fields && [fields.user, fields.pw, fields.last].includes(target)) {
      tellSignup(fields, e.timeStamp);
    }
  });
  onSignup("submit", (e, form) => {
    if (form === acted.form && e.timeStamp - acted.at < 1000) tellSignup(signupFields(form), e.timeStamp);
  });
  window.addEventListener("pagehide", signupGone);
  const setValue = (input, value) => {
    if (!input) return;
    const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    if (proto && proto.set) proto.set.call(input, value); else input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  };

  return function receive(kind, payload, width, height) {
    if (kind === "share-frame") { drawShare(payload, width, height); return; }
    if (kind === "gallery-find") { beriloListImages((list) => post("gallery-list", JSON.stringify(list))); return; }
    let data = null;
    try { data = payload ? JSON.parse(payload) : null; } catch (e) { return; }
    if (kind === "float-do") { if (data) beriloFloat(data); return; }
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
    } else if (kind === "viewer-size" && data !== null) {
      document.dispatchEvent(new CustomEvent("berilo-viewer-size", { detail: data }));
    } else if ((kind === "viewer-do" || kind === "viewer-done") && data) {
      document.dispatchEvent(new CustomEvent("berilo-" + kind, { detail: data }));
    } else if ((kind === "viewer-words" || kind === "zoom-settings" || kind === "zoom-found" || kind === "video-settings") && data) {
      document.dispatchEvent(new CustomEvent("berilo-" + kind, { detail: payload }));
    } else if (kind === "fill-user" && data) {
      setValue(userField(), String(data.user || ""));
    } else if (kind === "fill-code" && data) {
      setValue(codeField(), String(data.code || ""));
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
