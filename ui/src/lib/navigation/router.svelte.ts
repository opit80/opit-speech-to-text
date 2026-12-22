import { parseLocation, routeHash, type Location, type Route, type SettingsSection } from "./route";

export const router = $state<Location>({ ...parseLocation(location.hash) });

window.addEventListener("hashchange", () => {
  Object.assign(router, parseLocation(location.hash));
});

export function navigate(route: Route, section: SettingsSection | null = null): void {
  router.route = route;
  router.section = section;
  const hash = routeHash(route, section);
  if (location.hash !== hash) location.hash = hash;
}
