import assert from "node:assert/strict";
import test from "node:test";
import {
  buildResolveMarkers,
  detectFillers,
  detectSilenceGaps,
  stripFillers,
} from "../src/lib/filler-detector.ts";
import { formatBilingualCueText, splitBilingualTracks } from "../src/lib/bilingual.ts";
import {
  applyBrandDictionary,
  autoBalanceLines,
  calculateCps,
  isOverCps,
} from "../src/lib/cps-utils.ts";
import { classifyHardwareFit, hardwareFitLabel } from "../src/lib/hardware-fit.ts";

test("detectFillers finds default and custom fillers", () => {
  const hits = detectFillers("Um, I think, like, actually it works", ["actually"]);
  assert.deepEqual(
    hits.map((h) => h.word.toLowerCase()),
    ["um", "like", "actually"],
  );
});

test("stripFillers removes fillers and cleans punctuation/spaces", () => {
  const cleaned = stripFillers("Um, basically we built DUBS, uh, fast.");
  assert.equal(cleaned, "we built DUBS, fast.");
});

test("detectSilenceGaps flags gaps exceeding threshold", () => {
  const gaps = detectSilenceGaps(
    [
      { start: 0, end: 1.0 },
      { start: 1.4, end: 2.0 },
      { start: 3.5, end: 4.5 },
    ],
    0.8,
  );
  assert.equal(gaps.length, 1);
  assert.equal(gaps[0].start, 2.0);
  assert.equal(gaps[0].end, 3.5);
});

test("buildResolveMarkers combines silence and filler markers sorted by time", () => {
  const markers = buildResolveMarkers([
    { start: 0, end: 1.0, text: "Um hello world" },
    { start: 2.5, end: 3.5, text: "Clean line" },
  ]);
  assert.equal(markers.length, 2);
  assert.equal(markers[0].name, "Filler");
  assert.equal(markers[1].name, "Silence");
});

test("bilingual formatting combines and splits tracks cleanly", () => {
  assert.equal(formatBilingualCueText("Hello", "Hola", true), "Hello\nHola");
  assert.equal(formatBilingualCueText("Hello", "Hola", false), "Hello");

  const { primary, secondary } = splitBilingualTracks([
    { id: 1, text: "Hello", secondaryText: "Hola" },
    { id: 2, text: "World" },
  ]);
  assert.equal(primary.length, 2);
  assert.equal(secondary.length, 1);
  assert.equal(secondary[0].text, "Hola");
});

test("CPS detector flags cues exceeding 20 chars/sec", () => {
  const fast = "This sentence is way too long for one second";
  assert.ok(calculateCps(fast, 0, 1) > 20);
  assert.equal(isOverCps(fast, 0, 1, 20), true);
  assert.equal(isOverCps("Short line", 0, 2, 20), false);
});

test("autoBalanceLines splits cleanly near midpoint", () => {
  const balanced = autoBalanceLines("Fast local subtitles for DaVinci Resolve", 2);
  const lines = balanced.split("\n");
  assert.equal(lines.length, 2);
  assert.ok(Math.abs(lines[0].length - lines[1].length) <= 8);
});

test("applyBrandDictionary applies ordered word-boundary replacements", () => {
  const out = applyBrandDictionary("Welcome to davinci subs with dubs", [
    { find: "davinci", replace: "DaVinci" },
    { find: "dubs", replace: "DUBS" },
  ]);
  assert.equal(out, "Welcome to DaVinci subs with DUBS");
});

test("classifyHardwareFit tags laptop and workstation tiers", () => {
  const laptop = {
    totalRamMb: 8192,
    availableRamMb: 4096,
    cpuCores: 8,
    hasAvx2: true,
    hasAvx512: false,
    hasNeon: false,
    hasGpuAccel: false,
  };
  assert.equal(classifyHardwareFit(256, laptop), "instant");
  assert.equal(classifyHardwareFit(5632, laptop), "heavy");
  assert.equal(hardwareFitLabel("heavy"), "Heavy for this PC");

  const workstation = { ...laptop, totalRamMb: 32768, hasGpuAccel: true };
  assert.equal(classifyHardwareFit(5632, workstation), "smooth");
});
