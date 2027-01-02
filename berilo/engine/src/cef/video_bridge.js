  // The video keys (house package `video`): each key goes to it here, in a
  // listener that is older than every one of the page's.
  for (const type of ["keydown", "keyup"]) {
    window.addEventListener(type, (e) => {
      if (e.isTrusted && !e.ctrlKey && !e.altKey && !e.metaKey) {
        document.dispatchEvent(new CustomEvent("berilo-video-key", { detail: e }));
      }
    }, true);
  }
  // What it says: a question for the keys, or what it did to `el`.
  document.addEventListener("berilo-video", (e) => {
    const said = e.detail;
    if (said === "ask") return post("video", "ask");
    if (!said || !(said.el instanceof Element) || typeof said.value !== "number") return;
    let at = [0, 0, 1, 1];
    // Under a parent of another origin the capsule goes to the page's top.
    try { at = placeOf(said.el); } catch (error) {}
    post("video", String(said.kind), said.value, ...at);
  });
  // The floating window's video: it lives in a document of this page's, so
  // Berilo's controls reach it from here. While it floats its state is told.
  const floatVideo = () => {
    const pip = window.documentPictureInPicture && window.documentPictureInPicture.window;
    if (!pip) return null;
    const area = (v) => v.clientWidth * v.clientHeight;
    return [...pip.document.querySelectorAll("video")].reduce((a, v) => (a && area(a) >= area(v) ? a : v), null);
  };
  let floatTimer = 0;
  const floatWatch = () => {
    clearInterval(floatTimer);
    let said = "";
    // The site moves its video some time after the window opens.
    let patience = 40;
    const look = () => {
      const v = floatVideo();
      if (!v) {
        patience -= 1;
        if (patience <= 0) clearInterval(floatTimer);
        return;
      }
      const length = Number.isFinite(v.duration) ? v.duration : 0;
      const now = [v.paused, v.muted, Math.floor(v.currentTime) || 0, Math.floor(length)];
      if (String(now) === said) return;
      said = String(now);
      post("float-state", ...now);
    };
    floatTimer = setInterval(look, 250);
    look();
  };
  const beriloFloat = (data) => {
    if (data.act === "watch") return floatWatch();
    const v = floatVideo();
    if (!v) return;
    if (data.act === "play") { if (v.paused) v.play().catch(() => {}); else v.pause(); }
    else if (data.act === "mute") v.muted = !v.muted;
    else if (data.act === "skip" && Number.isFinite(data.by)) v.currentTime += data.by;
  };
