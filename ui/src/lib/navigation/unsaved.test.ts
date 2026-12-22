import { describe, expect, it } from "vitest";
import { hasUnsaved, trackUnsaved } from "./unsaved";

describe("unsaved input", () => {
  it("asks every open form at the moment of leaving", () => {
    let dirty = false;
    const stopA = trackUnsaved(() => dirty);
    const stopB = trackUnsaved(() => false);
    expect(hasUnsaved()).toBe(false);
    dirty = true;
    expect(hasUnsaved()).toBe(true);
    stopA();
    expect(hasUnsaved()).toBe(false);
    stopB();
  });
});
