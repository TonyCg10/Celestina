// Berilo's video keys (house package): single keys skip and change the speed of
// a video of this frame, and Berilo draws the capsule that says so. The bridge
// hands over each key before any listener of the page (`berilo-video-key`).
// Nothing is taken while something types, with Ctrl, Alt or Logo, or with no
// video here. `berilo-video-target`, dispatched on a video, makes it the one the
// keys act on while it is shown, until `berilo-video-untarget`: the image zoom's
// own, or the page's one it mirrors.
(() => {
  "use strict";
  const ASK_EVERY = 500;
  const MIN_SIDE = 32;
  const STEP = 0.25;
  const SLOWEST = 0.25;
  const FASTEST = 4;
  const ACTIONS = ["back", "forward", "slower", "faster", "normal"];
  const PLAIN = ["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"];
  const TYPES_ROLE = /^(textbox|searchbox|combobox|spinbutton)$/;
  // Nothing is taken until Berilo says which keys.
  let settings = null;
  let lastAsk = -ASK_EVERY;
  let pointer = null;
  let preferred = null;
  const held = new Set();

  const say = (detail) => document.dispatchEvent(new CustomEvent("berilo-video", { detail }));
  const ask = () => {
    const now = performance.now();
    if (now - lastAsk < ASK_EVERY) return;
    lastAsk = now;
    say("ask");
  };
  const askWithVideo = () => { if (document.querySelector("video")) ask(); };

  const types = (el) => !!el && (el.isContentEditable || el.tagName === "TEXTAREA" || el.tagName === "SELECT"
    || (el.tagName === "INPUT" && !PLAIN.includes(el.type))
    || TYPES_ROLE.test((el.getAttribute && el.getAttribute("role")) || ""));
  // A custom element that keeps its focus to itself (a closed shadow root) may
  // hold a field: it counts as one.
  const closed = (el) => !!el && el.localName.includes("-") && !el.shadowRoot && !el.querySelector("video");
  const typing = (event) => {
    if (document.designMode === "on") return true;
    let el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    return types(el) || closed(el) || types(event.composedPath()[0]);
  };

  const shown = (video) => {
    const r = video.getBoundingClientRect();
    return r.width >= MIN_SIDE && r.height >= MIN_SIDE
      && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth
      && video.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  };
  // Players often keep their video inside an open shadow root.
  const videos = () => {
    const found = [];
    const roots = [document];
    for (let i = 0; i < roots.length; i++) {
      found.push(...roots[i].querySelectorAll("video"));
      for (const el of roots[i].querySelectorAll("*")) if (el.shadowRoot) roots.push(el.shadowRoot);
    }
    return found.filter(shown);
  };
  const area = (video) => {
    const r = video.getBoundingClientRect();
    return r.width * r.height;
  };
  const largest = (list) => list.reduce((best, v) => (!best || area(v) > area(best) ? v : best), null);
  const under = (video) => {
    const r = video.getBoundingClientRect();
    return !!pointer && pointer.x >= r.left && pointer.x < r.right && pointer.y >= r.top && pointer.y < r.bottom;
  };
  // The zoom's, else the full screen one, else under the pointer, else the
  // largest playing, else the largest.
  const target = () => {
    if (preferred && preferred.isConnected && shown(preferred)) return preferred;
    const all = videos();
    const full = document.fullscreenElement;
    const inside = full ? all.filter((v) => v === full || full.contains(v)) : [];
    if (inside.length) return largest(inside);
    const hovered = all.filter(under);
    if (hovered.length) return largest(hovered);
    const playing = all.filter((v) => !v.paused && !v.ended);
    return largest(playing.length ? playing : all);
  };

  const act = (action, video) => {
    let kind = action, value;
    if (action === "back" || action === "forward") {
      value = settings[action + "_seconds"];
      const to = video.currentTime + (action === "back" ? -value : value);
      const end = Number.isFinite(video.duration) ? video.duration : to;
      video.currentTime = Math.max(0, Math.min(to, end));
    } else {
      // From a speed between steps, the next step in that direction.
      const steps = video.playbackRate / STEP;
      const next = action === "normal" ? 1
        : action === "faster" ? (Math.floor(steps + 1e-6) + 1) * STEP : (Math.ceil(steps - 1e-6) - 1) * STEP;
      value = Math.min(FASTEST, Math.max(SLOWEST, next));
      video.playbackRate = value;
      if (action !== "normal") kind = "rate";
    }
    say({ kind, value, el: video });
  };

  document.addEventListener("berilo-video-key", (handed) => {
    const e = handed.detail;
    // Only a key still on its way: the page can keep an old one and hand it again.
    if (!(e instanceof KeyboardEvent) || !e.isTrusted || !e.eventPhase) return;
    if (e.type === "keyup") {
      if (held.delete(e.code)) e.stopImmediatePropagation();
      return;
    }
    if (e.ctrlKey || e.altKey || e.metaKey || e.isComposing || e.key.length !== 1) return;
    const key = e.key.toLowerCase();
    // Shift with a letter is the page's; a symbol may need it.
    if ((e.shiftKey && key !== e.key.toUpperCase()) || typing(e)) return;
    // For a change made since: the next press has it.
    ask();
    const action = settings && settings.on && ACTIONS.find((a) => settings[a] === key);
    const video = action && target();
    if (!video) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    held.add(e.code);
    act(action, video);
  });
  document.addEventListener("berilo-video-settings", (e) => {
    try { settings = JSON.parse(e.detail); } catch { settings = null; }
  });
  document.addEventListener("berilo-video-target", (e) => {
    const video = e.composedPath()[0];
    if (video instanceof HTMLVideoElement) preferred = video;
  }, true);
  document.addEventListener("berilo-video-untarget", () => { preferred = null; });
  document.addEventListener("pointermove", (e) => { pointer = { x: e.clientX, y: e.clientY }; }, { passive: true, capture: true });
  document.addEventListener("pointerout", (e) => { if (!e.relatedTarget) pointer = null; }, { passive: true, capture: true });
  // Asked ahead, so the first press already finds the keys.
  for (const type of ["loadedmetadata", "play"]) document.addEventListener(type, ask, true);
  document.addEventListener("visibilitychange", askWithVideo);
  document.addEventListener("DOMContentLoaded", askWithVideo);
  askWithVideo();
})();
