import { describe, expect, it } from "vitest";
import { parseLocation, routeHash, SECTION_PARENTS, type SettingsSection } from "./route";

const at = (route: string, section: string | null = null) => ({ route, section });

describe("parseLocation", () => {
  it("reads the page from the hash", () => {
    expect(parseLocation("#/settings")).toEqual(at("settings"));
    expect(parseLocation("#settings")).toEqual(at("settings"));
    expect(parseLocation("#/rules/extra")).toEqual(at("rules"));
    expect(parseLocation("#/files?q=x")).toEqual(at("files"));
  });
  it("reads a settings page and ignores unknown ones", () => {
    expect(parseLocation("#/settings/shortcuts")).toEqual(at("settings", "shortcuts"));
    expect(parseLocation("#/settings/nope")).toEqual(at("settings"));
    expect(parseLocation("#/settings/toString")).toEqual(at("settings"));
    expect(parseLocation("#/files/shortcuts")).toEqual(at("files"));
  });
  it("keeps the addresses of moved pages working", () => {
    expect(parseLocation("#/history?q=x")).toEqual(at("home"));
    expect(parseLocation("#/profiles")).toEqual(at("settings", "service"));
    expect(parseLocation("#/settings/ai")).toEqual(at("settings", "service"));
    expect(parseLocation("#/usage")).toEqual(at("settings", "usage"));
  });
  it("falls back to home", () => {
    for (const hash of ["", "#/", "#/nope", "#/guide", "#/guide?lang=tr", "#/constructor"]) {
      expect(parseLocation(hash), hash).toEqual(at("home"));
    }
  });
  it("round-trips every settings page", () => {
    expect(parseLocation(routeHash("setup"))).toEqual(at("setup"));
    for (const section of Object.keys(SECTION_PARENTS) as SettingsSection[]) {
      expect(parseLocation(routeHash("settings", section))).toEqual(at("settings", section));
    }
  });
});
