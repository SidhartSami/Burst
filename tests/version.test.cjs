const {test} = require("node:test");
const assert = require("node:assert/strict");
const {readFileSync} = require("node:fs");
const {resolve} = require("node:path");

const read = path => readFileSync(resolve(__dirname, "..", path), "utf8");
test("All desktop packages use the same major.minor.patch version", () => {
  const version = read("Cargo.toml").match(/^version = "([^"]+)"/m)[1];
  assert.match(version, /^(0|[1-9][0-9]*)[.](0|[1-9][0-9]*)[.](0|[1-9][0-9]*)$/);
  assert.equal(JSON.parse(read("frontend/package.json")).version, version);
  const lock = JSON.parse(read("frontend/package-lock.json"));
  assert.equal(lock.version, version);
  assert.equal(lock.packages[""].version, version);
  assert.ok(read("installer.iss").includes('#define BurstVersion "' + version + '"'));
  assert.ok(read(".github/workflows/build-mac.yml").includes(
    "<key>CFBundleShortVersionString</key><string>" + version + "</string>"
  ));
});
