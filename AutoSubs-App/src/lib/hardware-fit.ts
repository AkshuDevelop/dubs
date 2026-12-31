/**
 * Hardware Auto-Tuner fit classification shared by Model Hub UI and tests.
 */

export type ModelFit = "instant" | "smooth" | "heavy";

export interface HardwareProfile {
  totalRamMb: number;
  availableRamMb: number;
  cpuCores: number;
  hasAvx2: boolean;
  hasAvx512: boolean;
  hasNeon: boolean;
  hasGpuAccel: boolean;
  gpuHint?: string | null;
}

export function classifyHardwareFit(
  modelRamMb: number,
  profile: HardwareProfile,
): ModelFit {
  const total = Math.max(1, profile.totalRamMb);
  if (modelRamMb <= 512) return "instant";
  if (modelRamMb <= 2048 && total >= 6144) {
    return profile.hasGpuAccel || profile.hasAvx2 ? "instant" : "smooth";
  }
  if (modelRamMb <= total * 0.45 && (profile.hasGpuAccel || total >= 16384)) {
    return "smooth";
  }
  return "heavy";
}

export function hardwareFitLabel(fit: ModelFit): string {
  switch (fit) {
    case "instant":
      return "Instant";
    case "smooth":
      return "Smooth";
    case "heavy":
      return "Heavy for this PC";
  }
}
