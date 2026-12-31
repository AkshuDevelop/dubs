import * as React from "react";
import { invoke } from "@tauri-apps/api/core";
import { Scissors, Sparkles, Monitor, Cpu, Flag } from "lucide-react";
import { addResolveMarkers } from "@/api/resolve-api";
import { buildResolveMarkers, detectFillers, stripFillers } from "@/lib/filler-detector";
import { autoBalanceLines, isOverCps } from "@/lib/cps-utils";
import type { HardwareProfile } from "@/lib/hardware-fit";
import type { SafeZonePreset } from "@/components/panes/output/safe-zone-overlay";
import type { Subtitle } from "@/types";

interface DubsToolbarProps {
  subtitles: Subtitle[];
  onUpdateSubtitles: (next: Subtitle[]) => void;
  safeZone: SafeZonePreset;
  onSafeZoneChange: (next: SafeZonePreset) => void;
  bilingualEnabled: boolean;
  onBilingualToggle: (next: boolean) => void;
  isResolveConnected: boolean;
}

/**
 * Compact interactive toolbar exposing Phase 6/7 DUBS creator tools:
 * Hardware profile badge, Safe-Zone selector, Bilingual toggle, Filler Stripper,
 * Resolve Cut Markers, and >20 CPS Auto-Balance.
 */
export function DubsToolbar({
  subtitles,
  onUpdateSubtitles,
  safeZone,
  onSafeZoneChange,
  bilingualEnabled,
  onBilingualToggle,
  isResolveConnected,
}: DubsToolbarProps) {
  const [hw, setHw] = React.useState<HardwareProfile | null>(null);
  const [markerBusy, setMarkerBusy] = React.useState(false);

  React.useEffect(() => {
    invoke<HardwareProfile>("get_hardware_profile")
      .then(setHw)
      .catch(() => setHw(null));
  }, []);

  const fillerCount = React.useMemo(
    () => subtitles.reduce((acc, s) => acc + detectFillers(s.text).length, 0),
    [subtitles],
  );

  const overCpsCount = React.useMemo(
    () => subtitles.filter((s) => isOverCps(s.text, s.start, s.end, 20)).length,
    [subtitles],
  );

  const handleStripFillers = () => {
    const next = subtitles.map((s) => ({
      ...s,
      text: stripFillers(s.text),
    }));
    onUpdateSubtitles(next);
  };

  const handleAutoBalance = () => {
    const next = subtitles.map((s) =>
      isOverCps(s.text, s.start, s.end, 20)
        ? { ...s, text: autoBalanceLines(s.text, 2) }
        : s,
    );
    onUpdateSubtitles(next);
  };

  const handleSendMarkers = async () => {
    if (!isResolveConnected) return;
    setMarkerBusy(true);
    try {
      const markers = buildResolveMarkers(subtitles);
      await addResolveMarkers(markers);
    } finally {
      setMarkerBusy(false);
    }
  };

  return (
    <div className="flex flex-wrap items-center gap-1.5 border-b border-border bg-muted/30 px-3 py-1.5 text-[11px]">
      {hw && (
        <span
          className="inline-flex items-center gap-1 rounded-full border border-border bg-background px-2 py-0.5 text-muted-foreground"
          title={`${hw.cpuCores} cores · ${Math.round(hw.totalRamMb / 1024)} GB RAM${hw.gpuHint ? ` · ${hw.gpuHint}` : ""}`}
        >
          <Cpu size={11} aria-hidden="true" />
          {Math.round(hw.totalRamMb / 1024)}GB{hw.hasGpuAccel ? " · GPU" : " · CPU"}
        </span>
      )}

      <label className="inline-flex items-center gap-1 rounded-full border border-border bg-background px-2 py-0.5 text-muted-foreground">
        <Monitor size={11} aria-hidden="true" />
        <select
          aria-label="Safe zone overlay"
          value={safeZone}
          onChange={(e) => onSafeZoneChange(e.target.value as SafeZonePreset)}
          className="bg-transparent text-[11px] outline-none"
        >
          <option value="off">Safe Zone: Off</option>
          <option value="shorts-9x16">9:16 Shorts</option>
          <option value="youtube-16x9">16:9 YouTube</option>
          <option value="broadcast">Broadcast</option>
        </select>
      </label>

      <button
        type="button"
        onClick={() => onBilingualToggle(!bilingualEnabled)}
        className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 transition-colors ${
          bilingualEnabled
            ? "border-primary bg-primary/10 text-foreground"
            : "border-border bg-background text-muted-foreground"
        }`}
      >
        Bilingual
      </button>

      {fillerCount > 0 && (
        <button
          type="button"
          onClick={handleStripFillers}
          className="inline-flex items-center gap-1 rounded-full border border-amber-500/40 bg-amber-500/10 px-2 py-0.5 text-amber-700 dark:text-amber-300"
        >
          <Scissors size={11} aria-hidden="true" />
          Strip {fillerCount} filler{fillerCount === 1 ? "" : "s"}
        </button>
      )}

      {overCpsCount > 0 && (
        <button
          type="button"
          onClick={handleAutoBalance}
          className="inline-flex items-center gap-1 rounded-full border border-sky-500/40 bg-sky-500/10 px-2 py-0.5 text-sky-700 dark:text-sky-300"
        >
          <Sparkles size={11} aria-hidden="true" />
          Balance {overCpsCount} CPS
        </button>
      )}

      {isResolveConnected && subtitles.length > 0 && (
        <button
          type="button"
          disabled={markerBusy}
          onClick={() => void handleSendMarkers()}
          className="ml-auto inline-flex items-center gap-1 rounded-full border border-border bg-background px-2 py-0.5 text-muted-foreground hover:text-foreground disabled:opacity-50"
        >
          <Flag size={11} aria-hidden="true" />
          Cut Markers
        </button>
      )}
    </div>
  );
}
