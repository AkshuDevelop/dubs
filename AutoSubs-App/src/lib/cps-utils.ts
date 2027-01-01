/**
 * Reading-speed (CPS), Auto-Balance Line wrapping, and Brand/Keyword Dictionary
 * utilities for DUBS. (No Auto-Emoji.)
 */

export const DEFAULT_MAX_CPS = 20;

export interface BrandRule {
  find: string;
  replace: string;
  caseSensitive?: boolean;
}

/** Characters-per-second reading speed for a cue. */
export function calculateCps(text: string, startSec: number, endSec: number): number {
  const duration = Math.max(0.05, endSec - startSec);
  const chars = text.replace(/\n/g, " ").trim().length;
  return chars / duration;
}

/** Returns true when a cue exceeds the target CPS threshold (default 20). */
export function isOverCps(
  text: string,
  startSec: number,
  endSec: number,
  maxCps = DEFAULT_MAX_CPS,
): boolean {
  return calculateCps(text, startSec, endSec) > maxCps;
}

/**
 * Splits a single-line cue into balanced lines (default 2) at the word boundary
 * closest to the visual midpoint.
 */
export function autoBalanceLines(text: string, maxLines = 2): string {
  const flat = text.replace(/\s+/g, " ").trim();
  if (maxLines <= 1 || !flat.includes(" ")) return flat;

  const words = flat.split(" ");
  if (words.length <= 1) return flat;

  if (maxLines === 2) {
    const target = flat.length / 2;
    let bestIdx = 1;
    let bestDiff = Infinity;
    let acc = 0;
    for (let i = 0; i < words.length - 1; i++) {
      acc += words[i].length + (i > 0 ? 1 : 0);
      const diff = Math.abs(acc - target);
      if (diff < bestDiff) {
        bestDiff = diff;
        bestIdx = i + 1;
      }
    }
    return `${words.slice(0, bestIdx).join(" ")}\n${words.slice(bestIdx).join(" ")}`;
  }

  // General N-line greedy balanced split.
  const targetLen = Math.ceil(flat.length / maxLines);
  const lines: string[] = [];
  let current = "";
  for (const w of words) {
    const next = current ? `${current} ${w}` : w;
    if (current && next.length > targetLen && lines.length < maxLines - 1) {
      lines.push(current);
      current = w;
    } else {
      current = next;
    }
  }
  if (current) lines.push(current);
  return lines.join("\n");
}

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Applies ordered brand/keyword find-and-replace rules to transcribed text. */
export function applyBrandDictionary(text: string, rules: ReadonlyArray<BrandRule>): string {
  let out = text;
  for (const rule of rules) {
    const find = rule.find.trim();
    if (!find) continue;
    const flags = rule.caseSensitive ? "g" : "gi";
    const re = new RegExp(`\\b${escapeRegExp(find)}\\b`, flags);
    out = out.replace(re, rule.replace);
  }
  return out;
}

/**
 * Hard-wraps text at word boundaries (and breaks overly long words) so that no
 * line exceeds `maxCharsPerLine`. Respects `maxLines` when provided by keeping
 * remaining words on the last allowed line or wrapping cleanly within budget.
 */
export function wrapToSafeMargin(
  text: string,
  maxCharsPerLine: number,
  maxLines = 2,
): string {
  const limit = Math.max(1, Math.floor(maxCharsPerLine));
  const flat = text.replace(/\s+/g, " ").trim();
  if (!flat) return "";

  const rawWords = flat.split(" ");
  const words: string[] = [];
  for (const w of rawWords) {
    if (w.length <= limit) {
      words.push(w);
    } else {
      for (let i = 0; i < w.length; i += limit) {
        words.push(w.slice(i, i + limit));
      }
    }
  }

  const lines: string[] = [];
  let current = "";
  for (const word of words) {
    if (!current) {
      current = word;
      continue;
    }
    if (current.length + 1 + word.length <= limit) {
      current = `${current} ${word}`;
    } else {
      lines.push(current);
      current = word;
    }
  }
  if (current) lines.push(current);

  if (maxLines > 0 && lines.length > maxLines) {
    return lines.slice(0, maxLines).join("\n");
  }
  return lines.join("\n");
}
