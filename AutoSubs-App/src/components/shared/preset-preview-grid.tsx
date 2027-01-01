import * as React from "react";
import {
  BUILT_IN_PRESETS,
  PRESET_CATEGORIES,
  DEFAULT_PRESET_ID,
  type CategorizedPreset,
  type PresetCategory,
} from "@/presets/built-in-presets";
import { safeMarginStyle, type AspectRatioClass } from "@/lib/project-aspect";
import type { CaptionPreset } from "@/types";
import { cn } from "@/lib/utils";

export const PRESET_SAMPLE_TEXT = "Your story starts right here.";
const SAMPLE_WORDS = PRESET_SAMPLE_TEXT.split(" ");

function rgbToCss(r: unknown, g: unknown, b: unknown, fallback = "#FFFFFF"): string {
  if (
    typeof r !== "number" ||
    typeof g !== "number" ||
    typeof b !== "number" ||
    Number.isNaN(r) ||
    Number.isNaN(g) ||
    Number.isNaN(b)
  ) {
    return fallback;
  }
  const toByte = (v: number) => Math.max(0, Math.min(255, Math.round(v * 255)));
  return `rgb(${toByte(r)}, ${toByte(g)}, ${toByte(b)})`;
}

function getMotionClass(macroSettings: Record<string, unknown>): string {
  if (macroSettings.PopInEnabled) return "dubs-anim-pop";
  if (macroSettings.SlideUpEnabled) return "dubs-anim-slide-up";
  if (macroSettings.FadeEnabled) return "dubs-anim-fade";
  return "";
}

function buildTextShadow(
  s: Record<string, unknown>,
  outline: string,
  scale = 1,
): string {
  const parts: string[] = [];
  if (s.OutlineEnabled) {
    const rawThickness =
      typeof s.OutlineThickness === "number" ? s.OutlineThickness : 0.05;
    const px = Math.max(1, Math.round(rawThickness * 18 * scale));
    parts.push(
      `-${px}px 0 ${outline}`,
      `${px}px 0 ${outline}`,
      `0 -${px}px ${outline}`,
      `0 ${px}px ${outline}`,
    );
  }
  if (s.ShadowEnabled) {
    const blur = Math.round(6 * scale);
    const offsetY = Math.round(2 * scale);
    parts.push(`0 ${offsetY}px ${blur}px rgba(0,0,0,0.85)`);
  }
  return parts.join(", ") || "none";
}

function isLightColor(r: unknown, g: unknown, b: unknown): boolean {
  if (typeof r !== "number" || typeof g !== "number" || typeof b !== "number") {
    return false;
  }
  const luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return luminance > 0.62;
}

const PREVIEW_KEYFRAMES_CSS = `
  @keyframes dubs-pop-in {
    0%, 100% { transform: scale(1) translateZ(0); opacity: 1; }
    8% { transform: scale(0.86) translateZ(0); opacity: 0.72; }
    18% { transform: scale(1.06) translateZ(0); opacity: 1; }
    28% { transform: scale(1) translateZ(0); opacity: 1; }
  }
  @keyframes dubs-slide-up {
    0%, 100% { transform: translateY(0) translateZ(0); opacity: 1; }
    10% { transform: translateY(8px) translateZ(0); opacity: 0.35; }
    26% { transform: translateY(0) translateZ(0); opacity: 1; }
  }
  @keyframes dubs-fade-in {
    0%, 100% { opacity: 1; }
    12% { opacity: 0.25; }
    32% { opacity: 1; }
  }
  @keyframes dubs-word-sweep {
    0%, 18% { opacity: 1; transform: scale(1.06) translateZ(0); }
    22%, 100% { opacity: 0.92; transform: scale(1) translateZ(0); }
  }
  .dubs-anim-pop {
    animation: dubs-pop-in 2.8s cubic-bezier(0.22, 1, 0.36, 1) infinite;
    will-change: transform, opacity;
  }
  .dubs-anim-slide-up {
    animation: dubs-slide-up 2.8s ease-out infinite;
    will-change: transform, opacity;
  }
  .dubs-anim-fade {
    animation: dubs-fade-in 3.0s ease-in-out infinite;
    will-change: opacity;
  }
  .dubs-word-pill {
    animation: dubs-word-sweep 3.2s ease-in-out infinite;
    will-change: transform, opacity;
  }
  @media (prefers-reduced-motion: reduce) {
    .dubs-anim-pop,
    .dubs-anim-slide-up,
    .dubs-anim-fade,
    .dubs-word-pill {
      animation: none !important;
      transform: none !important;
      opacity: 1 !important;
      will-change: auto !important;
    }
  }
`;

export function PresetPreviewStyles() {
  return <style data-dubs-preset-keyframes="">{PREVIEW_KEYFRAMES_CSS}</style>;
}

export interface PresetLivePreviewProps {
  preset: CaptionPreset;
  text?: string;
  aspectKind?: AspectRatioClass;
  size?: "card" | "stage";
  className?: string;
}

/**
 * Live GPU-composited caption preview matching a preset's font, fill, outline,
 * shadow, highlight pill/box, and entrance animation. Always renders realistic
 * sample text when no cue text is supplied.
 */
export function PresetLivePreview({
  preset,
  text,
  aspectKind = "landscape_16_9",
  size = "card",
  className,
}: PresetLivePreviewProps) {
  const s = (preset.macroSettings ?? {}) as Record<string, unknown>;
  const resolvedText = text && text.trim().length > 0 ? text.trim() : PRESET_SAMPLE_TEXT;
  const words = resolvedText === PRESET_SAMPLE_TEXT ? SAMPLE_WORDS : resolvedText.split(/\s+/);

  const fill = rgbToCss(s.FillColorRed, s.FillColorGreen, s.FillColorBlue, "#FFFFFF");
  const outline = rgbToCss(
    s.OutlineColorRed,
    s.OutlineColorGreen,
    s.OutlineColorBlue,
    "#000000",
  );
  const highlight = rgbToCss(
    s.HighlightColorRed,
    s.HighlightColorGreen,
    s.HighlightColorBlue,
    "#FACC15",
  );
  const hasHighlight = Boolean(s.HighlightEnabled);
  const isBox = hasHighlight && s.HighlightStyle === 2;
  const isPill = hasHighlight && s.HighlightStyle === 3;
  const isBoxOrPill = isBox || isPill;
  const activeTextColor = isBoxOrPill
    ? isLightColor(s.HighlightColorRed, s.HighlightColorGreen, s.HighlightColorBlue)
      ? "#09090B"
      : "#FFFFFF"
    : highlight;

  const motionClass = getMotionClass(s);
  const marginCss = React.useMemo(() => safeMarginStyle(aspectKind), [aspectKind]);
  const fontScale = size === "stage" ? 1.25 : 1;
  const rawSize = typeof s.TextSize === "number" ? s.TextSize : 0.064;
  const fontSizePx =
    size === "stage"
      ? Math.max(15, Math.min(24, Math.round(rawSize * 260)))
      : Math.max(11, Math.min(16, Math.round(rawSize * 195)));

  const fontName = typeof s.Font === "string" && s.Font.trim() ? s.Font : "Inter";
  const fontStyle = s.Style === "Italic" ? "italic" : "normal";
  const fontWeight =
    s.Style === "Regular"
      ? 400
      : s.Style === "Medium"
        ? 500
        : s.Style === "SemiBold"
          ? 600
          : 700;

  return (
    <div
      data-region={size === "stage" ? "caption-preview-stage-inner" : "caption-preview-card-inner"}
      className={cn(
        "box-border flex w-full min-w-0 max-w-full shrink-0 items-center justify-center overflow-hidden bg-zinc-950/95 text-center",
        size === "stage" ? "min-h-[84px] py-4" : "min-h-[64px] py-2.5",
        className,
      )}
      style={marginCss}
    >
      <span
        className={cn(
          "inline-flex max-w-full flex-wrap items-center justify-center gap-x-1 gap-y-0.5 leading-snug",
          motionClass,
        )}
        style={{
          fontFamily: `"${fontName}", sans-serif`,
          fontStyle,
          fontWeight,
          fontSize: `${fontSizePx}px`,
          color: fill,
          textShadow: buildTextShadow(s, outline, fontScale),
          overflowWrap: "break-word",
          wordBreak: "break-word",
        }}
      >
        {words.map((word, idx) => {
          const isActiveWord = hasHighlight && idx === Math.min(2, words.length - 1);
          return (
            <span
              key={`${preset.id}-${idx}`}
              className={cn(
                "max-w-full",
                isActiveWord && "dubs-word-pill inline-block",
                isActiveWord && isPill && "rounded-full px-1.5 py-0.5",
                isActiveWord && isBox && "rounded-sm px-1 py-0.5",
              )}
              style={{
                animationDelay: isActiveWord ? `${idx * 0.4}s` : undefined,
                backgroundColor: isActiveWord && isBoxOrPill ? highlight : undefined,
                color: isActiveWord ? activeTextColor : undefined,
                textShadow: isActiveWord && isBoxOrPill ? "none" : undefined,
              }}
            >
              {word}
            </span>
          );
        })}
      </span>
    </div>
  );
}

export interface PresetPreviewGridProps {
  selectedPresetId?: string;
  onSelectPreset?: (preset: CategorizedPreset) => void;
  aspectKind?: AspectRatioClass;
  className?: string;
}

export function PresetPreviewGrid({
  selectedPresetId = DEFAULT_PRESET_ID,
  onSelectPreset,
  aspectKind = "landscape_16_9",
  className,
}: PresetPreviewGridProps) {
  const [activeCategory, setActiveCategory] = React.useState<"All" | PresetCategory>("All");

  const visiblePresets = React.useMemo(
    () =>
      activeCategory === "All"
        ? BUILT_IN_PRESETS
        : BUILT_IN_PRESETS.filter((p) => p.category === activeCategory),
    [activeCategory],
  );

  return (
    <section
      data-region="preset-preview-grid"
      aria-label="Caption templates"
      className={cn("flex shrink-0 flex-col gap-2.5", className)}
    >
      <PresetPreviewStyles />

      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-muted-foreground">
          Templates ({visiblePresets.length} / {BUILT_IN_PRESETS.length})
        </span>
      </div>

      {/* Category filter strip */}
      <div className="flex shrink-0 gap-1.5 overflow-x-auto pb-1">
        {(["All", ...PRESET_CATEGORIES] as const).map((cat) => {
          const active = activeCategory === cat;
          return (
            <button
              key={cat}
              type="button"
              onClick={() => setActiveCategory(cat)}
              className={cn(
                "shrink-0 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors",
                active
                  ? "border-primary bg-primary text-primary-foreground"
                  : "border-border/70 bg-muted/40 text-muted-foreground hover:bg-muted hover:text-foreground",
              )}
            >
              {cat}
            </button>
          );
        })}
      </div>

      {/* Scrollable grid of all visible presets */}
      <div className="grid max-h-[420px] auto-rows-max content-start grid-cols-1 gap-2 overflow-y-auto pr-1 sm:grid-cols-2">
        {visiblePresets.map((preset) => {
          const isSelected = preset.id === selectedPresetId;

          return (
            <button
              key={preset.id}
              type="button"
              data-preset-id={preset.id}
              aria-pressed={isSelected}
              onClick={() => onSelectPreset?.(preset)}
              className={cn(
                "group flex min-h-[100px] min-w-0 shrink-0 flex-col overflow-hidden rounded-lg border text-left transition-all",
                isSelected
                  ? "border-primary ring-2 ring-primary/40"
                  : "border-border/70 hover:border-foreground/30",
              )}
            >
              <PresetLivePreview preset={preset} aspectKind={aspectKind} size="card" />

              {/* Card footer */}
              <div className="flex shrink-0 items-center justify-between gap-2 bg-card px-2.5 py-1.5">
                <div className="min-w-0">
                  <div className="truncate text-xs font-medium text-foreground">{preset.name}</div>
                  <div className="truncate text-[10px] text-muted-foreground">{preset.category}</div>
                </div>
                {isSelected && (
                  <span className="shrink-0 rounded-full bg-primary/15 px-1.5 py-0.5 text-[10px] font-medium text-primary">
                    Selected
                  </span>
                )}
              </div>
            </button>
          );
        })}
      </div>
    </section>
  );
}
