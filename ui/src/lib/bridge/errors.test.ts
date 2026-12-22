import { describe, expect, it } from "vitest";
import { describeError, isCommandError } from "./errors";

describe("describeError", () => {
  it("prefers the localized kind", () => {
    const err = { code: "provider", message: "HTTP 401: nope", kind: "invalid_key" };
    expect(describeError(err, "tr")).toBe("API anahtarı geçersiz");
  });
  it("explains unavailable cleanup models without displaying the provider message", () => {
    const err = { code: "cleanup", kind: "model_not_found", message: "private provider response" };
    expect(describeError(err, "en")).toBe("Model not found or unavailable. Choose another model");
    expect(describeError(err, "tr")).toBe("Model bulunamadı veya kullanılamıyor. Başka bir model seçin");
  });
  it("uses a localized prefix per code with the Rust message", () => {
    expect(describeError({ code: "rules", message: "bad yaml", kind: null }, "en")).toBe("Rules error: bad yaml");
  });
  it("localizes a microphone test blocked by dictation", () => {
    const err = { code: "mic_busy", message: "a dictation is running", kind: null };
    expect(describeError(err, "tr")).toBe("Mikrofonu test etmeden önce devam eden dikteyi bitirin.");
  });
  it("handles unknown codes and non-command errors", () => {
    expect(describeError({ code: "weird", message: "x", kind: null }, "en")).toBe("Something went wrong: x");
    expect(describeError(new Error("boom"), "en")).toBe("Something went wrong: boom");
    expect(describeError("plain", "tr")).toBe("Bir şeyler ters gitti: plain");
  });
  it("recognises command errors", () => {
    expect(isCommandError({ code: "config", message: "m", kind: null })).toBe(true);
    expect(isCommandError({ code: "ask", message: "m", kind: "ask_directory" })).toBe(true);
    expect(isCommandError({ code: "cleanup", message: "m", kind: "missing_key" })).toBe(true);
    expect(isCommandError({ code: "local_readiness", message: "m", kind: null })).toBe(true);
    expect(isCommandError({ code: "unknown", message: "m", kind: null })).toBe(false);
    expect(isCommandError({ code: "ask", message: "m", kind: "unknown" })).toBe(false);
    expect(isCommandError({ code: "ask", message: "m" })).toBe(false);
    expect(isCommandError({ message: "m" })).toBe(false);
    expect(isCommandError(null)).toBe(false);
  });
});
