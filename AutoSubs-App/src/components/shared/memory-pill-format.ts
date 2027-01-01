export type MemoryStats = {
  processRssBytes: number;
  loadedModelId: string | null;
  loadedModelBytesEstimate: number;
  idleTimeout: "immediate" | "2m" | "5m" | "never";
};

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 MB";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
  return `${Math.round(mb)} MB`;
}

export function getShortModelName(modelId: string | null): string {
  if (!modelId || !modelId.trim()) return "Idle";
  const lower = modelId.toLowerCase();
  if (lower.includes("parakeet")) return "Parakeet";
  if (lower.includes("tiny")) return "TinyASR";
  if (lower.includes("large")) return "Large";
  if (lower.includes("medium")) return "Medium";
  if (lower.includes("small")) return "Small";
  if (lower.includes("base")) return "Base";
  if (lower.includes("whisper")) return "Whisper";
  return modelId.trim();
}

export function formatMemoryPillLabel(
  stats: Pick<MemoryStats, "processRssBytes" | "loadedModelId">,
): { ramLabel: string; statusLabel: string; isLoaded: boolean } {
  const isLoaded = Boolean(stats.loadedModelId && stats.loadedModelId.trim());
  return {
    ramLabel: `RAM: ${formatBytes(stats.processRssBytes)}`,
    statusLabel: getShortModelName(stats.loadedModelId),
    isLoaded,
  };
}

export function formatLoadedModelSummary(
  stats: Pick<MemoryStats, "loadedModelId" | "loadedModelBytesEstimate">,
): string {
  if (!stats.loadedModelId || !stats.loadedModelId.trim()) {
    return "None — unloaded to save RAM";
  }
  const name = getShortModelName(stats.loadedModelId);
  if (stats.loadedModelBytesEstimate > 0) {
    return `${name} (~${formatBytes(stats.loadedModelBytesEstimate)})`;
  }
  return name;
}

export function formatIdleTimeoutLabel(timeout: MemoryStats["idleTimeout"]): string {
  switch (timeout) {
    case "immediate":
      return "Immediately after job";
    case "2m":
      return "2 min";
    case "5m":
      return "5 min";
    case "never":
      return "Never";
  }
}
