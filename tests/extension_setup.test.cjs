const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

for (const browser of ["chrome", "firefox"]) {
  test(browser + " setup, update and toolbar behavior", async () => {
    const dir = path.join(__dirname, "..", "extension-" + browser);
    const manifest = JSON.parse(fs.readFileSync(path.join(dir, "manifest.json")));
    assert.match(manifest.description, /Requires .*desktop app/);
    const opened = [];
    const requests = [];
    let online = false;
    const event = () => ({ addListener(fn) { this.listener = fn; } });
    const chrome = {
      runtime: { onStartup: event(), onInstalled: event(), onMessage: event() },
      tabs: { create: ({url}) => opened.push(url) },
      action: { onClicked: event(), setIcon() {}, setTitle() {} },
      alarms: { create() {}, onAlarm: event() },
      downloads: { onCreated: event(), onDeterminingFilename: event() },
      contextMenus: { removeAll(fn) { fn(); }, create() {}, onClicked: event() },
    };
    vm.runInNewContext(fs.readFileSync(path.join(dir, "background.js"), "utf8"), {
      chrome, URL, AbortController, setTimeout, clearTimeout, setInterval() {},
      fetch: async (url, opts) => {
        requests.push([url, opts.method]);
        return { ok: online };
      },
    });
    const setup = "https://sidhartsami.github.io/getburst/welcome";
    chrome.runtime.onInstalled.listener({reason:"install"});
    chrome.runtime.onInstalled.listener({reason:"update"});
    assert.deepEqual(opened, [setup]);
    await chrome.action.onClicked.listener();
    assert.deepEqual(opened, [setup, setup]);
    online = true;
    await chrome.action.onClicked.listener();
    assert.equal(opened.length, 2);
    assert.deepEqual(requests.at(-1), ["http://127.0.0.1:59284/show", "POST"]);
  });
}
