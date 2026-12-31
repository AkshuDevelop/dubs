export type SafeZonePreset = "off" | "shorts-9x16" | "youtube-16x9" | "broadcast";

interface SafeZoneOverlayProps {
  preset: SafeZonePreset;
}

/**
 * Toggleable visual safe-area overlay rendered above the caption preview canvas.
 * Supports 9:16 TikTok/Reels/Shorts, 16:9 YouTube, and Broadcast 90%/80% safe frames.
 */
export function SafeZoneOverlay({ preset }: SafeZoneOverlayProps) {
  if (preset === "off") return null;

  return (
    <div
      className="pointer-events-none absolute inset-0 overflow-hidden"
      aria-hidden="true"
      data-safe-zone={preset}
    >
      {preset === "shorts-9x16" && (
        <>
          {/* Top header bar */}
          <div className="absolute inset-x-0 top-0 h-[12%] border-b border-dashed border-amber-400/80 bg-amber-500/10" />
          {/* Right engagement rail */}
          <div className="absolute bottom-[18%] right-0 top-[25%] w-[16%] border-l border-dashed border-amber-400/80 bg-amber-500/10" />
          {/* Bottom caption / description bar */}
          <div className="absolute inset-x-0 bottom-0 h-[20%] border-t border-dashed border-red-400/80 bg-red-500/10" />
        </>
      )}

      {preset === "youtube-16x9" && (
        <>
          {/* Bottom scrub bar & player controls */}
          <div className="absolute inset-x-0 bottom-0 h-[14%] border-t border-dashed border-amber-400/80 bg-amber-500/10" />
          <div className="absolute inset-[5%] rounded border border-dashed border-sky-400/60" />
        </>
      )}

      {preset === "broadcast" && (
        <>
          {/* 90% Action Safe */}
          <div className="absolute inset-[5%] border border-dashed border-emerald-400/75" />
          {/* 80% Title Safe */}
          <div className="absolute inset-[10%] border border-solid border-cyan-400/80" />
        </>
      )}
    </div>
  );
}
