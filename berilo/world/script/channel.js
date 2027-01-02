// The channel every script of Berilo's isolated world shares: words out through the one binding, commands in through the one receiver.
// Placed by src/script.rs before each script, in a function scope with
// `RECEIVER` in it; the first one in a document sets it up. CEF puts the
// binding in late and no script can see it arrive, so Berilo calls `greet`
// after each navigation: the document says hello, and gets nothing until then.
if (!globalThis.beriloChannel) {
    const WAITING_MAX = 64;
    const URL_MAX = 4096;
    const token = Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");
    const begun = new Set();
    const ears = new Map();
    const waiting = [];
    let post = null;
    const send = (message) => {
        const text = JSON.stringify(message);
        if (post) post(text);
        else if (waiting.length < WAITING_MAX) waiting.push(text);
    };
    const channel = {
        begin: (feature) => !begun.has(feature) && Boolean(begun.add(feature)),
        say: (from, text) => send({kind: "say", from, text: String(text)}),
        hear: (feature, take) => void ears.set(feature, take),
        greet: () => {
            if (typeof globalThis.beriloPost !== "function") return;
            post = globalThis.beriloPost;
            send({kind: "hello", document: token, top: window === window.top, url: location.href.slice(0, URL_MAX)});
            for (const text of waiting.splice(0)) post(text);
        },
    };
    Object.defineProperty(globalThis, "beriloChannel", {value: Object.freeze(channel)});
    Object.defineProperty(globalThis, RECEIVER, {value: (text) => {
        const message = JSON.parse(text);
        ears.get(message.to)?.(message.text);
    }});
}
