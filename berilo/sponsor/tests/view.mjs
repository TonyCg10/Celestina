// The script of `berilo_sponsor::script` run whole on a made-up watch page; the case named on the command line checks what it did.
// Usage: node view.mjs SCRIPT CASE.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import vm from "node:vm";

const source = readFileSync(process.argv[2], "utf8");
const ID = "dQw4w9WgXcQ";

function run(hostname = "www.youtube.com") {
    const listeners = new Map();
    const advert = {on: false};
    const video = {
        duration: 200,
        currentTime: 0,
        closest: () => ({classList: {contains: () => advert.on}}),
        getBoundingClientRect: () => ({left: 100, top: 50, width: 500, height: 250}),
    };
    const reports = [];
    const location = {protocol: "https:", hostname, pathname: "/watch", search: `?v=${ID}`};
    const window = {innerWidth: 1000, innerHeight: 500};
    window.top = window;
    const context = {
        window,
        location,
        reports,
        URLSearchParams,
        document: {
            querySelector: () => video,
            addEventListener: (name, take) => listeners.set(name, take),
        },
    };
    context.globalThis = context;
    vm.runInNewContext(source, context);
    const fire = (name) => listeners.get(name)?.({isTrusted: true});
    const send = (command) => context.command(JSON.stringify(command));
    const at = (time) => {
        video.currentTime = time;
        fire("timeupdate");
        return video.currentTime;
    };
    return {video, advert, reports, location, context, fire, send, at};
}

const cases = {
    it_reports_the_video_once() {
        const page = run();
        page.fire("durationchange");
        page.at(1);
        assert.deepEqual(page.reports, [`video ${ID} 200`]);
        page.send({op: "check"});
        assert.equal(page.reports.length, 2);
    },
    it_skips_and_goes_back() {
        const page = run();
        page.send({op: "skip", id: ID, segments: [[10, 48], [90, 80], ["1", 2]]});
        assert.equal(page.at(5), 5);
        assert.equal(page.at(10.1), 48);
        assert.equal(page.reports.at(-1), "skipped 38 0.1000 0.1000 0.5000 0.5000");
        page.send({op: "undo"});
        assert.equal(page.video.currentTime, 10);
        assert.equal(page.at(12), 12);
        // The same answer again does not take the choice back.
        page.send({op: "skip", id: ID, segments: [[10, 48]]});
        assert.equal(page.video.currentTime, 12);
        page.send({op: "stop"});
        assert.equal(page.at(20), 20);
    },
    an_advert_and_another_video_are_left() {
        const page = run();
        page.send({op: "skip", id: ID, segments: [[2, 30]]});
        page.advert.on = true;
        assert.equal(page.at(5), 5);
        page.advert.on = false;
        page.location.search = "?v=aaaaaaaaaaa";
        assert.equal(page.at(5), 5);
        assert.equal(page.reports.at(-1), "video aaaaaaaaaaa 200");
        page.location.pathname = "/";
        page.send({op: "check"});
        assert.equal(page.reports.length, 2);
    },
    another_site_gets_nothing() {
        const page = run("www.youtube.com.example");
        assert.equal(page.context.command, undefined);
        assert.deepEqual(page.reports, []);
    },
};

cases[process.argv[3]]();
