import { parseLocation, routeHash, type Location, type Route, type SettingsSection } from "./route";
import { hasUnsaved } from "./unsaved";

export const router = $state<Location>({ ...parseLocation(location.hash) });

/** The page the user asked for while the open one has unsaved input; App asks whether to leave. */
export const leaving = $state<{
  target: Location | null;
  /** Part of the next page to bring into view, set just before navigating to it. */
  focus: "cleanup" | null;
}>({ target: null, focus: null });

const isOpen = (page: Location) => page.route === router.route && page.section === router.section;

window.addEventListener("hashchange", () => {
  const next = parseLocation(location.hash);
  if (isOpen(next)) return;
  if (hasUnsaved()) {
    // The address already changed (a link, or Back); put the open page's own one back.
    history.replaceState(null, "", routeHash(router.route, router.section));
    leaving.target = next;
    return;
  }
  Object.assign(router, next);
});

function go({ route, section }: Location): void {
  router.route = route;
  router.section = section;
  const hash = routeHash(route, section);
  if (location.hash !== hash) location.hash = hash;
}

export function navigate(route: Route, section: SettingsSection | null = null): void {
  if (!isOpen({ route, section }) && hasUnsaved()) leaving.target = { route, section };
  else go({ route, section });
}

export function leavePage(): void {
  const target = leaving.target;
  leaving.target = null;
  if (target) go(target);
}

export function stayOnPage(): void {
  leaving.target = null;
  leaving.focus = null;
}
