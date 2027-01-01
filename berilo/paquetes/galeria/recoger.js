// Berilo's gallery download: lists the page's images as [url, width, height], the large version
// where the page links one. It scrolls the page first, so that deferred images load. It only
// lists: Berilo checks every address and downloads nothing without the person's press.
function beriloListImages(done) {
  "use strict";
  const MOST = 500;
  const STEPS = 30;
  const PAUSE = 100;
  const LARGE = /\.(avif|bmp|gif|jpe?g|png|webp)(\?.*)?$/i;
  // A last segment with a colon (a wiki's `/File:X.jpg`) names a page about the
  // picture, not the picture.
  const picture = (href) => {
    if (!LARGE.test(href)) return false;
    try {
      const u = new URL(href);
      return !/:|%3a/i.test(u.pathname.split("/").pop()) && !/[?&]title=[^&]*(:|%3a)/i.test(u.search);
    } catch (e) { return false; }
  };
  const collect = () => {
    const found = [];
    const seen = new Set();
    const add = (url, width, height) => {
      if (found.length >= MOST || typeof url !== "string" || url.length > 4096 || !/^https?:/i.test(url) || seen.has(url)) return;
      seen.add(url);
      found.push([url, width || 0, height || 0]);
    };
    const absolute = (url) => { try { return new URL(url, document.baseURI).href; } catch (e) { return ""; } };
    for (const img of document.images) {
      const link = img.closest("a[href]");
      // The linked picture's own size is not known.
      if (link && picture(link.href)) { add(link.href, 0, 0); continue; }
      let url = img.currentSrc || img.src;
      let width = img.naturalWidth, height = img.naturalHeight;
      let best = 0;
      for (const part of (img.getAttribute("srcset") || img.dataset.srcset || "").split(/,\s+/)) {
        const [src, mark] = part.trim().split(/\s+/);
        const wide = /^\d+w$/.test(mark || "") ? parseInt(mark, 10) : 0;
        if (wide > best && wide > width) {
          best = wide;
          url = absolute(src);
        }
      }
      if (best) {
        height = width ? Math.round(height * best / width) : 0;
        width = best;
      }
      add(url, width, height);
    }
    return found;
  };
  const from = { x: window.scrollX, y: window.scrollY };
  let step = 0;
  const next = () => {
    const bottom = document.documentElement.scrollHeight - window.innerHeight;
    if (step++ < STEPS && window.scrollY < bottom - 1) {
      window.scrollBy({ top: window.innerHeight, behavior: "instant" });
      setTimeout(next, PAUSE);
      return;
    }
    window.scrollTo({ left: from.x, top: from.y, behavior: "instant" });
    setTimeout(() => done(collect()), PAUSE);
  };
  next();
}
