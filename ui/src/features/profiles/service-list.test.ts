import { describe, expect, it } from "vitest";
import type { Profile } from "../../lib/bridge/types";
import { keyPage, serviceItems } from "./service-list";

const profile = (id: string, base_url = "https://example.com/v1"): Profile => ({
  provider: "openai_compatible", id, name: id, base_url, model: "m", api_key_ref: id, language: "tr", audio_format: "flac",
  response_format: "json", send_prompt: true, send_keywords: false, apply_rules: true, apply_cleanup: true, fallback_profile_id: null,
});

describe("keyPage", () => {
  it("knows the hosted services by address, whatever the profile is called", () => {
    expect(keyPage(profile("work", "https://api.groq.com/openai/v1"))).toBe("https://console.groq.com/keys");
    expect(keyPage(profile("g", "https://generativelanguage.googleapis.com/v1beta"))).toBe("https://aistudio.google.com/apikey");
  });
  it("offers nothing for other, unencrypted, invalid or local addresses", () => {
    for (const url of ["https://example.com", "http://api.groq.com/openai/v1", "", "https://constructor"]) {
      expect(keyPage(profile("x", url)), url).toBe("");
    }
    expect(keyPage({ provider: "local_whisper", base_url: "https://api.openai.com/v1" })).toBe("");
  });
});

describe("serviceItems", () => {
  const presets = ["groq", "openai", "custom", "elevenlabs"].map((id) => profile(id));
  it("keeps known services in place and ends with a blank custom server", () => {
    const items = serviceItems([profile("my-server"), profile("groq")], presets, null);
    expect(items.map((i) => i.key)).toEqual(["new:elevenlabs", "groq", "new:openai", "my-server", "new:custom"]);
    expect(items.map((i) => i.isNew)).toEqual([true, false, true, false, true]);
    expect(items[4].profile).toMatchObject({ id: "", name: "", base_url: "", api_key_ref: "" });
  });
  it("lists Gemini after Deepgram and before the local model", () => {
    const all = ["local", "gemini", "deepgram"].map((id) => profile(id));
    expect(serviceItems([], all, null).map((i) => i.key)).toEqual(["new:deepgram", "new:gemini", "new:local"]);
  });
  it("adds a second account before the custom server", () => {
    const items = serviceItems([profile("groq")], presets, profile("groq-2"));
    expect(items.map((i) => i.key)).toEqual(["new:elevenlabs", "groq", "new:openai", "new:groq-2", "new:custom"]);
  });
  it("shows the saved services while presets are missing", () => {
    expect(serviceItems([profile("groq")], [], null).map((i) => i.key)).toEqual(["groq"]);
  });
});
