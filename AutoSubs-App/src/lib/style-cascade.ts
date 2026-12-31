/**
 * Mid-timeline style resolution cascade and JSON Preset Pack import/export.
 *
 * Cascade priority (highest to lowest):
 *   1. Segment override (`segment.presetId` + `segment.styleOverrides`)
 *   2. Speaker preset   (`speaker.presetId` + `speaker.styleOverrides`)
 *   3. Global timeline preset
 */

import type { CaptionPreset, MacroSettings, Speaker, Subtitle } from "@/types";

export interface ResolvedSegmentStyle {
  presetId: string;
  macroSettings: MacroSettings;
  source: "segment" | "speaker" | "global";
}

export function resolveSegmentStyle(
  segment: Pick<Subtitle, "presetId" | "styleOverrides">,
  speaker: Pick<Speaker, "presetId" | "styleOverrides"> | undefined,
  globalPreset: CaptionPreset,
  allPresets: ReadonlyArray<CaptionPreset>,
): ResolvedSegmentStyle {
  const findPreset = (id?: string) =>
    id ? allPresets.find((p) => p.id === id) : undefined;

  const segPreset = findPreset(segment.presetId);
  const spkPreset = findPreset(speaker?.presetId);

  if (segPreset || segment.styleOverrides) {
    const base = segPreset ?? spkPreset ?? globalPreset;
    return {
      presetId: base.id,
      macroSettings: { ...base.macroSettings, ...(speaker?.styleOverrides ?? {}), ...(segment.styleOverrides ?? {}) },
      source: "segment",
    };
  }

  if (spkPreset || speaker?.styleOverrides) {
    const base = spkPreset ?? globalPreset;
    return {
      presetId: base.id,
      macroSettings: { ...base.macroSettings, ...(speaker?.styleOverrides ?? {}) },
      source: "speaker",
    };
  }

  return {
    presetId: globalPreset.id,
    macroSettings: { ...globalPreset.macroSettings },
    source: "global",
  };
}

export interface PresetPack {
  format: "dubs-preset-pack";
  version: 1;
  exportedAt: string;
  presets: CaptionPreset[];
}

export function exportPresetPack(presets: ReadonlyArray<CaptionPreset>): string {
  const pack: PresetPack = {
    format: "dubs-preset-pack",
    version: 1,
    exportedAt: new Date().toISOString(),
    presets: presets.map((p) => ({ ...p, builtIn: false })),
  };
  return JSON.stringify(pack, null, 2);
}

export function importPresetPack(rawJson: string): CaptionPreset[] {
  const parsed = JSON.parse(rawJson) as Partial<PresetPack>;
  if (parsed.format !== "dubs-preset-pack" || !Array.isArray(parsed.presets)) {
    throw new Error("Invalid DUBS preset pack JSON.");
  }
  return parsed.presets
    .filter((p): p is CaptionPreset => Boolean(p && typeof p.id === "string" && typeof p.name === "string" && p.macroSettings))
    .map((p) => ({
      ...p,
      builtIn: false,
      updatedAt: new Date().toISOString(),
    }));
}
