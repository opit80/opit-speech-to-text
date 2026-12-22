<script lang="ts">
  import History from "../history/History.svelte";
  import { transcriptionLanguages } from "../profiles/profiles";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, loadStyleDefaults, saveConfig, setActiveStyle, t } from "../../lib/state/app.svelte";
  import { onPendingResultsChanged } from "../../lib/bridge/events";
  import { leave, rise, shift } from "../../lib/utils/motion";
  import { formatCombo } from "../dictation/hotkey";
  import { leaving, navigate } from "../../lib/navigation/router.svelte";
  import { styleDisplayName } from "../dictation/styles";
  import { toast } from "../../lib/state/toast.svelte";
  import type { PendingResult, PendingResults } from "../../lib/bridge/types";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Select from "../../lib/components/Select.svelte";
  import DictationControl from "../dictation/DictationControl.svelte";
  import { cleanupService, cleanupServices, readyServices, recentConnection, withCleanupService, withLiveStyles, type CleanupService } from "../settings/cleanup";
  import { serviceName } from "../settings/service-name";
  import { activeKey } from "../profiles/active-key.svelte";
  import { mergePendingResults } from "./pending-results";

  let pending = $state<PendingResults>({ revision: 0, results: [] });
  let recoveryLoading = $state(false);
  let recoveryError = $state<string | null>(null);
  let recoveryBusy = $state<number | null>(null);

  $effect(() => {
    if (app.capabilities?.platform !== "linux") return;
    let cancelled = false;
    let stop: (() => void) | undefined;
    recoveryLoading = true;
    async function load() {
      try {
        const snapshot = await api.pendingResults();
        if (!cancelled) {
          pending = mergePendingResults(pending, snapshot);
          recoveryError = null;
        }
      } catch (error) {
        if (!cancelled) recoveryError = errorText(error);
      } finally {
        if (!cancelled) recoveryLoading = false;
      }
    }
    onPendingResultsChanged(() => void load()).then((unlisten) => {
      if (cancelled) unlisten();
      else { stop = unlisten; void load(); }
    }).catch((error: unknown) => {
      if (!cancelled) { recoveryError = errorText(error); recoveryLoading = false; }
    });
    return () => { cancelled = true; stop?.(); };
  });

  async function retryRecovery() {
    if (recoveryLoading || disposed) return;
    recoveryLoading = true;
    try {
      pending = mergePendingResults(pending, await api.pendingResults());
      if (!disposed) recoveryError = null;
    } catch (error) {
      if (!disposed) recoveryError = errorText(error);
    } finally {
      if (!disposed) recoveryLoading = false;
    }
  }

  async function recoveryAction(item: PendingResult, dismiss: boolean) {
    if (recoveryBusy !== null || disposed) return;
    recoveryBusy = item.id;
    recoveryError = null;
    try {
      if (dismiss) pending = mergePendingResults(pending, await api.dismissPendingResult(item.id));
      else {
        await navigator.clipboard.writeText(item.text);
        if (!disposed) toast(t("common.copied"));
      }
    } catch (error) {
      if (!disposed) recoveryError = errorText(error);
    } finally {
      if (!disposed) recoveryBusy = null;
    }
  }

  const key = activeKey();
  let actionBusy = $state(false);
  let actionError = $state<string | null>(null);
  let profileBusy = $state(false);
  let profileError = $state<string | null>(null);
  let styleBusy = $state(false);
  let styleError = $state<string | null>(null);
  // The latest pick made while a style switch was saving; applied once it finishes.
  let pendingStyle: string | null = null;
  // The style being saved, shown meanwhile so a queued pick does not flash the previous one.
  let styleTarget = $state<string | null>(null);
  let disposed = false;

  const manyServices = $derived((app.config?.profiles.length ?? 0) >= 2);
  const keyProblem = $derived(
    app.status.kind === "missing_key" || app.status.kind === "invalid_key" || app.status.kind === "credentials",
  );

  $effect(() => () => { disposed = true; });

  async function runDictation(action: () => Promise<void>) {
    if (actionBusy || profileBusy || disposed) return;
    actionBusy = true;
    actionError = null;
    try {
      await action();
    } catch (error) {
      if (!disposed) actionError = errorText(error);
    } finally {
      if (!disposed) actionBusy = false;
    }
  }

  function selectedProfile() {
    // Reconcile the native selection after a rejected save, even if config did not change.
    void profileBusy;
    return app.config?.active_profile_id ?? "";
  }

  async function setProfile(id: string) {
    if (profileBusy || actionBusy || disposed || app.status.state !== "idle" || id === app.config?.active_profile_id) return;
    profileBusy = true;
    profileError = null;
    try {
      await api.setActiveProfile(id);
      // The config-changed event owns the live config, including changes from the tray.
    } catch (error) {
      if (!disposed) profileError = errorText(error);
    } finally {
      if (!disposed) profileBusy = false;
    }
  }

  // AI cleanup services that can be used right away. The catalogue never changes: no deep reactivity.
  let services = $state.raw<CleanupService[] | null>(null);
  let serviceKeys = $state.raw<string[]>([]);
  let serviceBusy = $state(false);
  let serviceError = $state<string | null>(null);
  const cleanupOn = $derived(app.config?.cleanup.enabled ?? false);
  const serviceOptions = $derived(services && app.config
    ? readyServices(app.config.cleanup, services, (ref) => serviceKeys.includes(ref)).map((s) => ({ value: s.id, label: serviceName(s) }))
    : [{ value: "", label: t("common.loading") }]);
  // A string, so unrelated config saves do not repeat the lookups.
  const serviceRefs = $derived(!services || !app.config ? "" : [...new Set([
    ...services.filter((s) => s.featured).map((s) => s.connection.api_key_ref), ...app.config.cleanup.recent.map((c) => c.api_key_ref),
  ])].filter(Boolean).join("\n"));

  $effect(() => {
    if (!cleanupOn || services) return;
    Promise.all([api.cleanupPresets(), api.cleanupCatalog()])
      .then(([presets, catalog]) => { if (!disposed) services = cleanupServices(presets, catalog); })
      .catch((error: unknown) => { if (!disposed) serviceError = errorText(error); });
  });

  $effect(() => {
    if (!serviceRefs) return;
    let stale = false;
    Promise.all(serviceRefs.split("\n").map(async (ref) => (await api.hasApiKey(ref)) ? [ref] : []))
      .then((found) => { if (!stale) serviceKeys = found.flat(); })
      .catch((error: unknown) => { if (!stale) serviceError = errorText(error); });
    return () => { stale = true; };
  });

  function selectedService() {
    // Reconcile the native selection after a rejected save, even if config did not change.
    void serviceBusy;
    return services && app.config ? cleanupService(app.config.cleanup, services) : "";
  }

  async function setService(id: string) {
    const all = services;
    const service = all?.find((s) => s.id === id);
    if (!all || !service || serviceBusy || disposed || app.status.state !== "idle" || id === selectedService()) return;
    serviceBusy = true;
    serviceError = null;
    try {
      await saveConfig((c) => {
        c.cleanup = withLiveStyles(withCleanupService(c.cleanup, recentConnection(id, c.cleanup, all) ?? service.connection), c.cleanup);
      });
    } catch (error) {
      if (!disposed) serviceError = errorText(error);
    } finally {
      if (!disposed) serviceBusy = false;
    }
  }

  const editPage = (run: () => void) => ({ label: t("home.edit_page"), run });

  // Built-in style names arrive asynchronously; until then the stored names are shown.
  $effect(() => { loadStyleDefaults().catch(() => {}); });

  const styleOptions = $derived((app.config?.cleanup.styles ?? []).map((style) => ({
    value: style.id, label: styleDisplayName(style, app.styleDefaults, app.lang),
  })));

  function selectedStyle() {
    // Reconcile the native selection after a rejected switch, even if config did not change.
    void styleBusy;
    return styleTarget ?? app.config?.cleanup.active_style_id ?? "clean";
  }

  /**
   * Allowed while recording: Rust applies the new style to the running recording. The picker stays
   * enabled while saving (disabling it would drop keyboard focus); a pick made meanwhile wins afterwards.
   */
  async function setStyle(id: string) {
    if (disposed) return;
    if (styleBusy) { pendingStyle = id; return; }
    if (id === app.config?.cleanup.active_style_id) { styleTarget = null; return; }
    styleBusy = true;
    styleTarget = id;
    styleError = null;
    let failed = false;
    try {
      await setActiveStyle(id);
    } catch (error) {
      failed = true;
      if (!disposed) styleError = errorText(error);
    } finally {
      if (!disposed) styleBusy = false;
    }
    const next = pendingStyle;
    pendingStyle = null;
    if (disposed) return;
    if (!failed && next) void setStyle(next);
    else styleTarget = null;
  }

</script>

<div>
  <h1 class="visually-hidden">{t("home.title")}</h1>
  <div class="home-cards">
    {#if app.capabilities?.platform === "linux" && !app.capabilities.tray}
      <Banner tone="warning">{t("settings.no_tray_linux")}</Banner>
    {/if}
    {#if app.capabilities?.platform === "linux" && (pending.results.length > 0 || recoveryLoading || recoveryError)}
      <section class="card stack" in:rise aria-labelledby="pending-results-title" aria-busy={recoveryLoading}>
        <h2 id="pending-results-title">{t("home.pending_title")}</h2>
        <p class="muted">{t("home.pending_body")}</p>
        {#if recoveryLoading}<p role="status">{t("common.loading")}</p>{/if}
        {#if recoveryError}
          <Banner tone="error">{recoveryError}
            {#snippet action()}<Button busy={recoveryLoading} onclick={() => void retryRecovery()}>{t("common.retry")}</Button>{/snippet}
          </Banner>
        {/if}
        <ul class="recent-list">
          {#each pending.results as item (item.id)}
            <li in:rise out:leave animate:shift>
              <p class="recovery-text">{item.text}</p>
              <div class="row">
                <Button disabled={recoveryBusy !== null} onclick={() => void recoveryAction(item, false)}>{t("common.copy")}</Button>
                <Button variant="ghost" disabled={recoveryBusy !== null} onclick={() => void recoveryAction(item, true)}>{t("common.dismiss")}</Button>
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <DictationControl status={app.status} busy={actionBusy} disabled={profileBusy} feedbackVisible={app.status.state === "error" || !!actionError}
      shortcut={formatCombo(app.config?.hotkey.keys ?? [], app.lang, app.capabilities?.platform)}
      optionsVisible={manyServices || !!app.config?.cleanup.enabled || !!profileError || !!key.error}
      shortcutEnabled={(app.config?.hotkey.enabled ?? false) && !app.hotkey.paused}
      needsKey={key.missing} onaddkey={() => navigate("settings", "service")}
      ontoggle={() => void runDictation(api.toggleDictation)} oncancel={(action) => void runDictation(() => api.cancelDictation(action))}>
      {#snippet options()}
          <div class="stack" aria-busy={profileBusy || key.busy || serviceBusy || styleBusy}>
            {#if manyServices || app.config?.cleanup.enabled}
              <div class="pickers">
                {#if manyServices}
                  <Select label={t("home.profile")} bind:value={selectedProfile, (id) => void setProfile(id)}
                    options={app.config?.profiles.map((profile) => ({ value: profile.id, label: profile.name })) ?? []}
                    disabled={!app.config || app.status.state !== "idle" || profileBusy || actionBusy}
                    action={editPage(() => navigate("settings", "service"))} />
                {/if}
                {#if app.config?.cleanup.enabled}
                  <Select label={t("home.cleanup_service")} bind:value={selectedService, (id) => void setService(id)} options={serviceOptions}
                    disabled={!services || app.status.state !== "idle" || serviceBusy || actionBusy}
                    action={editPage(() => { leaving.focus = "cleanup"; navigate("settings", "service"); })} />
                  <Select label={t("home.style")} bind:value={selectedStyle, (id) => void setStyle(id)} options={styleOptions}
                    action={editPage(() => navigate("settings", "styles"))} />
                {/if}
              </div>
            {/if}
            {#if profileError}<Banner tone="error">{profileError}</Banner>{/if}
            {#if serviceError}<Banner tone="error">{serviceError}</Banner>{/if}
            {#if styleError}<Banner tone="error">{styleError}</Banner>{/if}
            {#if key.error}<Banner tone="error">{key.error}</Banner>{/if}
          </div>
      {/snippet}
      {#snippet feedback()}
      {#if app.status.state === "error"}
        <Banner tone="error">
          {app.status.message}
          {#snippet action()}
            <div class="row">
              {#if app.status.can_retry}
                <Button disabled={actionBusy || profileBusy} onclick={() => void runDictation(api.retryDictation)}>
                  {t("common.retry")}
                </Button>
              {/if}
              {#if keyProblem}
                <Button onclick={() => navigate("settings", "service")}>{t("home.open_profiles")}</Button>
              {/if}
            </div>
          {/snippet}
        </Banner>
      {/if}
      {#if actionError}<Banner tone="error">{actionError}</Banner>{/if}
      {/snippet}
    </DictationControl>
    <History />
  </div>
</div>

<style>
  .home-cards { display: flex; flex-direction: column; gap: var(--space-4); }
  .pickers { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: var(--space-3); }
  .recent-list { list-style: none; padding: 0; margin: 0; }
  li { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-3) 0; }
  li + li { border-top: 1px solid var(--border); }
  .recovery-text { flex: 1; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
