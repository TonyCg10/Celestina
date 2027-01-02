// Berilo's SponsorBlock skipping, run in its own isolated world: says which video of a watch page is on and how long it is, jumps over the stretches Berilo names and goes back on an undo.
// The builder (src/script.rs) defines `report` and `hear` in the same scope, and calls `start()`.

const COMMAND_MAX = 8192;
const SEGMENTS_MAX = 64;
// A stretch this close to its end is not worth a jump.
const EDGE = 0.2;

let segments = [];
// The video they are of, those the person took back, and the last jumped over.
let of = null;
let kept = new Set();
let last = null;
let said = null;

function watching() {
    if (location.pathname !== "/watch") return null;
    const id = new URLSearchParams(location.search).get("v");
    return id && /^[A-Za-z0-9_-]{11}$/.test(id) ? id : null;
}

// The page's video, unless an advert plays in it: its length is not the video's.
function player() {
    const video = document.querySelector("video.html5-main-video") ?? document.querySelector("video");
    if (!video || video.closest?.(".html5-video-player")?.classList.contains("ad-showing")) return null;
    return video;
}

function look() {
    const id = watching();
    const video = player();
    if (!id || !video || !Number.isFinite(video.duration) || video.duration <= 0) return;
    const word = `video ${id} ${video.duration}`;
    if (word === said) return;
    said = word;
    report(word);
}

function skip() {
    const video = player();
    if (!video || of === null || of !== watching()) return;
    const now = video.currentTime;
    const index = segments.findIndex(([start, end], i) => !kept.has(i) && now >= start && now < end - EDGE);
    if (index < 0) return;
    const [start, end] = segments[index];
    video.currentTime = end;
    last = {index, start};
    const box = video.getBoundingClientRect();
    const part = (value, whole) => (whole > 0 ? value / whole : 0).toFixed(4);
    report(["skipped", Math.round(end - start), part(box.left, window.innerWidth), part(box.top, window.innerHeight),
        part(box.width, window.innerWidth), part(box.height, window.innerHeight)].join(" "));
}

function forget() {
    segments = [];
    of = null;
    kept = new Set();
    last = null;
}

function take(command) {
    if (typeof command.id !== "string" || !Array.isArray(command.segments)) return;
    const next = command.segments.slice(0, SEGMENTS_MAX).filter((pair) =>
        Array.isArray(pair) && pair.length === 2 && pair.every(Number.isFinite) && pair[0] >= 0 && pair[0] < pair[1]);
    // The same answer again keeps what the person took back.
    if (command.id !== of || JSON.stringify(next) !== JSON.stringify(segments)) {
        forget();
        of = command.id;
        segments = next;
    }
    skip();
}

function undo() {
    const video = player();
    if (!video || !last || of !== watching()) return;
    kept.add(last.index);
    video.currentTime = last.start;
    last = null;
}

// The one door in: a JSON string Berilo wrote.
function receive(text) {
    if (typeof text !== "string" || text.length > COMMAND_MAX) return;
    let command;
    try {
        command = JSON.parse(text);
    } catch {
        return;
    }
    if (command?.op === "skip") take(command);
    else if (command?.op === "undo") undo();
    else if (command?.op === "stop") forget();
    else if (command?.op === "check") {
        said = null;
        look();
    }
}

function start() {
    hear(receive);
    // Media events do not bubble: taken on their way down.
    for (const name of ["durationchange", "loadedmetadata"]) document.addEventListener(name, look, true);
    document.addEventListener("timeupdate", () => {
        look();
        skip();
    }, true);
    // The site moves between videos without a new document.
    document.addEventListener("yt-navigate-finish", look, true);
    look();
}
