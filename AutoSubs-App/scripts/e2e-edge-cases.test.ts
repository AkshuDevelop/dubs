import assert from "node:assert/strict";
import test from "node:test";
import { stripFillers } from "../src/lib/filler-detector.ts";
import { autoBalanceLines } from "../src/lib/cps-utils.ts";
import { importPresetPack } from "../src/lib/style-cascade.ts";

test("filler detector enforces strict word boundaries and empty-cue pruning", () => {
  assert.equal(stripFillers("umbrella likely slike"), "umbrella likely slike");
  const cleaned = stripFillers("Um, hello");
  assert.match(cleaned, /hello/i);
  assert.equal(stripFillers("um uh").trim(), "");
});

test("CPS auto-balancer handles ultra-long URLs and CJK strings without looping", () => {
  const url = "https://example.com/" + "a".repeat(120);
  const urlRes = autoBalanceLines(url);
  assert.ok(urlRes.includes("https://example.com/"));

  const cjk = "こんにちは世界これはテストの字幕です非常に長い文章です";
  const cjkRes = autoBalanceLines(cjk);
  assert.ok(cjkRes.length >= cjk.length);
});

test("preset pack import rejects malformed JSON and missing fields", () => {
  assert.throws(() => importPresetPack("{not-json"));
  assert.throws(() => importPresetPack(JSON.stringify({})));
  assert.throws(() =>
    importPresetPack(JSON.stringify({ __proto__: { polluted: true }, presets: "nope" })),
  );
  assert.equal(({} as Record<string, unknown>).polluted, undefined);
});
