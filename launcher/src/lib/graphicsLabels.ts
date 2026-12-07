import type { Gpu, Options } from "./api";

const DLSS: Record<string, string> = {
  off: "Game upscaling",
  dlaa: "DLAA",
  quality: "DLSS Quality",
  balanced: "DLSS Balanced",
  performance: "DLSS Performance",
  ultraperformance: "DLSS Ultra Performance",
};

function hasRtx(gpu: Gpu): boolean {
  return gpu.vendor === "NVIDIA" && /RTX\s*\d/i.test(gpu.name);
}

// These describe the launch request, not a measured or loaded provider version.
// The non-RTX launch path requests PC FidelityFX at Quality even with DLSS off.
export function requestedUpscalingLabel(o: Options, gpu: Gpu | null | undefined): string {
  if (!gpu) return "Upscaling pending";
  return hasRtx(gpu) ? DLSS[o.dlss] ?? "Game upscaling" : "FSR Quality";
}

export function requestedFrameGenerationLabel(o: Options, gpu: Gpu | null | undefined): string {
  if (o.frameGen === "off") return "Frame gen off";
  if (!gpu) return "Frame gen requested";
  if (!hasRtx(gpu)) return "FSR 2× requested";
  if (o.dlss === "off") return "Frame gen off";
  if (o.frameGen === "fsr") return o.dlss === "dlaa" ? "Frame gen off" : "FSR 2× requested";
  return `DLSS ${Math.min(4, Math.max(2, o.frameGenX))}× requested`;
}
