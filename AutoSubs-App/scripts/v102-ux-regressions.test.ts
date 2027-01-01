import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {
  classifyAspectRatio,
  getAspectDefaults,
  getAspectDefaultsForDimensions,
  formatAspectPill,
  safeMarginStyle,
} from "../src/lib/project-aspect.ts";
import { wrapToSafeMargin } from "../src/lib/cps-utils.ts";
import { BUILT_IN_PRESETS } from "../src/presets/built-in-presets.ts";

test("classifies 9:16, 16:9, 1:1, and 4:5 aspect ratios accurately", () => {
  assert.equal(classifyAspectRatio(1080, 1920), "vertical_9_16");
  assert.equal(classifyAspectRatio(1920, 1080), "landscape_16_9");
  assert.equal(classifyAspectRatio(1080, 1080), "square_1_1");
  assert.equal(classifyAspectRatio(1080, 1350), "portrait_4_5");
});

test("derives safe-margin and line-length defaults per aspect ratio", () => {
  const vertical = getAspectDefaults("vertical_9_16");
  assert.equal(vertical.label, "9:16 Vertical");
  assert.equal(vertical.maxCharsPerLine, 20);
  assert.equal(vertical.maxLines, 2);
  assert.equal(vertical.safeMarginPct, 11);

  const landscape = getAspectDefaults("landscape_16_9");
  assert.equal(landscape.label, "16:9 Landscape");
  assert.equal(landscape.maxCharsPerLine, 40);
  assert.equal(landscape.maxLines, 2);
  assert.equal(landscape.safeMarginPct, 8);

  const square = getAspectDefaultsForDimensions(1080, 1080);
  assert.equal(square.maxCharsPerLine, 28);
  assert.equal(square.maxLines, 2);
  assert.equal(square.safeMarginPct, 10);

  const portrait = getAspectDefaultsForDimensions(1080, 1350);
  assert.equal(portrait.maxCharsPerLine, 28);
  assert.equal(portrait.maxLines, 2);
  assert.equal(portrait.safeMarginPct, 10);
});

test("formats aspect-ratio pill and safe-margin CSS correctly", () => {
  assert.equal(
    formatAspectPill({ width: 1080, height: 1920, fps: 30 }),
    "9:16 Vertical • 1080×1920 • 30 fps",
  );
  assert.equal(
    formatAspectPill({ width: 1920, height: 1080, fps: 24 }),
    "16:9 Landscape • 1920×1080 • 24 fps",
  );

  const verticalCss = safeMarginStyle("vertical_9_16");
  assert.equal(verticalCss.paddingLeft, "11%");
  assert.equal(verticalCss.paddingRight, "11%");
  assert.equal(verticalCss.overflowWrap, "break-word");
});

test("wrapToSafeMargin enforces hard character limit per line", () => {
  const wrapped = wrapToSafeMargin("Your story starts right here today", 20, 2);
  const lines = wrapped.split("\n");
  assert.ok(lines.length <= 2, `expected <= 2 lines, got ${lines.length}`);
  for (const line of lines) {
    assert.ok(line.length <= 20, `line exceeded 20 chars: "${line}"`);
  }

  const longWord = wrapToSafeMargin("supercalifragilisticexpialidocious", 12, 3);
  for (const line of longWord.split("\n")) {
    assert.ok(line.length <= 12, `long word line exceeded 12 chars: "${line}"`);
  }
});

test("all 28 built-in caption presets are present", () => {
  assert.equal(BUILT_IN_PRESETS.length, 28);
  const ids = new Set(BUILT_IN_PRESETS.map((p) => p.id));
  assert.equal(ids.size, 28, "preset IDs must be unique");
});

test("mandatory review gate disables auto-send to Resolve timeline", () => {
  const root = path.resolve(import.meta.dirname, "..");
  const ctxSrc = fs.readFileSync(
    path.join(root, "src/contexts/TranscriptionRunContext.tsx"),
    "utf8",
  );
  assert.match(ctxSrc, /export\s+const\s+AUTO_SEND_TO_TIMELINE\s*=\s*false\b/);
  assert.doesNotMatch(ctxSrc, /AddSubtitles\s*\(/);
  assert.doesNotMatch(ctxSrc, /pushToTimeline\s*\(/);

  const paneSrc = fs.readFileSync(
    path.join(root, "src/components/panes/subtitles/subtitles-pane.tsx"),
    "utf8",
  );
  assert.match(paneSrc, /Send to DaVinci Resolve Timeline/);
  assert.match(paneSrc, /Update Existing Clips/);
});
