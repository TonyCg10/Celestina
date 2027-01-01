// Berilo's image zoom (house package): a thumbnail held under the pointer
// for 300 ms opens large beside it, without a click. Only addresses the page
// already names are loaded. Berilo keeps the size: the viewer says when it is
// up (`berilo-viewer`), again every BEAT while it is, and is told the size (`berilo-viewer-size`).
(() => {
  "use strict";
  const DELAY = 300;
  // Berilo forgets a viewer that is quiet for two seconds.
  const BEAT = 500;
  const IMAGE = /\.(avif|gif|jpe?g|png|webp)(\?.*)?$/i;
  const PLAIN = ["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"];
  let timer = 0;
  let shown = null;
  // Percent of the window the picture fills; Berilo answers it.
  let size = 50;
  let open = false;
  let beat = 0;
  let pointer = { x: 0, y: 0 };

  const say = (state) => document.dispatchEvent(new CustomEvent("berilo-viewer", { detail: state }));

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

  const bigSource = (img) => {
    const link = img.closest("a[href]");
    if (link && IMAGE.test(link.href) && /^https?:/.test(link.href)) return link.href;
    const src = img.currentSrc || img.src;
    if (!/^https?:/.test(src)) return "";
    const r = img.getBoundingClientRect();
    const scale = Math.min(img.naturalWidth / Math.max(r.width, 1), img.naturalHeight / Math.max(r.height, 1));
    return scale >= 1.5 ? src : "";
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
    sync();
  };

  const resize = () => {
    if (!shown) return;
    const img = shown.firstChild;
    const nw = img.naturalWidth, nh = img.naturalHeight;
    // A small original is scaled up too; until it loads, only capped.
    const k = nw && nh ? Math.min(innerWidth * size / 100 / nw, innerHeight * size / 100 / nh) : 0;
    Object.assign(img.style, k
      ? { width: Math.round(nw * k) + "px", height: Math.round(nh * k) + "px", maxWidth: "", maxHeight: "" }
      : { maxWidth: size + "vw", maxHeight: size + "vh" });
    shown.lastChild.textContent = size + " % \u00b7 + / \u2212";
    place();
  };

  const show = (src) => {
    hide();
    const img = document.createElement("img");
    img.src = src;
    img.alt = "";
    img.referrerPolicy = "same-origin";
    Object.assign(img.style, {
      display: "block", borderRadius: "12px",
      boxShadow: "0 12px 40px rgba(0,0,0,.45)", background: "#101115",
    });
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
    // The size is asked now, so the answer is here when the viewer opens.
    if (bigSource(img)) say("ask");
    timer = setTimeout(() => {
      const src = bigSource(img);
      if (src) show(src);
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
  document.addEventListener("focusin", sync, true);
  document.addEventListener("focusout", () => setTimeout(sync, 0), true);
  addEventListener("pagehide", hide);
  addEventListener("scroll", hide, { passive: true, capture: true });
  addEventListener("keydown", (e) => { if (e.key === "Escape") hide(); }, true);
})();
