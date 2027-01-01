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

