import assert from "node:assert/strict";
import test from "node:test";
import { BUILT_IN_PRESETS, DEFAULT_PRESET_ID, PRESET_CATEGORIES } from "../src/presets/built-in-presets.ts";
import {
  exportPresetPack,
  importPresetPack,
  resolveSegmentStyle,
} from "../src/lib/style-cascade.ts";

const FORBIDDEN_MACOS_FONTS = new Set(["Chalkboard", "Menlo", "Arial Rounded MT Bold"]);

test("ships at least 28 cross-platform built-in presets across all 5 categories", () => {
  assert.ok(BUILT_IN_PRESETS.length >= 28, `expected >=28 presets, got ${BUILT_IN_PRESETS.length}`);
  assert.equal(
    new Set(BUILT_IN_PRESETS.map((p) => p.id)).size,
    BUILT_IN_PRESETS.length,
    "preset IDs must be unique",
  );
  assert.ok(
    BUILT_IN_PRESETS.some((p) => p.id === DEFAULT_PRESET_ID),
    "DEFAULT_PRESET_ID must exist in BUILT_IN_PRESETS",
  );
  for (const cat of PRESET_CATEGORIES) {
    assert.ok(
      BUILT_IN_PRESETS.some((p) => p.category === cat),
      `category '${cat}' must have presets`,
    );
  }
});

test("zero macOS-only fonts remain in built-in presets", () => {
  for (const preset of BUILT_IN_PRESETS) {
    const font = String(preset.macroSettings.Font ?? "");
    assert.ok(
      !FORBIDDEN_MACOS_FONTS.has(font),
      `preset '${preset.id}' uses forbidden macOS-only font '${font}'`,
    );
  }
});

test("resolveSegmentStyle obeys Segment -> Speaker -> Global cascade", () => {
  const global = BUILT_IN_PRESETS[0];
  const speakerPreset = BUILT_IN_PRESETS[1];
  const segmentPreset = BUILT_IN_PRESETS[2];

  const rGlobal = resolveSegmentStyle({}, undefined, global, BUILT_IN_PRESETS);
  assert.equal(rGlobal.source, "global");
  assert.equal(rGlobal.presetId, global.id);

  const rSpeaker = resolveSegmentStyle(
    {},
    { presetId: speakerPreset.id },
    global,
    BUILT_IN_PRESETS,
  );
  assert.equal(rSpeaker.source, "speaker");
  assert.equal(rSpeaker.presetId, speakerPreset.id);

  const rSegment = resolveSegmentStyle(
    { presetId: segmentPreset.id, styleOverrides: { TextSize: 0.095 } },
    { presetId: speakerPreset.id },
    global,
    BUILT_IN_PRESETS,
  );
  assert.equal(rSegment.source, "segment");
  assert.equal(rSegment.presetId, segmentPreset.id);
  assert.equal(rSegment.macroSettings.TextSize, 0.095);
});

test("exportPresetPack and importPresetPack round-trip cleanly", () => {
  const json = exportPresetPack(BUILT_IN_PRESETS.slice(0, 2));
  const imported = importPresetPack(json);
  assert.equal(imported.length, 2);
  assert.equal(imported[0].builtIn, false);
  assert.equal(imported[0].name, BUILT_IN_PRESETS[0].name);
});
