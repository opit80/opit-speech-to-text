import { describe, expect, it } from "vitest";
import { chatEndpointIssue, cleanupEnabledAfterTest, cleanupSaveNeedsTest, sameCleanupConnection, cleanupService, cleanupServices, cleanupShowsConnection, cleanupValid, readyServices, recentConnection, withCleanupService, withLiveStyles } from "./cleanup";
import type { CatalogService, CleanupConfig } from "../../lib/bridge/types";

const config: CleanupConfig = {
  enabled: false, base_url: "http://127.0.0.1:8080/v1", model: "my-model", api_key_ref: null,
  prompt_override: "", timeout_seconds: 15, reasoning_effort: null, active_style_id: "clean", recent: [],
  styles: [{ id: "clean", name: "Clean", builtin: true, prompt: "", model: null, in_cycle: true, hotkey: [] }],
};
describe("cleanup form", () => {
  it("accepts local and unknown models", () => {
    expect(cleanupValid(config)).toBe(true);
    expect(cleanupValid({ ...config, base_url: "https://inference.baseten.co/v1" })).toBe(true);
  });
  it("allows HTTP only for loopback chat endpoints", () => {
    for (const base_url of ["http://localhost:8080/v1", "http://127.10.20.30/v1", "http://[::1]/v1", "https://remote.example/v1"]) {
      expect(cleanupValid({ ...config, base_url })).toBe(true);
    }
    for (const base_url of ["http://remote.example/v1", "http://192.168.0.8/v1", "http://127.example/v1", "http://[::]/v1"]) {
      expect(chatEndpointIssue(base_url)).toBe("insecure");
      expect(cleanupValid({ ...config, base_url })).toBe(false);
    }
  });
  it("rejects invalid URLs, credential URLs, missing models and invalid timeouts", () => {
    for (const change of [{ base_url: "file:///tmp/model" }, { base_url: "https://secret@host/v1" },
      { base_url: "https://host/v1?key=secret" }, { model: " " }, { timeout_seconds: 0 },
      { timeout_seconds: 121 }, { timeout_seconds: 1.5 }]) {
      expect(cleanupValid({ ...config, ...change })).toBe(false);
    }
  });
  it("takes styles from the live config and connection fields from the form", () => {
    const live: CleanupConfig = { ...config, prompt_override: "", active_style_id: "custom-a", styles: [
      ...config.styles, { id: "custom-a", name: "Notes", builtin: false, prompt: "Write notes.", model: "m", in_cycle: false, hotkey: ["F8"] },
    ] };
    const form: CleanupConfig = { ...config, enabled: true, model: "new-model", prompt_override: "stale" };
    const merged = withLiveStyles(form, live);
    expect(merged).toEqual({ ...form, prompt_override: "", active_style_id: "custom-a", styles: live.styles });
    expect(merged.styles).not.toBe(live.styles);
  });
});

describe("cleanup connection disclosure", () => {
  const presets = ["baseten", "openai", "local", "custom"].map((id) => ({
    id, name: id, key_url: "", config: {
      ...config, base_url: id === "local" ? config.base_url : id === "custom" ? "" : `https://${id}.example/v1`,
      model: id, api_key_ref: id === "local" ? null : id,
    },
  }));
  const entry = (id: string, base_url: string, models: string[] = ["a", "b"]): CatalogService => ({
    id, name: id, base_url, docs_url: `https://${id}.example/docs`, models, api_key_ref: base_url.startsWith("https") ? `cleanup-${id}` : null,
  });
  const services = cleanupServices(presets, [
    entry("openai", "https://openai.example/v1"), entry("plan", "https://shared.example/v1"), entry("pay", "https://shared.example/v1", ["only"]),
    entry("cloud", "https://cloud.example/{ACCOUNT}/v1"), entry("desktop", "http://127.0.0.1:1234/v1"), entry("other", ""),
  ]);
  const connection = (id: string) => ({ ...config, ...services.find((s) => s.id === id)!.connection });
  it("remembers the model of a service that is left and restores it", () => {
    const own = { ...connection("baseten"), model: "picked", reasoning_effort: "low" };
    const openai = withLiveStyles(withCleanupService(own, connection("openai")), own);
    expect(openai.recent).toEqual([{ base_url: own.base_url, model: "picked", api_key_ref: "baseten", reasoning_effort: "low" }]);
    const back = withLiveStyles(withCleanupService(openai, recentConnection("baseten", openai, services)!), openai);
    expect(back).toMatchObject({ model: "picked", reasoning_effort: "low" });
    expect(back.recent.map((c) => c.api_key_ref)).toEqual(["openai", "baseten"]);
    // Another model of the same service is not a switch.
    expect(withLiveStyles({ ...back, model: "other" }, back).recent).toEqual(back.recent);
    expect(recentConnection("plan", back, services)).toBeUndefined();
  });
  it("offers only services that work without further setup", () => {
    const ids = (live: CleanupConfig, ...keys: string[]) => readyServices(live, services, (ref) => keys.includes(ref)).map((s) => s.id);
    expect(ids(connection("baseten"))).toEqual(["baseten"]);
    expect(ids(connection("baseten"), "openai", "cleanup-plan")).toEqual(["baseten", "openai"]);
    const used = [connection("local"), { ...connection("plan"), model: "a" }].map(({ base_url, model, api_key_ref }) => ({ base_url, model, api_key_ref, reasoning_effort: null }));
    expect(ids({ ...connection("openai"), recent: used }, "cleanup-plan")).toEqual(["openai", "local", "plan"]);
    expect(ids({ ...connection("openai"), recent: used })).toEqual(["openai", "local"]);
  });
  it("lists presets first and every other service once", () => {
    expect(services.map((s) => s.id)).toEqual(["baseten", "openai", "local", "custom", "plan", "pay", "cloud", "desktop", "other"]);
    expect(services.find((s) => s.id === "openai")).toMatchObject({ featured: true, models: ["a", "b"], connection: { model: "openai" } });
    expect(services.filter((s) => !s.supported).map((s) => s.id)).toEqual(["other"]);
    // A model is chosen for the user only when there is no choice.
    expect([connection("plan").model, connection("pay").model]).toEqual(["", "only"]);
  });
  it("recognises the service of a connection whatever its model is", () => {
    for (const id of ["baseten", "openai", "local", "custom", "plan", "pay", "cloud", "desktop"]) {
      expect(cleanupService({ ...connection(id), model: "another-model" }, services)).toBe(id);
    }
    expect(cleanupService({ ...connection("plan"), base_url: "https://shared.example/v1/" }, services)).toBe("plan");
    expect(cleanupService({ ...config, base_url: "https://unknown.example/v1" }, services)).toBe("custom");
  });
  it("needs the blank part of an address to be filled in, and still knows the service afterwards", () => {
    const blank = { ...connection("cloud"), model: "m" };
    expect(chatEndpointIssue(blank.base_url)).toBe("invalid");
    expect(cleanupValid(blank)).toBe(false);
    const filled = { ...blank, base_url: "https://cloud.example/42/v1" };
    expect(cleanupValid(filled)).toBe(true);
    expect(cleanupService(filled, services)).toBe("cloud");
    expect(cleanupShowsConnection(filled, services)).toBe(true);
  });
  it("hides unchanged hosted presets and reveals Custom and Local", () => {
    for (const preset of presets) {
      expect(cleanupShowsConnection(preset.config, services)).toBe(["local", "custom"].includes(preset.id));
    }
    expect(["plan", "cloud", "desktop"].map((id) => cleanupShowsConnection(connection(id), services))).toEqual([false, true, true]);
  });
  it("reveals unknown endpoints and mismatched key references, including no key", () => {
    const hosted = presets[0].config;
    for (const change of [{ base_url: "https://another.example/v1" },
      { api_key_ref: "saved-key" }, { api_key_ref: null }]) {
      expect(cleanupShowsConnection({ ...hosted, ...change }, services)).toBe(true);
    }
    // The model has its own field.
    expect(cleanupShowsConnection({ ...hosted, model: "saved-model" }, services)).toBe(false);
  });
  it("reveals saved reasoning without exposing the hosted connection", () => {
    const saved = { ...presets[0].config, reasoning_effort: "low", timeout_seconds: 37 };
    expect(cleanupShowsConnection(saved, services)).toBe(false);
    expect(withLiveStyles(saved, config)).toMatchObject({ reasoning_effort: "low", timeout_seconds: 37 });
  });
});


it("changing service preserves hidden tuning, enablement and all style settings", () => {
  const saved = { ...config, enabled: true, timeout_seconds: 37, reasoning_effort: "low", prompt_override: "saved prompt" };
  const preset = { base_url: "https://service.example/v1", model: "preset-model", api_key_ref: "preset-key" };
  const changed = withCleanupService(saved, preset);
  expect(changed).toEqual({ ...saved, base_url: preset.base_url, model: preset.model, api_key_ref: preset.api_key_ref });
  expect(saved).toMatchObject({ timeout_seconds: 37, reasoning_effort: "low", model: "my-model" });
  expect(withLiveStyles(changed, saved)).toEqual({ ...changed, recent: [{
    base_url: saved.base_url, model: "my-model", api_key_ref: null, reasoning_effort: "low",
  }] });
});


describe("cleanup enablement after saving credentials", () => {
  it("enables only after a successful test in a credential-saving flow", () => {
    expect(cleanupEnabledAfterTest(false, true, "passed")).toBe(true);
    expect(cleanupEnabledAfterTest(false, false, "passed")).toBe(false);
    for (const outcome of ["failed", "skipped"] as const) {
      for (const enabled of [false, true]) {
        expect(cleanupEnabledAfterTest(enabled, true, outcome)).toBe(enabled);
        expect(cleanupEnabledAfterTest(enabled, false, outcome)).toBe(enabled);
      }
    }
  });
  it("keeps a manual off choice until the next verified credential save", () => {
    expect(cleanupEnabledAfterTest(true, false, "passed")).toBe(true);
    expect(cleanupEnabledAfterTest(false, false, "skipped")).toBe(false);
    expect(cleanupEnabledAfterTest(false, true, "failed")).toBe(false);
    expect(cleanupEnabledAfterTest(false, true, "passed")).toBe(true);
  });
  it("verifies a new key or key-free connection without retesting stored keys on ordinary saves", () => {
    expect(cleanupSaveNeedsTest({ ...config, api_key_ref: "key" }, true, false)).toBe(true);
    expect(cleanupSaveNeedsTest({ ...config, api_key_ref: "key" }, false, false)).toBe(false);
    expect(cleanupSaveNeedsTest(config, false, false)).toBe(true);
    expect(cleanupSaveNeedsTest({ ...config, enabled: true }, false, true)).toBe(true);
    // The form's off switch is saved by the same button as the connection.
    expect(cleanupSaveNeedsTest(config, false, true)).toBe(false);
  });
  it("matches the verified connection while tolerating live style and enabled changes", () => {
    expect(sameCleanupConnection(config, { ...config, enabled: true, active_style_id: "raw", styles: [] })).toBe(true);
    for (const change of [{ model: "changed" }, { base_url: "https://other.example/v1" },
      { api_key_ref: "new-key" }, { timeout_seconds: 33 }, { reasoning_effort: "low" }]) {
      expect(sameCleanupConnection(config, { ...config, ...change })).toBe(false);
    }
  });
});
