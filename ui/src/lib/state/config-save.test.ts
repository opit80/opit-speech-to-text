import { describe, expect, it, vi } from "vitest";
import { isNewerConfig, saveConfigWithRetry } from "./config-save";
import type { AppConfig } from "../bridge/types";

const snapshot = (revision: number, active_style_id: string) =>
  ({ revision, cleanup: { active_style_id }, ui: { autostart: false } }) as AppConfig;

describe("configuration revisions", () => {
  it("ignores an older reply or event after receiving a newer configuration", () => {
    const current = snapshot(10, "raw");
    expect(isNewerConfig(current, snapshot(9, "clean"))).toBe(false);
    expect(isNewerConfig(current, snapshot(10, "raw"))).toBe(false);
    expect(isNewerConfig(current, snapshot(11, "clean"))).toBe(true);
    expect(isNewerConfig(null, snapshot(0, "raw"))).toBe(true);
  });

  it("reruns the edit on the latest config after a tray change", async () => {
    let live = snapshot(1, "clean");
    const save = vi.fn<(config: AppConfig) => Promise<AppConfig>>()
      .mockRejectedValueOnce({ code: "conflict", message: "", kind: null })
      .mockImplementationOnce(async (config) => ({ ...config, revision: 3 }));
    const read = vi.fn(async () => snapshot(2, "raw"));
    const accept = (next: AppConfig) => {
      if (isNewerConfig(live, next)) live = next;
    };

    await saveConfigWithRetry(() => structuredClone(live), read, save, accept, (draft) => {
      draft.ui.autostart = true;
    });
    expect(read).toHaveBeenCalledOnce();
    expect(save.mock.calls.map(([config]) => config.revision)).toEqual([1, 2]);
    expect(live.cleanup.active_style_id).toBe("raw");
    expect(live.ui.autostart).toBe(true);
    expect(live.revision).toBe(3);
  });
});
