import { describe, expect, it } from "vitest";
import { moveOffset, parseDuration } from "./motion";

describe("parseDuration", () => {
  it("reads milliseconds and seconds, as written or minified", () => {
    expect(parseDuration("180ms")).toBe(180);
    expect(parseDuration(" .18s ")).toBe(180);
    expect(parseDuration("0.26s")).toBe(260);
  });

  it("treats reduced-motion, missing and invalid values as no motion", () => {
    for (const value of ["0ms", "0s", "", "fast", "180", "-1s"]) expect(parseDuration(value)).toBe(0);
  });
});

describe("moveOffset", () => {
  const box = (top: number, left = 0) => ({ top, left, bottom: top + 50 });

  it("points from the new place back to the old one", () => {
    expect(moveOffset(box(100, 5), box(40), 700)).toEqual({ x: 5, y: 60 });
  });

  it("skips rows that did not move", () => {
    expect(moveOffset(box(100), box(100), 700)).toBeNull();
  });

  it("skips moves that stay outside the viewport but keeps those crossing its edge", () => {
    expect(moveOffset(box(900), box(1000), 700)).toBeNull();
    expect(moveOffset(box(-200), box(-100), 700)).toBeNull();
    expect(moveOffset(box(650), box(750), 700)).not.toBeNull();
  });
});
