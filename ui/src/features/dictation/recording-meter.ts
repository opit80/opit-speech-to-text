export const WAVE_BARS = 24;

/** The newest level enters on the right; anything unusable counts as silence. */
export function pushLevel(bars: number[], level: number): number[] {
  const value = Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0;
  return [...bars.slice(1), value];
}
