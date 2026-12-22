// Svelte transitions used across the UI. Durations come from the --motion* tokens in app.css, which
// are zero under prefers-reduced-motion, so script-driven motion follows the same switch as CSS.
import { cubicOut } from "svelte/easing";
import { slide, type TransitionConfig } from "svelte/transition";
import type { AnimationConfig } from "svelte/animate";

type Token = "--motion-fast" | "--motion" | "--motion-slow";
type Box = Pick<DOMRect, "left" | "top" | "bottom">;

/** A CSS time ("180ms", ".18s") in milliseconds; anything else means no motion. */
export function parseDuration(value: string): number {
  const match = /^(\d*\.?\d+)(ms|s)$/.exec(value.trim());
  if (!match) return 0;
  return Math.round(Number(match[1]) * (match[2] === "s" ? 1000 : 1));
}

/** Transform offset that puts an element back where it was, or null when a move cannot be seen. */
export function moveOffset(from: Box, to: Box, viewportHeight: number): { x: number; y: number } | null {
  const x = from.left - to.left;
  const y = from.top - to.top;
  if (!x && !y) return null;
  const outside = (box: Box) => box.bottom < 0 || box.top > viewportHeight;
  return outside(from) && outside(to) ? null : { x, y };
}

// Reading a computed style per list row would force layout, so tokens are read once per preference.
let durations: Partial<Record<Token, number>> = {};
let watching = false;

function duration(token: Token): number {
  if (!watching) {
    watching = true;
    window.matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", () => { durations = {}; });
  }
  return durations[token] ??= parseDuration(getComputedStyle(document.documentElement).getPropertyValue(token));
}

/** Content that appears in place: a new row, a finished result. */
export function rise(_node: Element): TransitionConfig {
  return { duration: duration("--motion"), easing: cubicOut, css: (t, u) => `opacity: ${t}; transform: translateY(${u * 8}px)` };
}

/** Counterpart of `rise` for removed content. `when: false` skips it, e.g. when a whole list is replaced. */
export function leave(_node: Element, { when = true }: { when?: boolean } = {}): TransitionConfig {
  return { duration: when ? duration("--motion-fast") : 0, easing: cubicOut, css: (t, u) => `opacity: ${t}; transform: scale(${1 - u * 0.03})` };
}

/** Content that pushes what is below it: height and opacity together, so nothing jumps. `when` as in `leave`. */
export function reveal(node: Element, { when = true }: { when?: boolean } = {}): TransitionConfig {
  const base = slide(node, { duration: when ? duration("--motion") : 0, easing: cubicOut });
  return { ...base, css: (t, u) => `${base.css?.(t, u) ?? ""}; opacity: ${t}` };
}

/** Keeps a closing dialog's content in place until its exit has finished. */
export function hold(_node: Element): TransitionConfig {
  return { duration: duration("--motion-fast") };
}

/** `animate:` for keyed lists: rows glide to their new place (translation only, text never stretches). */
export function shift(_node: Element, { from, to }: { from: DOMRect; to: DOMRect }): AnimationConfig {
  const offset = moveOffset(from, to, window.innerHeight);
  if (!offset) return { duration: 0 };
  return { duration: duration("--motion"), easing: cubicOut, css: (_t, u) => `transform: translate(${offset.x * u}px, ${offset.y * u}px)` };
}

/**
 * Resolves once no ancestor is mid-animation. A transformed ancestor is the containing block of
 * fixed descendants, so a tooltip measured during one would land in the wrong place.
 */
export async function ancestorsSettled(node: Element): Promise<void> {
  const running: Promise<unknown>[] = [];
  for (let parent = node.parentElement; parent; parent = parent.parentElement) {
    for (const animation of parent.getAnimations()) {
      if (animation.playState === "running" && animation.effect?.getComputedTiming().endTime !== Infinity) running.push(animation.finished);
    }
  }
  if (running.length) await Promise.allSettled(running);
}
