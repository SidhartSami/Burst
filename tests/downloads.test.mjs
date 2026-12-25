import test from "node:test";
import assert from "node:assert/strict";
import { matchingBatchIndices, sharedInterfaceIps } from "../frontend/src/utils/downloads.js";

test("batch filtering preserves source rows with repeated URLs", () => {
  const files = [
    { filename: "a", url: "https://site/A.zip" },
    { filename: "b", url: "https://site/B.zip" },
    { filename: "Copy", url: "https://site/A.zip" },
  ];
  assert.deepEqual(matchingBatchIndices(files, ""), [0, 1, 2]);
  assert.deepEqual(matchingBatchIndices(files, "COPY"), [2]);
  assert.deepEqual(matchingBatchIndices(files, "a.ZIP"), [0, 2]);
  assert.deepEqual(matchingBatchIndices(files, "missing"), []);
});

test("only active, downloading interfaces count towards sharing", () => {
  const torrent = { type: "torrent", status: "downloading", interface_ips: ["a", "b", "c", "d"] };
  const statuses = {
    torrent, inactive: torrent, paused: { ...torrent, status: "paused" },
    http: { status: "downloading", interfaces: {
      a: { ip_address: "a", status: "downloading" },
      b: { ip_address: "b", status: "excluded" },
      c: { ip_address: "c", status: "cancelled" },
      d: { ip_address: "d", status: "disconnected" },
    } },
  };
  assert.deepEqual(sharedInterfaceIps(statuses, ["missing", "torrent", "torrent", "paused", "http"]), new Set(["a"]));
});
