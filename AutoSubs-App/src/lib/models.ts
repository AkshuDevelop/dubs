import { DiarizeBackend, ImportedModel, Model } from "@/types";
import manifestData from "../../models.json";
import { importedModelToModel } from "@/lib/imported-models";

/**
 * Centralized model definitions for AutoSubs.
 *
 * The list of models — and where each is downloaded from — is defined once in
 * `AutoSubs-App/models.json`, which is also compiled into the Rust backend.
 * This module derives the UI `Model[]` from that manifest so the frontend and
 * backend can never drift. Display strings (label/description/details/badge)
 * remain i18n keys resolved at render time; only structural metadata lives in
 * the manifest.
 */

/** UI metadata block as stored per model in models.json. */
interface ManifestUi {
  size: string;
  ramMb?: number;
  image: string;
  accuracy?: number | null;
  speed?: number | null;
  bestFor?: string[];
  languageSupport: Model["languageSupport"];
}

interface ManifestInfo {
  displayName?: string;
  bestFor?: string;
}

interface ManifestModel {
  id: string;
  engine: string;
  ui: ManifestUi;
  info?: ManifestInfo;
}

interface ManifestLicense {
  spdx: string;
  url: string;
  attribution: string;
  commercialUse: boolean;
}

interface ManifestAuxiliaryModel {
  id: string;
  repo: string;
  revision?: string;
  ui: ManifestUi;
  license?: ManifestLicense;
}

interface ManifestFile {
  models: ManifestModel[];
  diarize: ManifestAuxiliaryModel;
  diarizeSortformer: ManifestAuxiliaryModel;
  aligner: ManifestAuxiliaryModel;
}

const manifest = manifestData as unknown as ManifestFile;

/** Map a model id to its i18n key base (e.g. "tiny.en" -> "tiny_en", "tinyasr:en-es-it-pt" -> "tinyasr_en_es_it_pt"). */
function i18nBase(id: string): string {
  return id.replace(/[.:-]/g, "_");
}

/**
 * Languages a model is a proven strong choice for, when `models.json` doesn't
 * say. A restricted or single-language model was trained on exactly the
 * languages it accepts, so all of them qualify; a multilingual model makes no
 * such claim and defaults to none, which makes it a fallback rather than a
 * recommendation. Narrow the default by setting `bestFor` in the manifest.
 */
function defaultBestFor(support: Model["languageSupport"]): string[] {
  switch (support.kind) {
    case "single_language":
      return [support.language];
    case "restricted":
      return support.languages;
    default:
      return [];
  }
}

/** Build a UI `Model` from a manifest entry and its i18n key base. */
function toModel(id: string, engine: string, ui: ManifestUi, keyBase: string): Model {
  return {
    value: id,
    label: `models.${keyBase}.label`,
    description: `models.${keyBase}.description`,
    size: ui.size,
    ramMb: ui.ramMb ?? 0,
    image: `/${ui.image}`,
    details: `models.${keyBase}.details`,
    badge: `models.${keyBase}.badge`,
    engine,
    languageSupport: ui.languageSupport,
    accuracy: ui.accuracy ?? null,
    speed: ui.speed ?? null,
    bestFor: ui.bestFor ?? defaultBestFor(ui.languageSupport),
    isDownloaded: false,
  };
}

/** How the picker's model list is ordered. */
export type ModelSort = "recommended" | "accuracy" | "speed";

/**
 * Order models for display. Every sort is derived from the manifest — there is
 * no hand-maintained list to keep in step when a model is added.
 *
 * `recommended` reads as: the most accurate model wins; among equals, one
 * proven on the selected language wins; then the faster one; then the one that
 * costs less to run. That last tiebreak is why a 10GB model never outranks an
 * equally good 2GB one, and why a fallback like omni-asr rises to the top for
 * languages no specialist covers.
 *
 * `accuracy` and `speed` lead with the axis the user picked and fall back to
 * the same reasoning, so the list stays sensible rather than becoming an
 * arbitrary shuffle of everything sharing that score.
 */
export function compareModels(a: Model, b: Model, language: string, sort: ModelSort = "recommended"): number {
  const proven = (m: Model) => (language !== "auto" && m.bestFor.includes(language) ? 1 : 0);
  // Combined accuracy + performance (speed) score: 60% accuracy, 40% speed.
  const combinedScore = (m: Model) => (m.accuracy ?? 0) * 0.6 + (m.speed ?? 0) * 0.4;

  const keys: Array<(m: Model) => number> =
    sort === "speed"
      ? [(m) => -(m.speed ?? 0), (m) => -proven(m), (m) => -(m.accuracy ?? 0), (m) => m.ramMb]
      : sort === "accuracy"
        ? [(m) => -(m.accuracy ?? 0), (m) => -proven(m), (m) => -(m.speed ?? 0), (m) => m.ramMb]
        : [(m) => -combinedScore(m), (m) => -proven(m), (m) => -(m.accuracy ?? 0), (m) => -(m.speed ?? 0), (m) => m.ramMb];

  for (const key of keys) {
    const diff = key(a) - key(b);
    if (diff !== 0) return diff;
  }
  // Keep the order total so it can't drift with engine sort stability.
  return a.value.localeCompare(b.value);
}

/** Models that can transcribe `language`, in display order. */
export function sortedModelsForLanguage(
  language: string,
  sort: ModelSort = "recommended",
  pool: Model[] = models,
): Model[] {
  return pool
    .filter((m) => modelSupportsLanguage(m, language))
    .sort((a, b) => compareModels(a, b, language, sort));
}

export const models: Model[] = manifest.models.map((m) =>
  toModel(m.id, m.engine, m.ui, i18nBase(m.id))
);

/**
 * The list the persisted `model` index points into: the built-in models, then
 * the user's imported ones in the order they were added.
 */
export function withImportedModels(imported: ImportedModel[], builtIn: Model[] = models): Model[] {
  return [...builtIn, ...imported.map(importedModelToModel)];
}

const MANIFEST_INFO_BY_ID = new Map<string, ManifestInfo>(
  manifest.models.map((m) => [m.id, m.info ?? {}]),
);

/**
 * A model's display name. Built-in labels are i18n keys; if the locale file
 * doesn't define a key for a newer model (e.g. TinyASR or GGUF models), fall
 * back to `info.displayName` from `models.json` instead of showing the raw key.
 * Imported models use the user's own label directly.
 */
export function modelLabel(model: Model, t: (key: string) => string): string {
  if (model.importedPath) return model.label;
  const translated = t(model.label);
  if (translated && translated !== model.label && !translated.endsWith(".label")) return translated;
  return MANIFEST_INFO_BY_ID.get(model.value)?.displayName ?? model.value;
}

/**
 * A model's short description, falling back to `info.bestFor` from
 * `models.json` when the locale file does not define a description key.
 */
export function modelDescription(model: Model, t: (key: string) => string): string {
  if (!model.description) return MANIFEST_INFO_BY_ID.get(model.value)?.bestFor ?? "";
  const translated = t(model.description);
  if (translated && translated !== model.description && !translated.endsWith(".description")) return translated;
  return MANIFEST_INFO_BY_ID.get(model.value)?.bestFor ?? "";
}

/**
 * A model's short badge text (e.g. "English" for single-language models),
 * falling back cleanly instead of returning a raw i18n key.
 */
export function modelBadge(model: Model, t: (key: string) => string): string {
  const translated = t(model.badge);
  if (translated && translated !== model.badge && !translated.endsWith(".badge")) return translated;
  if (model.languageSupport.kind === "single_language") {
    return model.languageSupport.language.toUpperCase();
  }
  return "";
}

/**
 * The most speakers the default diarization model can label. Asking for more
 * makes the backend fall back to the legacy model below.
 */
export const SORTFORMER_MAX_SPEAKERS = 8;

/**
 * Default diarization model (Sortformer). Handled separately from
 * transcription models; its i18n keys use the "diarizeSortformer" base.
 */
export const diarizeSortformerModel: Model = {
  ...toModel(
    manifest.diarizeSortformer.id,
    "diarize",
    manifest.diarizeSortformer.ui,
    "diarizeSortformer"
  ),
  repositoryUrl: `https://huggingface.co/${manifest.diarizeSortformer.repo}/tree/${
    manifest.diarizeSortformer.revision ?? "main"
  }/nemotron-3-diarization`,
  license: manifest.diarizeSortformer.license,
  licenseText: {
    summary: "models.diarizeSortformer.licenseSummary",
    attribution: "models.diarizeSortformer.attribution",
  },
};

/**
 * Legacy diarization model (pyannote), kept for more than
 * SORTFORMER_MAX_SPEAKERS speakers. Its i18n keys use the "diarize" base
 * rather than being derived from its id ("speaker-diarize").
 */
export const diarizeModel: Model = {
  ...toModel(manifest.diarize.id, "diarize", manifest.diarize.ui, "diarize"),
  note: "models.diarize.legacyNote",
};

export const alignerModel: Model = {
  ...toModel(
    manifest.aligner.id,
    "aligner",
    manifest.aligner.ui,
    "aligner"
  ),
  repositoryUrl: `https://huggingface.co/${manifest.aligner.repo}`,
  license: manifest.aligner.license,
  licenseText: {
    summary: "models.aligner.licenseRestriction",
    attribution: "models.aligner.attribution",
  },
};

/**
 * The downloaded non-transcription models (diarization, aligner) to list in
 * Manage Models. Of the two speaker models, the one the current settings
 * won't run is flagged unused: the lighter one runs when chosen or when the
 * speaker limit is above what the default model can label.
 */
export function downloadedAuxiliaryModels(
  downloaded: string[],
  maxSpeakers: number | null,
  diarizeBackend: DiarizeBackend,
): Model[] {
  const has = (m: Model) => downloaded.includes(m.value);
  const liteInUse =
    diarizeBackend === "pyannote" || (maxSpeakers ?? 0) > SORTFORMER_MAX_SPEAKERS;
  const result: Model[] = [];
  if (has(diarizeSortformerModel)) {
    result.push({ ...diarizeSortformerModel, isDownloaded: true, unused: liteInUse });
  }
  if (has(diarizeModel)) {
    result.push({ ...diarizeModel, isDownloaded: true, unused: !liteInUse });
  }
  if (has(alignerModel)) {
    result.push({ ...alignerModel, isDownloaded: true });
  }
  return result;
}

/**
 * Check if a model's engine supports automatic language detection.
 * - Multilingual Whisper: yes (built-in auto-detection)
 * - Single-language models (Whisper .en, Moonshine variants): no
 * - Restricted models: Parakeet, or any model whose manifest sets
 *   `autoDetect` (Cohere Transcribe 2). Canary and Cohere v1 do not.
 */
export function modelSupportsAutoDetect(model: Model): boolean {
  switch (model.languageSupport.kind) {
    case "multilingual":
      return true
    case "single_language":
      return false
    case "restricted":
      return model.engine === "parakeet" || model.languageSupport.autoDetect === true
    default:
      return true
  }
}

/**
 * Check if a model supports a specific language
 */
export function modelSupportsLanguage(model: Model, language: string): boolean {
  if (language === "auto") return modelSupportsAutoDetect(model)

  switch (model.languageSupport.kind) {
    case "multilingual":
      return true
    case "single_language":
      return model.languageSupport.language === language
    case "restricted":
      return model.languageSupport.languages.includes(language)
    default:
      return true
  }
}

/**
 * Get the first recommended model that supports the given language — the same
 * model the picker shows at the top of its list.
 */
export function getFirstRecommendedModelForLanguage(language: string): Model | null {
  return sortedModelsForLanguage(language)[0] ?? null
}
