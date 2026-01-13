export type Pol = "low" | "contested" | "dominant";
export type Soc = "calm" | "fragile" | "explosive";
export type Mil = "low" | "medium" | "high";
export type Trend = "down" | "flat" | "up";

export function clamp01(x: number) { return Math.max(0, Math.min(1, x)); }

export function polValue(p: string): number {
  if (p === "dominant") return 1;
  if (p === "contested") return 0.5;
  return 0;
}
export function socRiskValue(s: string): number {
  if (s === "explosive") return 1;
  if (s === "fragile") return 0.5;
  return 0;
}
export function milValue(m: string): number {
  if (m === "high") return 1;
  if (m === "medium") return 0.5;
  return 0;
}

export function trendGlyph(t: string): string {
  if (t === "up") return "▲";
  if (t === "down") return "▼";
  return "•";
}
