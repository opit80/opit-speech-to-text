// The one place the UI keeps live app state. Filled by commands at start-up, then by events.
import { api } from "../bridge/api";
import { describeError } from "../bridge/errors";
import { isNewerConfig, saveConfigWithRetry } from "./config-save";
import { onConfigChanged, onPlatformCapabilitiesChanged, onFileProgress, onHotkeyState, onNavigate, onStatus, onUpdateState, type UnlistenFn } from "../bridge/events";
import { mergeFileWork } from "../../features/files/files";
import { resolveLang, translate, type MessageKey, type Params } from "../i18n";
import { parseLocation } from "../navigation/route";
import { navigate } from "../navigation/router.svelte";
import { createSerialQueue } from "../utils/serial";
import { checkUpdateState, keepInstallError } from "../../features/updates/update";
import type { AppConfig, AppInfo, PlatformCapabilities, DictationStatus, FileWork, HotkeyState, Lang, StartupNotice, StyleDefaults, UpdateState } from "../bridge/types";

interface AppState {
  info: AppInfo | null;
  capabilities: PlatformCapabilities | null;
  config: AppConfig | null;
  status: DictationStatus;
  hotkey: HotkeyState;
  lang: Lang;
  notices: StartupNotice[];
  ready: boolean;
  loadError: string | null;
  update: UpdateState;
  updateDismissed: string | null;
  /** Why the last install failed; see `keepInstallError`. */
  updateError: string | null;
  /** The file job as far as update installation cares; see `fileBlocksUpdate`. */
  fileWork: FileWork;
  /** Built-in cleanup style names and prompts; null until `loadStyleDefaults` resolves. */
  styleDefaults: StyleDefaults[] | null;
}

export const app = $state<AppState>({
  info: null,
  capabilities: null,
  config: null,
  status: { state: "idle", cancel_action: null, can_retry: false, waiting: 0, paused: false },
  hotkey: { paused: false, pending: false, error: null },
  lang: resolveLang(null, navigator.language),
  notices: [],
  ready: false,
  loadError: null,
  update: { kind: "idle" },
  updateDismissed: null,
  updateError: null,
  fileWork: { revision: -1, phase: "idle", unsaved: false },
  styleDefaults: null,
});

let styleDefaultsRequest: Promise<void> | null = null;

/** Loads the built-in style defaults once (they never change at runtime); a failure allows a retry. */
export function loadStyleDefaults(): Promise<void> {
  styleDefaultsRequest ??= api.cleanupStyleDefaults().then(
    (defaults) => { app.styleDefaults = defaults; },
    (error: unknown) => { styleDefaultsRequest = null; throw error; },
  );
  return styleDefaultsRequest;
}

function setFileWork(next: FileWork): void {
  app.fileWork = mergeFileWork(app.fileWork, next);
}

let updateRevision = 0;

function setUpdate(state: UpdateState): void {
  updateRevision++;
  app.update = state;
  app.updateError = keepInstallError(app.updateError, state);
}

/** Preserve newer update events when the check command returns late. */
export function checkForUpdates(): Promise<void> {
  return checkUpdateState(api.checkForUpdates, () => updateRevision, setUpdate);
}

/** Reactive in templates: it reads `app.lang`. */
export function t(key: MessageKey, params?: Params): string {
  return translate(app.lang, key, params);
}

export function errorText(error: unknown): string {
  return describeError(error, app.lang);
}

function setConfig(config: AppConfig): void {
  if (!isNewerConfig(app.config, config)) return;
  app.config = config;
  updateLanguage();
}

function updateLanguage(): void {
  app.lang = resolveLang(app.config?.ui_language ?? null, app.info?.system_locale);
  document.documentElement.lang = app.lang;
}

/** Subscribes first (so nothing is missed), then loads. Returns the unsubscribe function. */
export async function initApp(): Promise<() => void> {
  let statusSeen = false;
  let hotkeySeen = false;
  let updateSeen = false;
  const stops: UnlistenFn[] = [];
  let disposed = false;
  let capabilityRequest = 0;
  const stop = () => {
    disposed = true;
    capabilityRequest++;
    stops.splice(0).forEach((unlisten) => unlisten());
  };
  // A host may appear/disappear after startup. A slow earlier read must not replace
  // a newer host state, or update reactive state after this WebView is disposed.
  async function refreshCapabilities() {
    const request = ++capabilityRequest;
    const capabilities = await api.platformCapabilities();
    if (!disposed && request === capabilityRequest) app.capabilities = capabilities;
  }
  try {
    const subscriptions = await Promise.allSettled([
      onStatus((s) => {
        statusSeen = true;
        app.status = s;
      }),
      onConfigChanged(setConfig),
      onHotkeyState((h) => {
        hotkeySeen = true;
        app.hotkey = h;
      }),
      onNavigate((name) => {
        const { route, section } = parseLocation(`#/${name}`);
        navigate(route, section);
      }),
      onUpdateState((u) => {
        updateSeen = true;
        setUpdate(u);
      }),
      onFileProgress(setFileWork),
      onPlatformCapabilitiesChanged(() => {
        void refreshCapabilities().catch(() => {});
      }),
    ]);
    for (const result of subscriptions) {
      if (result.status === "fulfilled") stops.push(result.value);
    }
    for (const result of subscriptions) {
      if (result.status === "rejected") throw result.reason;
    }
    const [info, config, status, hotkey, notices, update, file] = await Promise.all([
      api.appInfo(),
      api.getConfig(),
      api.getStatus(),
      api.getHotkeyState(),
      api.takeStartupNotices(),
      api.getUpdateState(),
      api.fileState(),
      refreshCapabilities(),
    ]);
    setFileWork(file);
    app.info = info;
    setConfig(config);
    updateLanguage();
    if (!statusSeen) app.status = status;
    if (!hotkeySeen) app.hotkey = hotkey;
    if (!updateSeen) setUpdate(update);
    app.notices = notices;
    app.ready = true;
  } catch (error) {
    app.loadError = describeError(error, app.lang);
    stop();
  }
  return stop;
}

const enqueueSave = createSerialQueue();

/** Queues a save using the latest config when it runs, then adopts what Rust stored. */
export function saveConfig(mutate: (draft: AppConfig) => void): Promise<AppConfig> {
  return enqueueSave(() => saveConfigWithRetry(
    () => {
      if (!app.config) throw new Error("config not loaded");
      return $state.snapshot(app.config) as AppConfig;
    },
    api.getConfig, api.saveConfig, setConfig, mutate,
  ));
}

/** Selects a cleanup style, queued with config saves so neither overwrites the other. */
export function setActiveStyle(id: string): Promise<AppConfig> {
  return enqueueSave(async () => {
    const saved = await api.setActiveStyle(id);
    setConfig(saved);
    return saved;
  });
}

/** The Linux portal's reasons are technical English, so that platform gets one translated text. */
export function hotkeyErrorText(reason: string): string {
  if (app.capabilities?.platform === "linux") return translate(app.lang, "notice.hotkey_failed_linux");
  return translate(app.lang, "notice.hotkey_failed", { reason });
}
