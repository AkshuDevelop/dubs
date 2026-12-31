import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  BUILT_IN_PRESETS,
  DEFAULT_PRESET_ID,
  PRESET_CATEGORIES,
} from "../src/presets/built-in-presets.ts";
import {
  exportPresetPack,
  importPresetPack,
  resolveSegmentStyle,
} from "../src/lib/style-cascade.ts";
import {
  buildResolveMarkers,
  detectFillers,
  detectSilenceGaps,
  stripFillers,
} from "../src/lib/filler-detector.ts";
import {
  formatBilingualCueText,
  splitBilingualTracks,
} from "../src/lib/bilingual.ts";
import {
  applyBrandDictionary,
  autoBalanceLines,
  calculateCps,
  isOverCps,
} from "../src/lib/cps-utils.ts";
import {
  classifyHardwareFit,
  hardwareFitLabel,
  type HardwareProfile,
} from "../src/lib/hardware-fit.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.join(here, "..");
const publicDir = path.join(appRoot, "public");
const localesDir = path.join(appRoot, "src", "i18n", "locales");
const EXPECTED_LOCALES = ["de", "en", "es", "fr", "ja", "ko", "ru", "zh"] as const;

interface ManifestEntry {
  id: string;
  engine: string;
  bundled?: boolean;
  ui: {
    size: string;
    ramMb?: number;
    image: string;
    accuracy?: number | null;
    speed?: number | null;
    bestFor?: string[];
    languageSupport:
      | { kind: "multilingual" }
      | { kind: "single_language"; language: string }
      | { kind: "restricted"; languages: string[]; autoDetect?: boolean };
  };
  info?: {
    displayName?: string;
    bestFor?: string;
  };
}

interface ManifestFile {
  models: ManifestEntry[];
  diarize: { id: string; ui: { image: string } };
  diarizeSortformer: { id: string; ui: { image: string } };
  aligner: { id: string; ui: { image: string } };
}

const manifest: ManifestFile = JSON.parse(
  fs.readFileSync(path.join(appRoot, "models.json"), "utf8"),
);
const modelsSource = fs.readFileSync(
  path.join(appRoot, "src", "lib", "models.ts"),
  "utf8",
);

function i18nBase(id: string): string {
  return id.replace(/[.:-]/g, "_");
}

function lookupTranslation(
  dict: Record<string, unknown>,
  key: string,
): string {
  const parts = key.split(".");
  let cursor: unknown = dict;
  for (const part of parts) {
    if (cursor && typeof cursor === "object" && part in cursor) {
      cursor = (cursor as Record<string, unknown>)[part];
    } else {
      return key;
    }
  }
  return typeof cursor === "string" ? cursor : key;
}

function resolveModelName(
  entry: ManifestEntry,
  localeDict: Record<string, unknown>,
): string {
  const key = `models.${i18nBase(entry.id)}.label`;
  const translated = lookupTranslation(localeDict, key);
  if (translated && translated !== key && !translated.endsWith(".label")) {
    return translated;
  }
  return entry.info?.displayName ?? entry.id;
}

function resolveModelDescription(
  entry: ManifestEntry,
  localeDict: Record<string, unknown>,
): string {
  const key = `models.${i18nBase(entry.id)}.description`;
  const translated = lookupTranslation(localeDict, key);
  if (
    translated &&
    translated !== key &&
    !translated.endsWith(".description")
  ) {
    return translated;
  }
  return entry.info?.bestFor ?? "";
}

function compareModelsMirror(
  a: { value: string; accuracy: number | null; speed: number | null; ramMb: number; bestFor: string[] },
  b: { value: string; accuracy: number | null; speed: number | null; ramMb: number; bestFor: string[] },
  language: string,
  sort: "recommended" | "accuracy" | "speed" = "recommended",
): number {
  const proven = (m: typeof a) =>
    language !== "auto" && m.bestFor.includes(language) ? 1 : 0;
  const combinedScore = (m: typeof a) =>
    (m.accuracy ?? 0) * 0.6 + (m.speed ?? 0) * 0.4;

  const keys =
    sort === "speed"
      ? [
          (m: typeof a) => -(m.speed ?? 0),
          (m: typeof a) => -proven(m),
          (m: typeof a) => -(m.accuracy ?? 0),
          (m: typeof a) => m.ramMb,
        ]
      : sort === "accuracy"
        ? [
            (m: typeof a) => -(m.accuracy ?? 0),
            (m: typeof a) => -proven(m),
            (m: typeof a) => -(m.speed ?? 0),
            (m: typeof a) => m.ramMb,
          ]
        : [
            (m: typeof a) => -combinedScore(m),
            (m: typeof a) => -proven(m),
            (m: typeof a) => -(m.accuracy ?? 0),
            (m: typeof a) => -(m.speed ?? 0),
            (m: typeof a) => m.ramMb,
          ];

  for (const key of keys) {
    const diff = key(a) - key(b);
    if (diff !== 0) return diff;
  }
  return a.value.localeCompare(b.value);
}

function defaultBestFor(support: ManifestEntry["ui"]["languageSupport"]): string[] {
  switch (support.kind) {
    case "single_language":
      return [support.language];
    case "restricted":
      return support.languages;
    default:
      return [];
  }
}

test("all 52 models resolve cleanly across all 8 locales with zero raw keys or colon collisions", () => {
  assert.equal(manifest.models.length, 52, "expected 52 models in models.json");
  assert.match(
    modelsSource,
    /id\.replace\(\/\[\.:-\]\/g,\s*"_"\)/,
    "i18nBase must sanitize dots, colons, and hyphens",
  );
  assert.match(
    modelsSource,
    /MANIFEST_INFO_BY_ID\.get\(model\.value\)\?\.displayName/,
    "modelLabel must fall back to models.json info.displayName",
  );
  assert.match(
    modelsSource,
    /MANIFEST_INFO_BY_ID\.get\(model\.value\)\?\.bestFor/,
    "modelDescription must fall back to models.json info.bestFor",
  );

  for (const locale of EXPECTED_LOCALES) {
    const file = path.join(localesDir, locale, "translation.json");
    const dict = JSON.parse(fs.readFileSync(file, "utf8")) as Record<string, unknown>;

    for (const entry of manifest.models) {
      const keyBase = i18nBase(entry.id);
      assert.ok(
        !keyBase.includes(":"),
        `[${locale}] model i18n key base contains colon namespace separator: ${keyBase}`,
      );

      const label = resolveModelName(entry, dict);
      assert.ok(label.trim().length > 0, `[${locale}] empty label for ${entry.id}`);
      assert.ok(
        !label.startsWith("models.") && !label.endsWith(".label"),
        `[${locale}] raw i18n label leaked for ${entry.id}: ${label}`,
      );
      assert.ok(
        !label.includes("tinyasr:") && !label.includes(":label"),
        `[${locale}] colon namespace collision in label for ${entry.id}: ${label}`,
      );

      const description = resolveModelDescription(entry, dict);
      assert.ok(
        description.trim().length > 0,
        `[${locale}] empty description for ${entry.id}`,
      );
      assert.ok(
        !description.startsWith("models.") && !description.endsWith(".description"),
        `[${locale}] raw i18n description leaked for ${entry.id}: ${description}`,
      );
    }
  }
});

test("every model image and auxiliary model image exists in AutoSubs-App/public/", () => {
  for (const entry of manifest.models) {
    assert.ok(entry.ui.image, `model ${entry.id} missing ui.image`);
    const imagePath = path.join(publicDir, entry.ui.image);
    assert.ok(
      fs.existsSync(imagePath),
      `missing model image for ${entry.id}: public/${entry.ui.image}`,
    );
  }
  for (const aux of [manifest.diarize, manifest.diarizeSortformer, manifest.aligner]) {
    assert.ok(aux.ui.image, `aux model ${aux.id} missing ui.image`);
    const imagePath = path.join(publicDir, aux.ui.image);
    assert.ok(
      fs.existsSync(imagePath),
      `missing aux model image for ${aux.id}: public/${aux.ui.image}`,
    );
  }
});

test("compareModels('recommended') ranks by accuracy*0.6 + speed*0.4", () => {
  assert.match(
    modelsSource,
    /const\s+combinedScore\s*=\s*\(m:\s*Model\)\s*=>\s*\(m\.accuracy\s*\?\?\s*0\)\s*\*\s*0\.6\s*\+\s*\(m\.speed\s*\?\?\s*0\)\s*\*\s*0\.4/,
    "src/lib/models.ts must compute combinedScore as accuracy*0.6 + speed*0.4",
  );
  assert.match(
    modelsSource,
    /\(m\)\s*=>\s*-combinedScore\(m\)/,
    "recommended sort must lead with descending combinedScore",
  );

  // Synthetic check: balanced fast model (4*0.6 + 5*0.4 = 4.4) outranks slow top-accuracy (5*0.6 + 3*0.4 = 4.2)
  const balanced = { value: "balanced", accuracy: 4, speed: 5, ramMb: 512, bestFor: ["en"] };
  const slowHeavy = { value: "slow-heavy", accuracy: 5, speed: 3, ramMb: 4096, bestFor: ["en"] };
  const weak = { value: "weak", accuracy: 2, speed: 4, ramMb: 256, bestFor: [] };
  const rankedSynthetic = [weak, slowHeavy, balanced].sort((a, b) =>
    compareModelsMirror(a, b, "en", "recommended"),
  );
  assert.deepEqual(
    rankedSynthetic.map((m) => m.value),
    ["balanced", "slow-heavy", "weak"],
  );

  // Real manifest check: monotonic non-increasing combined score
  const comparable = manifest.models.map((m) => ({
    value: m.id,
    accuracy: m.ui.accuracy ?? null,
    speed: m.ui.speed ?? null,
    ramMb: m.ui.ramMb ?? 0,
    bestFor: m.ui.bestFor ?? defaultBestFor(m.ui.languageSupport),
  }));
  const rankedEn = [...comparable].sort((a, b) =>
    compareModelsMirror(a, b, "en", "recommended"),
  );
  for (let i = 1; i < rankedEn.length; i++) {
    const prev = (rankedEn[i - 1].accuracy ?? 0) * 0.6 + (rankedEn[i - 1].speed ?? 0) * 0.4;
    const curr = (rankedEn[i].accuracy ?? 0) * 0.6 + (rankedEn[i].speed ?? 0) * 0.4;
    assert.ok(
      prev + 1e-9 >= curr,
      `non-monotonic recommended order: ${rankedEn[i - 1].value} (${prev}) before ${rankedEn[i].value} (${curr})`,
    );
  }
});

test("theme defaults to dark mode in App.tsx and Sun/Moon toggle exists in settings-actions.tsx", () => {
  const appSource = fs.readFileSync(path.join(appRoot, "src", "App.tsx"), "utf8");
  assert.match(
    appSource,
    /<ThemeProvider[^>]*defaultTheme=["']dark["']/,
    "App.tsx must default ThemeProvider to dark mode",
  );

  const settingsActionsSource = fs.readFileSync(
    path.join(appRoot, "src", "components", "panes", "setup", "settings-actions.tsx"),
    "utf8",
  );
  assert.match(settingsActionsSource, /\bSun\b/, "settings-actions.tsx must render Sun icon");
  assert.match(settingsActionsSource, /\bMoon\b/, "settings-actions.tsx must render Moon icon");
  assert.match(
    settingsActionsSource,
    /setTheme\(\s*isDark\s*\?\s*["']light["']\s*:\s*["']dark["']\s*\)/,
    "settings-actions.tsx must toggle between dark and light themes",
  );
});

test("zero stale Resolve AutoSubs script hints remain across all 8 locales", () => {
  const actualLocales = fs.readdirSync(localesDir).sort();
  assert.deepEqual(actualLocales, [...EXPECTED_LOCALES]);

  const forbidden = [
    /Open AutoSubs in Resolve/i,
    /Scripts\s*[›→>]\s*AutoSubs/i,
    /Scripts\/Utility\/AutoSubs/i,
  ];

  for (const locale of EXPECTED_LOCALES) {
    const raw = fs.readFileSync(
      path.join(localesDir, locale, "translation.json"),
      "utf8",
    );
    for (const pattern of forbidden) {
      assert.ok(
        !pattern.test(raw),
        `[${locale}] contains stale Resolve hint matching ${pattern}`,
      );
    }
    const dict = JSON.parse(raw) as {
      gettingStarted: { resolveNote: { autosubs: string } };
      titlebar: { resolve: { tooltip: { openResolve: string } } };
    };
    assert.equal(
      dict.gettingStarted.resolveNote.autosubs,
      "DUBS",
      `[${locale}] gettingStarted.resolveNote.autosubs must be DUBS`,
    );
    const tip = dict.titlebar.resolve.tooltip.openResolve;
    assert.ok(
      tip.includes("DUBS"),
      `[${locale}] titlebar.resolve.tooltip.openResolve must reference DUBS: ${tip}`,
    );
    assert.ok(
      tip.length <= 60,
      `[${locale}] titlebar.resolve.tooltip.openResolve exceeds 60 chars (${tip.length}): ${tip}`,
    );
  }
});

test("presets, style cascade, filler detector, bilingual, CPS, and hardware fit invariants", () => {
  // 28+ built-in presets across all 5 categories, no macOS-only fonts
  assert.ok(BUILT_IN_PRESETS.length >= 28);
  assert.equal(new Set(BUILT_IN_PRESETS.map((p) => p.id)).size, BUILT_IN_PRESETS.length);
  assert.ok(BUILT_IN_PRESETS.some((p) => p.id === DEFAULT_PRESET_ID));
  for (const category of PRESET_CATEGORIES) {
    assert.ok(BUILT_IN_PRESETS.some((p) => p.category === category));
  }
  const forbiddenFonts = new Set(["Chalkboard", "Menlo", "Arial Rounded MT Bold"]);
  for (const preset of BUILT_IN_PRESETS) {
    assert.ok(!forbiddenFonts.has(String(preset.macroSettings.Font ?? "")));
  }

  // Style cascade & pack round-trip
  const [globalPreset, speakerPreset, segmentPreset] = BUILT_IN_PRESETS;
  const cascaded = resolveSegmentStyle(
    { presetId: segmentPreset.id, styleOverrides: { TextSize: 0.088 } },
    { presetId: speakerPreset.id },
    globalPreset,
    BUILT_IN_PRESETS,
  );
  assert.equal(cascaded.source, "segment");
  assert.equal(cascaded.presetId, segmentPreset.id);
  assert.equal(cascaded.macroSettings.TextSize, 0.088);
  const pack = exportPresetPack(BUILT_IN_PRESETS.slice(0, 3));
  assert.equal(importPresetPack(pack).length, 3);

  // Filler detector & silence markers
  assert.equal(detectFillers("Uh, like, totally fine", ["totally"]).length, 3);
  assert.equal(stripFillers("Um, hello, uh world."), "hello, world.");
  assert.equal(
    detectSilenceGaps(
      [
        { start: 0, end: 1 },
        { start: 2.5, end: 3.5 },
      ],
      1.0,
    ).length,
    1,
  );
  const markers = buildResolveMarkers([
    { start: 0, end: 1, text: "Um start" },
    { start: 2.5, end: 3.5, text: "End" },
  ]);
  assert.deepEqual(
    markers.map((m) => m.name),
    ["Filler", "Silence"],
  );

  // Bilingual helpers
  assert.equal(formatBilingualCueText("One", "Uno", true), "One\nUno");
  assert.equal(formatBilingualCueText("One", "Uno", false), "One");
  const split = splitBilingualTracks([
    { id: 1, text: "One", secondaryText: "Uno" },
    { id: 2, text: "Two" },
  ]);
  assert.equal(split.primary.length, 2);
  assert.equal(split.secondary.length, 1);

  // CPS helpers & brand dictionary
  assert.ok(calculateCps("12345678901234567890", 0, 1) === 20);
  assert.equal(isOverCps("123456789012345678901", 0, 1, 20), true);
  assert.equal(autoBalanceLines("Fast offline subtitles for Resolve", 2).split("\n").length, 2);
  assert.equal(
    applyBrandDictionary("try dubs inside resolve", [
      { find: "dubs", replace: "DUBS" },
      { find: "resolve", replace: "Resolve" },
    ]),
    "try DUBS inside Resolve",
  );

  // Hardware fit invariants across all real manifest ramMb values
  const laptop: HardwareProfile = {
    totalRamMb: 8192,
    availableRamMb: 4096,
    cpuCores: 8,
    hasAvx2: true,
    hasAvx512: false,
    hasNeon: false,
    hasGpuAccel: false,
  };
  const workstation: HardwareProfile = {
    ...laptop,
    totalRamMb: 32768,
    availableRamMb: 24576,
    hasGpuAccel: true,
  };
  for (const entry of manifest.models) {
    const ramMb = entry.ui.ramMb ?? 0;
    const fitLaptop = classifyHardwareFit(ramMb, laptop);
    const fitWorkstation = classifyHardwareFit(ramMb, workstation);
    assert.ok(hardwareFitLabel(fitLaptop).length > 0);
    assert.ok(hardwareFitLabel(fitWorkstation).length > 0);
  }
  assert.equal(classifyHardwareFit(256, laptop), "instant");
  assert.equal(classifyHardwareFit(256, workstation), "instant");
});
