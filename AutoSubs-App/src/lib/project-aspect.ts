/**
 * Project aspect-ratio classification, safe-margin defaults, and line-wrapping
 * helpers for DUBS.
 */

export type AspectRatioClass =
  | "vertical_9_16"
  | "landscape_16_9"
  | "square_1_1"
  | "portrait_4_5";

export interface AspectDefaults {
  kind: AspectRatioClass;
  label: string;
  maxCharsPerLine: number;
  maxLines: number;
  /** Left and right safe margin as a percentage of frame width (each side). */
  safeMarginPct: number;
}

export interface ProjectDimensions {
  width: number;
  height: number;
  fps?: number;
}

const ASPECT_DEFAULTS: Record<AspectRatioClass, AspectDefaults> = {
  vertical_9_16: {
    kind: "vertical_9_16",
    label: "9:16 Vertical",
    maxCharsPerLine: 20,
    maxLines: 2,
    safeMarginPct: 11,
  },
  landscape_16_9: {
    kind: "landscape_16_9",
    label: "16:9 Landscape",
    maxCharsPerLine: 40,
    maxLines: 2,
    safeMarginPct: 8,
  },
  square_1_1: {
    kind: "square_1_1",
    label: "1:1 Square",
    maxCharsPerLine: 28,
    maxLines: 2,
    safeMarginPct: 10,
  },
  portrait_4_5: {
    kind: "portrait_4_5",
    label: "4:5 Portrait",
    maxCharsPerLine: 28,
    maxLines: 2,
    safeMarginPct: 10,
  },
};

/**
 * Classifies a project's frame dimensions into one of the four canonical
 * caption layout classes.
 */
export function classifyAspectRatio(width: number, height: number): AspectRatioClass {
  if (width <= 0 || height <= 0) return "landscape_16_9";
  const ratio = width / height;
  if (Math.abs(ratio - 1) <= 0.05) return "square_1_1";
  if (ratio >= 0.75 && ratio <= 0.85) return "portrait_4_5";
  if (height > width) return "vertical_9_16";
  return "landscape_16_9";
}

/**
 * Returns the recommended caption defaults for a given aspect ratio class.
 */
export function getAspectDefaults(kind: AspectRatioClass): AspectDefaults {
  return ASPECT_DEFAULTS[kind];
}

/**
 * Derives caption defaults directly from project width & height.
 */
export function getAspectDefaultsForDimensions(width: number, height: number): AspectDefaults {
  return ASPECT_DEFAULTS[classifyAspectRatio(width, height)];
}

/**
 * Formats the UI pill text describing the active timeline geometry, e.g.:
 *   `9:16 Vertical • 1080×1920 • 30 fps`
 *   `16:9 Landscape • 1920×1080 • 24 fps`
 */
export function formatAspectPill(dims: ProjectDimensions): string {
  const defaults = getAspectDefaultsForDimensions(dims.width, dims.height);
  const res = `${Math.round(dims.width)}×${Math.round(dims.height)}`;
  if (dims.fps && dims.fps > 0) {
    const fpsLabel = Number.isInteger(dims.fps) ? `${dims.fps}` : dims.fps.toFixed(2);
    return `${defaults.label} • ${res} • ${fpsLabel} fps`;
  }
  return `${defaults.label} • ${res}`;
}

/**
 * Returns inline CSS styles enforcing horizontal safe margins and word wrapping
 * on caption preview containers.
 */
export function safeMarginStyle(kind: AspectRatioClass): {
  paddingLeft: string;
  paddingRight: string;
  maxWidth: string;
  overflowWrap: "break-word";
} {
  const { safeMarginPct } = ASPECT_DEFAULTS[kind];
  return {
    paddingLeft: `${safeMarginPct}%`,
    paddingRight: `${safeMarginPct}%`,
    maxWidth: "100%",
    overflowWrap: "break-word",
  };
}
