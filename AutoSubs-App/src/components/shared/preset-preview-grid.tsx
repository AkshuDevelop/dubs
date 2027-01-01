import * as React from "react";
import {
  BUILT_IN_PRESETS,
  PRESET_CATEGORIES,
  DEFAULT_PRESET_ID,
  type CategorizedPreset,
  type PresetCategory,
} from "@/presets/built-in-presets";
import { safeMarginStyle, type AspectRatioClass } from "@/lib/project-aspect";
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

function getMotionClass(preset: CategorizedPreset): string {
  const s = preset.macroSettings;
  if (s.PopInEnabled) return "dubs-anim-pop";
  if (s.SlideUpEnabled) return "dubs-anim-slide-up";
  if (s.FadeEnabled) return "dubs-anim-fade";
  return "";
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

  const marginCss = React.useMemo(() => safeMarginStyle(aspectKind), [aspectKind]);

  return (
    <section
      data-region="preset-preview-grid"
      aria-label="Caption templates"
      className={cn("flex flex-col gap-2.5", className)}
    >
      <style>{`
        @keyframes dubs-pop-in {
          0%, 100% { transform: scale(1); opacity: 1; }
          8% { transform: scale(0.86); opacity: 0.7; }
          18% { transform: scale(1.06); opacity: 1; }
          28% { transform: scale(1); opacity: 1; }
        }
        @keyframes dubs-slide-up {
          0%, 100% { transform: translateY(0); opacity: 1; }
          10% { transform: translateY(8px); opacity: 0.35; }
          26% { transform: translateY(0); opacity: 1; }
        }
        @keyframes dubs-fade-in {
          0%, 100% { opacity: 1; }
          12% { opacity: 0.25; }
          32% { opacity: 1; }
        }
        @keyframes dubs-word-sweep {
          0%, 18% { opacity: 1; transform: scale(1.05); }
          20%, 100% { opacity: 0.92; transform: scale(1); }
        }
        .dubs-anim-pop { animation: dubs-pop-in 2.8s cubic-bezier(0.22, 1, 0.36, 1) infinite; }
        .dubs-anim-slide-up { animation: dubs-slide-up 2.8s ease-out infinite; }
        .dubs-anim-fade { animation: dubs-fade-in 3.0s ease-in-out infinite; }
        .dubs-word-pill {
          animation: dubs-word-sweep 3.2s ease-in-out infinite;
        }
        @media (prefers-reduced-motion: reduce) {
          .dubs-anim-pop,
          .dubs-anim-slide-up,
          .dubs-anim-fade,
          .dubs-word-pill {
            animation: none !important;
            transform: none !important;
            opacity: 1 !important;
          }
        }
      `}</style>

      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-muted-foreground">
          Templates ({visiblePresets.length} / {BUILT_IN_PRESETS.length})
        </span>
      </div>

      {/* Category filter strip */}
      <div className="flex gap-1.5 overflow-x-auto pb-1">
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
      <div className="grid max-h-[360px] grid-cols-1 gap-2 overflow-y-auto pr-1 sm:grid-cols-2">
        {visiblePresets.map((preset) => {
          const s = preset.macroSettings;
          const isSelected = preset.id === selectedPresetId;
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
          const hasOutline = Boolean(s.OutlineEnabled);
          const hasShadow = Boolean(s.ShadowEnabled);
          const hasHighlight = Boolean(s.HighlightEnabled);
          const isBoxOrPill = hasHighlight && (s.HighlightStyle === 2 || s.HighlightStyle === 3);
          const motionClass = getMotionClass(preset);

          const textShadowParts: string[] = [];
          if (hasOutline) {
            const px = Math.max(1, Math.round((typeof s.OutlineThickness === "number" ? s.OutlineThickness : 0.05) * 18));
            textShadowParts.push(
              `-${px}px 0 ${outline}`,
              `${px}px 0 ${outline}`,
              `0 -${px}px ${outline}`,
              `0 ${px}px ${outline}`,
            );
          }
          if (hasShadow) {
            textShadowParts.push("0 2px 6px rgba(0,0,0,0.8)");
          }

          return (
            <button
              key={preset.id}
              type="button"
              data-preset-id={preset.id}
              aria-pressed={isSelected}
              onClick={() => onSelectPreset?.(preset)}
              className={cn(
                "group flex flex-col overflow-hidden rounded-lg border text-left transition-all",
                isSelected
                  ? "border-primary ring-2 ring-primary/40"
                  : "border-border/70 hover:border-foreground/30",
              )}
            >
              {/* Live preview stage */}
              <div
                className="flex min-h-[58px] w-full items-center justify-center bg-zinc-950/90 py-2.5 text-center"
                style={marginCss}
              >
                <span
                  className={cn("inline-flex flex-wrap items-center justify-center gap-x-1 gap-y-0.5 leading-tight", motionClass)}
                  style={{
                    fontFamily: `"${s.Font}", sans-serif`,
                    fontStyle: s.Style === "Italic" ? "italic" : "normal",
                    fontWeight: s.Style === "Regular" ? 400 : 700,
                    fontSize: "13px",
                    color: fill,
                    textShadow: textShadowParts.join(", ") || "none",
                    wordBreak: "break-word",
                  }}
                >
                  {SAMPLE_WORDS.map((word, idx) => {
                    const isActiveWord = hasHighlight && idx === 2;
                    return (
                      <span
                        key={`${preset.id}-${idx}`}
                        className={cn(
                          isActiveWord && "dubs-word-pill inline-block",
                          isActiveWord && s.HighlightStyle === 3 && "rounded-full px-1.5 py-0.5",
                          isActiveWord && s.HighlightStyle === 2 && "rounded-sm px-1 py-0.5",
                        )}
                        style={{
                          animationDelay: isActiveWord ? `${idx * 0.45}s` : undefined,
                          backgroundColor: isActiveWord && isBoxOrPill ? highlight : undefined,
                          color:
                            isActiveWord && !isBoxOrPill
                              ? highlight
                              : isActiveWord && isBoxOrPill
                                ? "#FFFFFF"
                                : undefined,
                        }}
                      >
                        {word}
                      </span>
                    );
                  })}
                </span>
              </div>

              {/* Card footer */}
              <div className="flex items-center justify-between gap-2 bg-card px-2.5 py-1.5">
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
