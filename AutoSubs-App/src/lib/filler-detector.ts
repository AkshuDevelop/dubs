/**
 * Silence & Filler-Word Detector for DUBS.
 * Highlights configurable filler words, strips them cleanly, detects silence
 * gaps above a threshold, and prepares optional DaVinci Resolve cut markers.
 */

export const DEFAULT_FILLER_WORDS = [
  "um",
  "uh",
  "erm",
  "hmm",
  "like",
  "you know",
  "basically",
  "literally",
] as const;

export interface FillerMatch {
  word: string;
  start: number;
  end: number;
}

export interface SilenceGap {
  start: number;
  end: number;
  duration: number;
}

export interface ResolveMarkerPayload {
  timeSec: number;
  color: "Red" | "Yellow";
  name: string;
  note: string;
}

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function buildFillerRegex(customWords: string[] = []): RegExp | null {
  const combined = Array.from(
    new Set(
      [...DEFAULT_FILLER_WORDS, ...customWords]
        .map((w) => w.trim().toLowerCase())
        .filter(Boolean),
    ),
  ).sort((a, b) => b.length - a.length);

  if (combined.length === 0) return null;
  const pattern = combined.map(escapeRegExp).join("|");
  return new RegExp(`\\b(?:${pattern})\\b`, "gi");
}

/** Finds all filler word occurrences inside `text`. */
export function detectFillers(text: string, customWords: string[] = []): FillerMatch[] {
  const re = buildFillerRegex(customWords);
  if (!re || !text) return [];
  const matches: FillerMatch[] = [];
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    matches.push({
      word: m[0],
      start: m.index,
      end: m.index + m[0].length,
    });
  }
  return matches;
}

/** Removes filler words from `text` and normalizes leftover spacing/commas. */
export function stripFillers(text: string, customWords: string[] = []): string {
  const re = buildFillerRegex(customWords);
  if (!re || !text) return text;
  return text
    .replace(re, "")
    .replace(/\s{2,}/g, " ")
    .replace(/\s+([,.!?;:])/g, "$1")
    .replace(/^[,\s]+/, "")
    .replace(/,\s*,+/g, ",")
    .trim();
}

/** Detects dead-air silence gaps longer than `minGapSec` between ordered cues. */
export function detectSilenceGaps(
  cues: ReadonlyArray<{ start: number; end: number }>,
  minGapSec = 0.8,
): SilenceGap[] {
  const gaps: SilenceGap[] = [];
  for (let i = 1; i < cues.length; i++) {
    const prevEnd = cues[i - 1].end;
    const nextStart = cues[i].start;
    const duration = nextStart - prevEnd;
    if (duration > minGapSec) {
      gaps.push({ start: prevEnd, end: nextStart, duration });
    }
  }
  return gaps;
}

/** Converts detected silences and fillers into DaVinci Resolve marker payloads. */
export function buildResolveMarkers(
  cues: ReadonlyArray<{ start: number; end: number; text: string }>,
  options: { customFillers?: string[]; minSilenceSec?: number } = {},
): ResolveMarkerPayload[] {
  const markers: ResolveMarkerPayload[] = [];
  for (const gap of detectSilenceGaps(cues, options.minSilenceSec ?? 0.8)) {
    markers.push({
      timeSec: gap.start,
      color: "Yellow",
      name: "Silence",
      note: `${gap.duration.toFixed(2)}s gap`,
    });
  }
  for (const cue of cues) {
    const hits = detectFillers(cue.text, options.customFillers);
    if (hits.length > 0) {
      markers.push({
        timeSec: cue.start,
        color: "Red",
        name: "Filler",
        note: hits.map((h) => h.word).join(", "),
      });
    }
  }
  return markers.sort((a, b) => a.timeSec - b.timeSec);
}
