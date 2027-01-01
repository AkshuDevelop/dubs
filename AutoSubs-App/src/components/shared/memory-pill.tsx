import * as React from "react";
import { invoke } from "@tauri-apps/api/core";
import { Cpu } from "lucide-react";
import {
  formatBytes,
  formatIdleTimeoutLabel,
  formatLoadedModelSummary,
  formatMemoryPillLabel,
  type MemoryStats,
} from "./memory-pill-format";

export {
  formatBytes,
  formatIdleTimeoutLabel,
  formatLoadedModelSummary,
  formatMemoryPillLabel,
  type MemoryStats,
};

const POLL_INTERVAL_MS = 2500;

/**
 * Compact footer pill showing live process RAM and loaded model status.
 * Polls every 2500 ms only while the document is visible.
 * Clicking opens a popover with plain-English details and an explicit
 * "Free RAM / VRAM" button.
 */
export function MemoryPill() {
  const [stats, setStats] = React.useState<MemoryStats | null>(null);
  const [busy, setBusy] = React.useState(false);
  const [open, setOpen] = React.useState(false);
  const containerRef = React.useRef<HTMLDivElement | null>(null);

  const refresh = React.useCallback(async () => {
    try {
      setStats(await invoke<MemoryStats>("get_memory_stats"));
    } catch {
      // Browser-only dev mode or command unavailable.
    }
  }, []);

  React.useEffect(() => {
    let intervalId: number | null = null;

    const startPolling = () => {
      if (intervalId !== null) return;
      intervalId = window.setInterval(() => {
        void refresh();
      }, POLL_INTERVAL_MS);
    };

    const stopPolling = () => {
      if (intervalId !== null) {
        window.clearInterval(intervalId);
        intervalId = null;
      }
    };

    const handleVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void refresh();
        startPolling();
      } else {
        stopPolling();
      }
    };

    if (document.visibilityState === "visible") {
      void refresh();
      startPolling();
    }

    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => {
      stopPolling();
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, [refresh]);

  React.useEffect(() => {
    if (!open) return;

    const handlePointerDown = (event: MouseEvent) => {
      if (
        containerRef.current &&
        event.target instanceof Node &&
        !containerRef.current.contains(event.target)
      ) {
        setOpen(false);
      }
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpen(false);
      }
    };

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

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

  const { ramLabel, statusLabel, isLoaded } = formatMemoryPillLabel(stats);
  const modelSummary = formatLoadedModelSummary(stats);
  const idleTimeoutLabel = formatIdleTimeoutLabel(stats.idleTimeout);
  const title = `${ramLabel} · ${modelSummary} · Idle auto-free: ${idleTimeoutLabel}`;

  return (
    <div ref={containerRef} className="relative inline-flex">
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        title={title}
        aria-expanded={open}
        aria-haspopup="dialog"
        className="inline-flex items-center gap-1.5 rounded-full border border-border bg-muted/60 px-2.5 py-0.5 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
      >
        <Cpu size={12} aria-hidden="true" />
        <span>{ramLabel}</span>
        <span className="inline-flex items-center gap-1 text-[10px] opacity-85">
          <span
            aria-hidden="true"
            className={`h-1.5 w-1.5 rounded-full ${
              isLoaded ? "bg-emerald-500" : "bg-muted-foreground/50"
            }`}
          />
          <span>{statusLabel}</span>
        </span>
      </button>

      {open && (
        <div
          role="dialog"
          aria-label="Memory usage details"
          className="absolute bottom-full right-0 z-50 mb-2 w-64 rounded-lg border border-border bg-popover p-3 text-popover-foreground shadow-lg"
        >
          <div className="space-y-2 text-[12px]">
            <div className="flex items-start justify-between gap-2">
              <span className="text-muted-foreground">App RAM (RSS)</span>
              <span className="font-medium tabular-nums">
                {formatBytes(stats.processRssBytes)}
              </span>
            </div>
            <div className="flex items-start justify-between gap-2">
              <span className="text-muted-foreground">Loaded Model</span>
              <span className="text-right font-medium">{modelSummary}</span>
            </div>
            <div className="flex items-start justify-between gap-2">
              <span className="text-muted-foreground">Idle Auto-Free</span>
              <span className="font-medium">{idleTimeoutLabel}</span>
            </div>
          </div>

          <button
            type="button"
            onClick={() => void handleFree()}
            disabled={busy}
            className="mt-3 w-full rounded-md border border-border bg-muted/70 px-2.5 py-1.5 text-[12px] font-medium text-foreground transition-colors hover:bg-muted disabled:opacity-50"
          >
            {busy ? "Freeing…" : "Free RAM / VRAM"}
          </button>
        </div>
      )}
    </div>
  );
}
