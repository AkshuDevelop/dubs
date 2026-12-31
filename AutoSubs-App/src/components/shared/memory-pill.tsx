import * as React from "react";
import { invoke } from "@tauri-apps/api/core";
import { Cpu } from "lucide-react";

type MemoryStats = {
  processRssBytes: number;
  loadedModelId: string | null;
  loadedModelBytesEstimate: number;
  idleTimeout: "immediate" | "2m" | "5m" | "never";
};

function formatMb(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 MB";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
  return `${Math.round(mb)} MB`;
}

/**
 * Compact footer pill showing live process RAM / loaded model footprint with
 * 1-click memory eviction via `force_free_memory`.
 */
export function MemoryPill() {
  const [stats, setStats] = React.useState<MemoryStats | null>(null);
  const [busy, setBusy] = React.useState(false);

  const refresh = React.useCallback(async () => {
    try {
      setStats(await invoke<MemoryStats>("get_memory_stats"));
    } catch {
      // Browser-only dev mode or command unavailable.
    }
  }, []);

  React.useEffect(() => {
    void refresh();
    const id = window.setInterval(() => void refresh(), 15_000);
    return () => window.clearInterval(id);
  }, [refresh]);

  const handleFree = React.useCallback(async () => {
    setBusy(true);
    try {
      await invoke("force_free_memory");
      await refresh();
    } finally {
      setBusy(false);
    }
  }, [refresh]);

  if (!stats) return null;

  const title = stats.loadedModelId
    ? `Loaded: ${stats.loadedModelId} (~${formatMb(stats.loadedModelBytesEstimate)}). Click to free RAM/VRAM.`
    : `RAM: ${formatMb(stats.processRssBytes)}. Click to run memory cleanup.`;

  return (
    <button
      type="button"
      onClick={() => void handleFree()}
      disabled={busy}
      title={title}
      className="inline-flex items-center gap-1.5 rounded-full border border-border bg-muted/60 px-2.5 py-0.5 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground disabled:opacity-50"
    >
      <Cpu size={12} aria-hidden="true" />
      <span>{formatMb(stats.processRssBytes)}</span>
      {stats.loadedModelId && <span className="text-[10px] opacity-80">· Free</span>}
    </button>
  );
}
