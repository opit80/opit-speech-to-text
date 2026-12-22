import { describe, expect, it } from "vitest";
import { pushLevel } from "./recording-meter";

describe("pushLevel", () => {
  it("moves the wave by one bar and keeps its length", () => {
    expect(pushLevel([0, 0.2, 0.4], 0.6)).toEqual([0.2, 0.4, 0.6]);
  });
  it("limits the level to the bar", () => {
    expect(pushLevel([0], 3)).toEqual([1]);
    expect(pushLevel([0], -1)).toEqual([0]);
    expect(pushLevel([0.5], Number.NaN)).toEqual([0]);
  });
});
