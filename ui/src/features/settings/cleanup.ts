import type { CatalogService, CleanupConfig, CleanupConnection, CleanupPreset } from "../../lib/bridge/types";

/** An address from the catalogue still has a `{NAME}` part, or did before it was filled in. */
export const hasBlank = (baseUrl: string) => /[{}]/.test(baseUrl);

export function chatEndpointIssue(baseUrl: string): "invalid" | "insecure" | null {
  if (hasBlank(baseUrl)) return "invalid";
  try {
    const url = new URL(baseUrl.trim());
    if (!["http:", "https:"].includes(url.protocol) || url.username || url.password || url.search || url.hash) {
      return "invalid";
    }
    // The URL parser normalizes IPv4 to dotted decimal and keeps IPv6 brackets.
    const host = url.hostname;
    const loopback = host === "localhost" || host === "[::1]" || /^127(?:\.\d{1,3}){3}$/.test(host);
    return url.protocol === "http:" && !loopback ? "insecure" : null;
  } catch { return "invalid"; }
}

/** Model IDs stay free-form, including unknown or locally installed models. */
export function cleanupValid(config: CleanupConfig): boolean {
  return !chatEndpointIssue(config.base_url) && !!config.model.trim() && Number.isInteger(config.timeout_seconds)
    && config.timeout_seconds >= 1 && config.timeout_seconds <= 120;
}

/** A service the cleanup form offers: a preset or an entry of the catalogue. */
export interface CleanupService {
  id: string;
  name: string;
  /** Where to get a key; empty for local, custom and catalogue services. */
  key_url: string;
  docs_url: string;
  connection: Pick<CleanupConfig, "base_url" | "model" | "api_key_ref">;
  models: string[];
  /** Shown as a tile without opening the whole list. */
  featured: boolean;
  /** False for services without a plain API key or chat API. */
  supported: boolean;
}

/** Presets first, in their own order, then the rest of the catalogue. */
export function cleanupServices(presets: CleanupPreset[], catalog: CatalogService[]): CleanupService[] {
  const known = new Map(catalog.map((entry) => [entry.id, entry]));
  const listed = new Set(presets.map((preset) => preset.id));
  return [
    ...presets.map(({ id, name, key_url, config: { base_url, model, api_key_ref } }): CleanupService => ({
      id, name, key_url, docs_url: known.get(id)?.docs_url ?? "", connection: { base_url, model, api_key_ref },
      models: known.get(id)?.models ?? [], featured: true, supported: true,
    })),
    ...catalog.filter((entry) => !listed.has(entry.id)).map(({ id, name, base_url, docs_url, models, api_key_ref }): CleanupService => ({
      id, name, key_url: "", docs_url, connection: { base_url, model: models.length === 1 ? models[0] : "", api_key_ref },
      models, featured: false, supported: !!base_url,
    })),
  ];
}

const address = (baseUrl: string) => baseUrl.trim().replace(/\/+$/, "");

/** The service a connection belongs to. The model is free; its key tells apart services that share an address. */
export function cleanupService(config: Pick<CleanupConfig, "base_url" | "model" | "api_key_ref">, services: CleanupService[]): string {
  const url = address(config.base_url);
  const same = services.filter((s) => s.id !== "custom" && url && address(s.connection.base_url) === url);
  const match = same.find((s) => s.connection.api_key_ref === config.api_key_ref)
    ?? same.find((s) => s.connection.model === config.model)
    ?? same[0]
    // Filling in an address changes it, so the key reference identifies these services.
    ?? services.find((s) => hasBlank(s.connection.base_url) && s.connection.api_key_ref === config.api_key_ref);
  return match?.id ?? "custom";
}

/**
 * The connection form owns only the shared connection fields; styles, the active style and the
 * legacy prompt always come from the live config, so saving or testing the form never reverts a
 * style edit made since the form was opened. A service that is left is remembered with its model.
 */
export function withLiveStyles(connection: CleanupConfig, live: CleanupConfig): CleanupConfig {
  return {
    ...connection,
    prompt_override: live.prompt_override,
    active_style_id: live.active_style_id,
    styles: structuredClone(live.styles),
    recent: remember(connection, live),
  };
}

const sameService = (a: Pick<CleanupConnection, "base_url" | "api_key_ref">, b: typeof a) =>
  address(a.base_url) === address(b.base_url) && a.api_key_ref === b.api_key_ref;

function remember(next: CleanupConfig, live: CleanupConfig): CleanupConnection[] {
  const recent = structuredClone(live.recent);
  if (sameService(next, live) || !live.base_url.trim() || !live.model.trim()) return recent;
  const { base_url, model, api_key_ref, reasoning_effort } = live;
  return [{ base_url, model, api_key_ref, reasoning_effort }, ...recent.filter((c) => !sameService(c, live))].slice(0, 12);
}

/** The connection a service had when it was last used. */
export function recentConnection(id: string, live: CleanupConfig, services: CleanupService[]): CleanupConnection | undefined {
  return live.recent.find((connection) => cleanupService(connection, services) === id);
}

/** The services that work without further setup, in their fixed order; the one in use is always listed. */
export function readyServices(live: CleanupConfig, services: CleanupService[], stored: (ref: string) => boolean): CleanupService[] {
  const current = cleanupService(live, services);
  return services.filter((service) => {
    if (service.id === current) return true;
    const used = recentConnection(service.id, live, services);
    // A server on this computer is only listed after it was used: nothing tells whether it runs.
    if (!used && (!service.featured || service.connection.api_key_ref === null)) return false;
    const connection = { ...live, ...(used ?? service.connection) };
    return cleanupValid(connection) && (connection.api_key_ref === null || stored(connection.api_key_ref));
  });
}

/** Hosted services need only a key and a model; other addresses must remain editable. */
export function cleanupShowsConnection(config: CleanupConfig, services: CleanupService[]): boolean {
  const service = services.find((s) => s.id === cleanupService(config, services));
  return !service || service.id === "custom" || service.connection.api_key_ref === null
    || hasBlank(service.connection.base_url) || config.api_key_ref !== service.connection.api_key_ref;
}

/** Picking a service changes its identity, preserving hidden tuning and style values. */
export function withCleanupService(saved: CleanupConfig, preset: CleanupService["connection"] | CleanupConnection): CleanupConfig {
  return {
    ...saved, base_url: preset.base_url, model: preset.model, api_key_ref: preset.api_key_ref,
    reasoning_effort: "reasoning_effort" in preset ? preset.reasoning_effort : saved.reasoning_effort,
  };
}

/** Saving a key or key-free connection authorizes verification; turning cleanup off does not. */
export function cleanupSaveNeedsTest(config: CleanupConfig, keySaved: boolean, wasEnabled: boolean): boolean {
  return keySaved || (config.api_key_ref === null && !(wasEnabled && !config.enabled));
}

/** A raw-style result never contacted the provider, so it cannot establish a working key. */
export function cleanupEnabledAfterTest(
  enabled: boolean, credentialSaved: boolean, outcome: "passed" | "failed" | "skipped",
): boolean {
  return enabled || (credentialSaved && outcome === "passed");
}

/** A response for an older connection must not enable a newer connection saved elsewhere. */
export function sameCleanupConnection(a: CleanupConfig, b: CleanupConfig): boolean {
  return a.base_url === b.base_url && a.model === b.model && a.api_key_ref === b.api_key_ref
    && a.timeout_seconds === b.timeout_seconds && a.reasoning_effort === b.reasoning_effort;
}
