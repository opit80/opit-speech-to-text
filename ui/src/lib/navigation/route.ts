export const ROUTES = ["home", "files", "rules", "settings", "setup"] as const;
export type Route = (typeof ROUTES)[number];

/** Settings pages, each with the page its back link leads to (null: the category list). */
export const SECTION_PARENTS = {
  shortcuts: null, recording: null, service: null, insertion: null, history: null, general: null,
  styles: "service", ask: "service", apps: "insertion", usage: "history",
} as const;
export type SettingsSection = keyof typeof SECTION_PARENTS;

export interface Location {
  route: Route;
  /** Only for `settings`; null is the category list. */
  section: SettingsSection | null;
}

/** Pages that moved; old hashes keep working. */
const MOVED: Record<string, Location> = {
  history: { route: "home", section: null },
  profiles: { route: "settings", section: "service" },
  usage: { route: "settings", section: "usage" },
  "settings/ai": { route: "settings", section: "service" },
};

/** `#/settings/general` → that page; anything unknown → "home". Rust opens `index.html#/<route>`. */
export function parseLocation(hash: string): Location {
  const [name, sub = ""] = hash.replace(/^#\/?/, "").split("?")[0].split("/");
  for (const old of [name, `${name}/${sub}`]) if (Object.hasOwn(MOVED, old)) return MOVED[old];
  if (!(ROUTES as readonly string[]).includes(name)) return { route: "home", section: null };
  const section = name === "settings" && Object.hasOwn(SECTION_PARENTS, sub) ? sub as SettingsSection : null;
  return { route: name as Route, section };
}

export function routeHash(route: Route, section: SettingsSection | null = null): string {
  return section ? `#/${route}/${section}` : `#/${route}`;
}
