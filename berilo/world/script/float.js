// Floats the page's video when the person presses Berilo's own control (threat model 6.13): the page's own video moves to a documentPictureInPicture window and comes back when that closes; a video of an inner frame, which may not open one, fills the view instead.
// Placed after the channel by src/float.rs, in an isolated world: the page's patched functions are not the ones used here.
const say = REPORT;
const top = window === window.top;
const able = () => top ? "documentPictureInPicture" in window : document.fullscreenEnabled;
const area = (video) => {
    const box = video.getBoundingClientRect();
    return box.width * box.height;
};
// An open popover cannot fill the view.
const fits = (video) => top || !video.matches(":popover-open");
// The largest one that plays.
const playing = () => [...document.querySelectorAll("video")]
    .filter((video) => !video.paused && !video.ended && video.readyState > 1 && area(video) > 0 && fits(video))
    .reduce((best, video) => best && area(best) >= area(video) ? best : video, null);

let told = "idle";
// A page can hide its video, or take it out, without a media event.
const shown = new ResizeObserver(() => tell());
const watched = new WeakSet();
const tell = () => {
    for (const video of document.querySelectorAll("video")) {
        if (!watched.has(video)) {
            watched.add(video);
            shown.observe(video);
        }
    }
    const now = able() && playing() ? "playing" : "idle";
    if (now !== told) say(told = now);
};
// Media events do not bubble, but they are captured on the way down.
for (const type of ["playing", "pause", "ended", "emptied", "loadeddata", "resize", "toggle"]) {
    document.addEventListener(type, tell, true);
}
tell();

// Where the video was: what happened and a button that brings it back. Closed to the page, which could still hide it.
const SVG = "http://www.w3.org/2000/svg";
const shape = (name, attributes, ...inside) => {
    const node = document.createElementNS(SVG, name);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    node.append(...inside);
    return node;
};
const holder = (width, height, bring) => {
    const host = document.createElement("div");
    host.style.cssText = `all:initial;display:inline-block;max-width:100%;width:${width}px;height:${height}px`;
    const box = document.createElement("div");
    box.style.cssText = "box-sizing:border-box;width:100%;height:100%;overflow:hidden;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:#0b0c10;color:#f7f8fc;font:600 15px system-ui,sans-serif;text-align:center";
    const words = document.createElement("span");
    words.textContent = HELD;
    const button = document.createElement("button");
    button.textContent = BRING;
    button.style.cssText = "height:28px;border:0;border-radius:14px;padding:0 14px;background:#3e91ff;color:#050608;font:600 13px system-ui,sans-serif;cursor:pointer";
    button.addEventListener("click", (event) => event.isTrusted && bring());
    box.append(shape("svg", {width: 28, height: 28, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": 2, "stroke-linecap": "round", "stroke-linejoin": "round"},
        shape("path", {d: "M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4"}),
        shape("rect", {width: 10, height: 7, x: 12, y: 13, rx: 2})), words, button);
    host.attachShadow({mode: "closed"}).append(box);
    return host;
};

const float = async (video) => {
    // First of all: it spends the gesture before any code of the page runs.
    const small = await documentPictureInPicture.requestWindow();
    if (!video.isConnected) return small.close();
    const style = video.getAttribute("style");
    const controls = video.controls;
    const {width, height} = video.getBoundingClientRect();
    const place = holder(width, height, () => small.close());
    video.replaceWith(place);
    video.controls = false;
    video.style.cssText = "all:initial;display:block;width:100vw;height:100vh;object-fit:contain;background:#000";
    small.document.documentElement.style.cssText = "overflow:hidden;background:#000";
    small.document.body.style.cssText = "margin:0";
    small.document.body.append(video);
    tell();
    small.addEventListener("pagehide", () => {
        video.controls = controls;
        if (style === null) video.removeAttribute("style");
        else video.setAttribute("style", style);
        // A page that dropped the place has no use for its video.
        if (place.isConnected) place.replaceWith(video);
        tell();
    }, {once: true});
};
// The press came and there is nothing to float: the same call, undone at once, or the page would have the gesture.
const spend = async () => {
    if (top) return (await documentPictureInPicture.requestWindow()).close();
    // An element of its own: the page can have put any of its own in a state that refuses before the gesture is spent.
    const own = document.createElementNS("http://www.w3.org/1999/xhtml", "div");
    document.documentElement.append(own);
    try {
        await own.requestFullscreen();
        await document.exitFullscreen();
    } finally {
        own.remove();
    }
};
(HEAR)((text) => {
    const go = text === "go";
    const video = go && able() && playing();
    if (video) {
        // Before the request, so that Berilo knows whose window comes.
        say("floats");
        (top ? float(video) : video.requestFullscreen()).catch(() => {});
        if (!navigator.userActivation.isActive) return;
        // Refused before it took the gesture: what comes now is not the video.
        say("stays");
        spend().catch(() => {});
        return;
    }
    if (go) spend().catch(() => {});
    // Berilo thinks there is one, or asks: say what there is.
    told = "";
    tell();
});
