import type { CaptionPreset, MacroSettings } from "@/types";

const EPOCH = "1970-01-01T00:00:00.000Z";

export type PresetCategory =
  | "Shorts / Reels / Viral"
  | "YouTube / Creator"
  | "Cinema / Documentary"
  | "Podcast / Multi-Speaker"
  | "Tech / Gaming / Hooks";

export const PRESET_CATEGORIES: readonly PresetCategory[] = [
  "Shorts / Reels / Viral",
  "YouTube / Creator",
  "Cinema / Documentary",
  "Podcast / Multi-Speaker",
  "Tech / Gaming / Hooks",
] as const;

export interface CategorizedPreset extends CaptionPreset {
  category: PresetCategory;
}

export const DEFAULT_PRESET_ID = "builtin:hormozi-neon-lime";

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  return [r, g, b];
}

function makePreset(
  id: string,
  name: string,
  description: string,
  category: PresetCategory,
  opts: {
    font: string;
    style?: string;
    size?: number;
    y?: number;
    fill?: string;
    outline?: string;
    outlineThickness?: number;
    highlight?: string;
    highlightEnabled?: 0 | 1;
    highlightStyle?: number;
    shadowEnabled?: 0 | 1;
    popIn?: 0 | 1;
    slideUp?: 0 | 1;
    fade?: 0 | 1;
    animLevel?: number;
  },
): CategorizedPreset {
  const [fr, fg, fb] = hexToRgb(opts.fill ?? "#FFFFFF");
  const [or, og, ob] = hexToRgb(opts.outline ?? "#000000");
  const [hr, hg, hb] = hexToRgb(opts.highlight ?? "#FACC15");

  const macroSettings: MacroSettings = {
    Font: opts.font,
    Style: opts.style ?? "Bold",
    TextSize: opts.size ?? 0.068,
    TextPosition: [0.5, opts.y ?? 0.14, 0],
    FadeEnabled: opts.fade ?? 0,
    PopInEnabled: opts.popIn ?? 0,
    SlideUpEnabled: opts.slideUp ?? 0,
    AnimationLength: 0.18,
    AnimationLevel: opts.animLevel ?? 1,
    AnimationMode: 0,
    HighlightExtendHorizontal: 0.02,
    HighlightExtendVertical: 0.02,
    HighlightRound: 0.25,
    HighlightColorRed: hr,
    HighlightColorGreen: hg,
    HighlightColorBlue: hb,
    FillEnabled: 1,
    FillColorRed: fr,
    FillColorGreen: fg,
    FillColorBlue: fb,
    OutlineEnabled: opts.outlineThickness === 0 ? 0 : 1,
    OutlineThickness: opts.outlineThickness ?? 0.06,
    OutlineColorRed: or,
    OutlineColorGreen: og,
    OutlineColorBlue: ob,
    ShadowEnabled: opts.shadowEnabled ?? 1,
    ShadowColorRed: 0,
    ShadowColorGreen: 0,
    ShadowColorBlue: 0,
    HighlightStyle: opts.highlightStyle ?? 0,
    HighlightEnabled: opts.highlightEnabled ?? 0,
  };

  return {
    id,
    name,
    description,
    category,
    builtIn: true,
    version: 1,
    createdAt: EPOCH,
    updatedAt: EPOCH,
    macroSettings,
  };
}

/**
 * 28 cross-platform built-in caption presets using Linux & Windows-safe fonts.
 * Zero macOS-only fonts (`Chalkboard`, `Menlo`, `Arial Rounded MT Bold`).
 */
export const BUILT_IN_PRESETS: CategorizedPreset[] = [
  // ── Shorts / Reels / Viral (8) ───────────────────────────────────────────
  makePreset("builtin:hormozi-neon-lime", "Hormozi Neon Lime", "High-contrast bold punch with neon lime active word highlight.", "Shorts / Reels / Viral", {
    font: "Montserrat", size: 0.078, y: 0.24, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.09, highlight: "#84CC16", highlightEnabled: 1, popIn: 1,
  }),
  makePreset("builtin:mrbeast-gold-slam", "MrBeast Gold Slam", "Oversized impact yellow text with heavy black outline.", "Shorts / Reels / Viral", {
    font: "Anton", style: "Regular", size: 0.088, y: 0.26, fill: "#FACC15", outline: "#000000", outlineThickness: 0.11, popIn: 1,
  }),
  makePreset("builtin:word-bounce", "Word-by-Word Bounce", "Crisp white word pop with subtle dark outline.", "Shorts / Reels / Viral", {
    font: "Poppins", size: 0.074, y: 0.24, fill: "#FFFFFF", outline: "#111827", outlineThickness: 0.07, popIn: 1, animLevel: 1,
  }),
  makePreset("builtin:karaoke-pill-blue", "Karaoke Pill Blue", "Rounded electric-blue pill behind the spoken word.", "Shorts / Reels / Viral", {
    font: "Montserrat", size: 0.072, y: 0.22, fill: "#FFFFFF", outlineThickness: 0, highlight: "#2563EB", highlightEnabled: 1, highlightStyle: 3,
  }),
  makePreset("builtin:karaoke-pill-magenta", "Karaoke Pill Magenta", "Vibrant magenta highlight pill for high-energy reels.", "Shorts / Reels / Viral", {
    font: "Poppins", size: 0.072, y: 0.22, fill: "#FFFFFF", outlineThickness: 0, highlight: "#DB2777", highlightEnabled: 1, highlightStyle: 3,
  }),
  makePreset("builtin:high-energy-red-box", "High-Energy Red Box", "Urgent red word box paired with bold white type.", "Shorts / Reels / Viral", {
    font: "Oswald", size: 0.076, y: 0.25, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.05, highlight: "#DC2626", highlightEnabled: 1, highlightStyle: 2,
  }),
  makePreset("builtin:center-punch-white", "Center Punch White", "Big centered white captions built for 9:16 retention.", "Shorts / Reels / Viral", {
    font: "Anton", style: "Regular", size: 0.082, y: 0.5, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.08, popIn: 1,
  }),
  makePreset("builtin:dual-tone-amber-punch", "Dual-Tone Amber Punch", "Warm amber highlight with crisp dark shadow.", "Shorts / Reels / Viral", {
    font: "Montserrat", size: 0.074, y: 0.24, fill: "#FEF3C7", outline: "#1C1917", outlineThickness: 0.07, highlight: "#F59E0B", highlightEnabled: 1,
  }),

  // ── YouTube / Creator (6) ────────────────────────────────────────────────
  makePreset("builtin:vox-editorial-bar", "Vox Editorial Bar", "Crisp yellow-highlight editorial look for explainers.", "YouTube / Creator", {
    font: "Inter", size: 0.062, y: 0.14, fill: "#FFFFFF", outlineThickness: 0, highlight: "#EAB308", highlightEnabled: 1, highlightStyle: 2,
  }),
  makePreset("builtin:apple-keynote-clean", "Apple Keynote Clean", "Minimal geometric sans with soft drop shadow.", "YouTube / Creator", {
    font: "Inter", style: "SemiBold", size: 0.06, y: 0.13, fill: "#F9FAFB", outlineThickness: 0, shadowEnabled: 1, fade: 1,
  }),
  makePreset("builtin:creator-lower-third", "Creator Lower-Third", "Balanced Roboto lower-third for talking-head videos.", "YouTube / Creator", {
    font: "Roboto", size: 0.06, y: 0.11, fill: "#FFFFFF", outline: "#0F172A", outlineThickness: 0.04, shadowEnabled: 1,
  }),
  makePreset("builtin:soft-shadow-modern", "Soft Shadow Modern", "Clean subtitle line relying on subtle depth shadow.", "YouTube / Creator", {
    font: "Poppins", style: "Medium", size: 0.058, y: 0.12, fill: "#FFFFFF", outlineThickness: 0, shadowEnabled: 1,
  }),
  makePreset("builtin:outline-glow-cyan", "Outline Glow Cyan", "White fill framed with a bright cyan outline.", "YouTube / Creator", {
    font: "Montserrat", size: 0.066, y: 0.14, fill: "#FFFFFF", outline: "#06B6D4", outlineThickness: 0.07, shadowEnabled: 1,
  }),
  makePreset("builtin:kinetic-slide-up", "Kinetic Slide-Up", "Smooth upward slide entrance for creator stories.", "YouTube / Creator", {
    font: "Inter", size: 0.064, y: 0.14, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.04, slideUp: 1,
  }),

  // ── Cinema / Documentary (5) ─────────────────────────────────────────────
  makePreset("builtin:a24-cinema-italic", "A24 Cinema Italic", "Classic cinema italic serif with warm off-white ink.", "Cinema / Documentary", {
    font: "Liberation Serif", style: "Italic", size: 0.054, y: 0.1, fill: "#F5F5F4", outline: "#000000", outlineThickness: 0.03, fade: 1,
  }),
  makePreset("builtin:netflix-clean-lower-third", "Netflix Clean Lower-Third", "Broadcast-grade neutral sans with crisp shadow.", "Cinema / Documentary", {
    font: "Roboto", style: "Medium", size: 0.052, y: 0.09, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.025, shadowEnabled: 1,
  }),
  makePreset("builtin:bbc-broadcast-box", "BBC Broadcast Box", "High-legibility subtitle strip over a dark backing.", "Cinema / Documentary", {
    font: "DejaVu Sans", size: 0.052, y: 0.09, fill: "#FFFFFF", outlineThickness: 0, highlight: "#111827", highlightEnabled: 1, highlightStyle: 2,
  }),
  makePreset("builtin:documentary-serif", "Documentary Serif", "Refined Georgia-style serif for essay films.", "Cinema / Documentary", {
    font: "Georgia", style: "Regular", size: 0.056, y: 0.11, fill: "#FAFAF9", outlineThickness: 0, shadowEnabled: 1, fade: 1,
  }),
  makePreset("builtin:minimalist-fade", "Minimalist Fade", "Understated clean sans with gentle crossfade.", "Cinema / Documentary", {
    font: "Inter", style: "Regular", size: 0.05, y: 0.1, fill: "#E5E7EB", outlineThickness: 0, shadowEnabled: 1, fade: 1,
  }),

  // ── Podcast / Multi-Speaker (4) ──────────────────────────────────────────
  makePreset("builtin:speaker-color-pills", "Speaker Color-Coded Pills", "Dynamic rounded pills differentiating speakers.", "Podcast / Multi-Speaker", {
    font: "Poppins", size: 0.064, y: 0.14, fill: "#FFFFFF", outlineThickness: 0, highlight: "#7C3AED", highlightEnabled: 1, highlightStyle: 3,
  }),
  makePreset("builtin:host-guest-split", "Host & Guest Split", "Balanced interview captions with crisp outline.", "Podcast / Multi-Speaker", {
    font: "Montserrat", style: "SemiBold", size: 0.06, y: 0.13, fill: "#FFFFFF", outline: "#1E293B", outlineThickness: 0.05, shadowEnabled: 1,
  }),
  makePreset("builtin:podcast-bold-bottom", "Podcast Bold Bottom", "Bold lower-third optimized for video podcasts.", "Podcast / Multi-Speaker", {
    font: "Oswald", size: 0.068, y: 0.12, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.06, highlight: "#10B981", highlightEnabled: 1,
  }),
  makePreset("builtin:clean-interview-lower-third", "Clean Interview Lower-Third", "Readable interview captions with soft contrast.", "Podcast / Multi-Speaker", {
    font: "Roboto", style: "Regular", size: 0.056, y: 0.11, fill: "#F8FAFC", outline: "#0F172A", outlineThickness: 0.03, shadowEnabled: 1,
  }),

  // ── Tech / Gaming / Hooks (5) ────────────────────────────────────────────
  makePreset("builtin:cyberpunk-glitch-cyan", "Cyberpunk Glitch Cyan", "Electric cyan highlight with aggressive dark stroke.", "Tech / Gaming / Hooks", {
    font: "Oswald", size: 0.072, y: 0.2, fill: "#67E8F9", outline: "#09090B", outlineThickness: 0.08, highlight: "#EC4899", highlightEnabled: 1, popIn: 1,
  }),
  makePreset("builtin:linux-terminal-green", "Linux Terminal Green", "Monospace phosphor green styled after a Linux shell.", "Tech / Gaming / Hooks", {
    font: "JetBrains Mono", size: 0.058, y: 0.14, fill: "#4ADE80", outline: "#052E16", outlineThickness: 0.05, highlight: "#22C55E", highlightEnabled: 1,
  }),
  makePreset("builtin:typewriter-mono", "Typewriter Mono", "Clean monospace captions for code walkthroughs.", "Tech / Gaming / Hooks", {
    font: "JetBrains Mono", style: "Medium", size: 0.056, y: 0.13, fill: "#F3F4F6", outline: "#111827", outlineThickness: 0.04, shadowEnabled: 1,
  }),
  makePreset("builtin:news-ticker-bar", "News Ticker Bar", "Compact high-contrast headline style for updates.", "Tech / Gaming / Hooks", {
    font: "Roboto", style: "Bold", size: 0.06, y: 0.1, fill: "#FFFFFF", outlineThickness: 0, highlight: "#B91C1C", highlightEnabled: 1, highlightStyle: 2,
  }),
  makePreset("builtin:hook-callout-banner", "Hook Callout Banner (9:16 Intro)", "Upper-center hook title banner for the first 3 seconds.", "Tech / Gaming / Hooks", {
    font: "Anton", style: "Regular", size: 0.084, y: 0.72, fill: "#FFFFFF", outline: "#000000", outlineThickness: 0.09, highlight: "#F97316", highlightEnabled: 1, popIn: 1,
  }),
];

export function isBuiltInPresetId(id: string): boolean {
  return BUILT_IN_PRESETS.some((p) => p.id === id);
}

export function getBuiltInPreset(id: string): CategorizedPreset | undefined {
  return BUILT_IN_PRESETS.find((p) => p.id === id);
}
