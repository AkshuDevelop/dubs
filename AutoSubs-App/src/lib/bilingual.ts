/**
 * Bilingual / Dual-Line Subtitle helpers for DUBS.
 * Supports stacked dual-line captions inside one Resolve clip or exporting
 * primary and secondary tracks separately.
 */

export interface BilingualStyle {
  enabled: boolean;
  secondaryScale: number; // Relative to primary font size, e.g. 0.75
  secondaryColor: string; // Hex color, e.g. "#E5E7EB"
  verticalGap: number; // Relative spacing multiplier
  mode: "stacked" | "two-tracks";
}

export const DEFAULT_BILINGUAL_STYLE: BilingualStyle = {
  enabled: false,
  secondaryScale: 0.78,
  secondaryColor: "#E5E7EB",
  verticalGap: 0.15,
  mode: "stacked",
};

/** Combines primary and optional secondary translation text for dual-line display. */
export function formatBilingualCueText(
  primary: string,
  secondary?: string,
  enabled = true,
): string {
  const p = primary.trim();
  const s = secondary?.trim() ?? "";
  if (!enabled || !s) return p;
  return p ? `${p}\n${s}` : s;
}

/** Splits a bilingual cue list into separate primary & secondary subtitle arrays. */
export function splitBilingualTracks<T extends { text: string; secondaryText?: string }>(
  cues: ReadonlyArray<T>,
): { primary: Array<Omit<T, "secondaryText">>; secondary: Array<Omit<T, "secondaryText">> } {
  const primary: Array<Omit<T, "secondaryText">> = [];
  const secondary: Array<Omit<T, "secondaryText">> = [];
  for (const cue of cues) {
    const { secondaryText, ...rest } = cue;
    primary.push(rest);
    if (secondaryText && secondaryText.trim()) {
      secondary.push({ ...rest, text: secondaryText.trim() });
    }
  }
  return { primary, secondary };
}
