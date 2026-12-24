// Berilo's image zoom (house package): a thumbnail held under the pointer
// for 300 ms opens large beside it, without a click. Only addresses the page
// already names are loaded.
(() => {
  "use strict";
  const DELAY = 300;
  const IMAGE = /\.(avif|gif|jpe?g|png|webp)(\?.*)?$/i;
  let timer = 0;
  let shown = null;
  let pointer = { x: 0, y: 0 };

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
  };

  const show = (src) => {
    hide();
    const img = document.createElement("img");
    img.src = src;
    img.alt = "";
    img.referrerPolicy = "same-origin";
    Object.assign(img.style, {
      position: "fixed", zIndex: "2147483647", pointerEvents: "none",
      maxWidth: "70vw", maxHeight: "70vh", borderRadius: "12px",
      boxShadow: "0 12px 40px rgba(0,0,0,.45)", background: "#101115",
    });
    img.addEventListener("load", place, { once: true });
    document.documentElement.appendChild(img);
    shown = img;
    place();
  };

  document.addEventListener("pointerover", (e) => {
    const img = e.target instanceof HTMLImageElement ? e.target : null;
    if (!img) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      const src = bigSource(img);
      if (src) show(src);
    }, DELAY);
  }, true);
  document.addEventListener("pointerout", (e) => {
    if (e.target instanceof HTMLImageElement) hide();
  }, true);
  document.addEventListener("pointermove", (e) => { pointer = { x: e.clientX, y: e.clientY }; place(); }, { passive: true, capture: true });
  addEventListener("scroll", hide, { passive: true, capture: true });
  addEventListener("keydown", (e) => { if (e.key === "Escape") hide(); }, true);
})();
