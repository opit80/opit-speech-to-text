import type { Profile } from "../../lib/bridge/types";

const PRESET_IDS = ["elevenlabs", "groq", "openai", "deepgram", "gemini", "local"];

const KEY_PAGES: Record<string, string> = {
  "api.groq.com": "https://console.groq.com/keys",
  "api.openai.com": "https://platform.openai.com/api-keys",
  "api.elevenlabs.io": "https://elevenlabs.io/app/settings/api-keys",
  "api.deepgram.com": "https://console.deepgram.com",
  "generativelanguage.googleapis.com": "https://aistudio.google.com/apikey",
};

/** Where to get a key for a known hosted service; "" for local, custom and unencrypted addresses. */
export function keyPage(profile: Pick<Profile, "provider" | "base_url">): string {
  if (profile.provider === "local_whisper") return "";
  try {
    const url = new URL(profile.base_url.trim());
    return url.protocol === "https:" && Object.hasOwn(KEY_PAGES, url.host) ? KEY_PAGES[url.host] : "";
  } catch { return ""; }
}

export interface ServiceItem {
  key: string;
  profile: Profile;
  isNew: boolean;
}

export const newKey = (id: string) => `new:${id}`;

/**
 * Everything the speech service picker offers: the known services in a fixed order (saved or not,
 * so setting one up never moves it), other saved services, a second account being added, and a
 * custom server.
 */
export function serviceItems(saved: Profile[], presets: Profile[], extra: Profile | null): ServiceItem[] {
  const custom = presets.find((p) => !PRESET_IDS.includes(p.id));
  const existing = (profile: Profile): ServiceItem => ({ key: profile.id, profile, isNew: false });
  const added = (profile: Profile): ServiceItem => ({ key: newKey(profile.id), profile, isNew: true });
  const known = PRESET_IDS.flatMap((id) => {
    const profile = saved.find((p) => p.id === id);
    const preset = presets.find((p) => p.id === id);
    return profile ? [existing(profile)] : preset ? [added(preset)] : [];
  });
  return [
    ...known,
    ...saved.filter((p) => !PRESET_IDS.includes(p.id)).map(existing),
    ...(extra ? [added(extra)] : []),
    // The form chooses the id and credential reference of a custom server when it is saved.
    ...(custom ? [{ key: newKey("custom"), isNew: true, profile: { ...custom, id: "", name: "", base_url: "", model: "", api_key_ref: "" } }] : []),
  ];
}
