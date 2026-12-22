<script lang="ts">
  import CleanupMarker from "../dictation/CleanupMarker.svelte";
  import ModeBadge from "../dictation/ModeBadge.svelte";
  import { isVoiceMode } from "../dictation/voice-modes";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, loadStyleDefaults, setActiveStyle, t } from "../../lib/state/app.svelte";
  import { onHistoryAdded, onPendingResultsChanged } from "../../lib/bridge/events";
  import { formatDateTime, formatSeconds } from "../../lib/utils/format";
  import { leave, rise, shift } from "../../lib/utils/motion";
  import { formatCombo } from "../dictation/hotkey";
  import { navigate } from "../../lib/navigation/router.svelte";
  import { styleDisplayName } from "../dictation/styles";
  import { toast } from "../../lib/state/toast.svelte";
  import type { Dictation, PendingResult, PendingResults } from "../../lib/bridge/types";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import PageHeader from "../../lib/components/PageHeader.svelte";
  import Select from "../../lib/components/Select.svelte";
  import DictationControl from "../dictation/DictationControl.svelte";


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

  let recent = $state<Dictation[]>([]);
  let listBusy = $state(true);
  let listError = $state<string | null>(null);
  let missingKey = $state(false);
  let keyBusy = $state(false);
  let keyError = $state<string | null>(null);
  let actionBusy = $state(false);
  let actionError = $state<string | null>(null);
  let profileBusy = $state(false);
  let profileError = $state<string | null>(null);
  let copyingId = $state<number | null>(null);
  let copyError = $state<string | null>(null);
  let styleBusy = $state(false);
  let styleError = $state<string | null>(null);
  // The latest pick made while a style switch was saving; applied once it finishes.
  let pendingStyle: string | null = null;
  // The style being saved, shown meanwhile so a queued pick does not flash the previous one.
  let styleTarget = $state<string | null>(null);
  let disposed = false;
  let listRequest = 0;

  const active = $derived(app.config?.profiles.find((p) => p.id === app.config?.active_profile_id) ?? null);
  const keyProblem = $derived(
    app.status.kind === "missing_key" || app.status.kind === "invalid_key" || app.status.kind === "credentials",
  );

  async function loadRecent() {
    if (disposed) return;
    const request = ++listRequest;
    listBusy = true;
    listError = null;
    try {
      const rows = await api.historyRecent(5, null);
      if (!disposed && request === listRequest) recent = rows.slice(0, 5);
    } catch (error) {
      if (!disposed && request === listRequest) listError = errorText(error);
    } finally {
      if (!disposed && request === listRequest) listBusy = false;
    }
  }

  $effect(() => {
    let unlisten: (() => void) | undefined;
    // Subscribe before the first read, so a completed dictation cannot fall into a gap.
    onHistoryAdded(() => void loadRecent()).then((stop) => {
      if (disposed) stop();
      else {
        unlisten = stop;
        void loadRecent();
      }
    }).catch((error: unknown) => {
      if (!disposed) {
        listError = errorText(error);
        listBusy = false;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  $effect(() => {
    const ref = active?.api_key_ref ?? null;
    let keyDisposed = false;
    missingKey = false;
    keyError = null;
    keyBusy = !!ref;
    if (!ref) return;
    async function checkKey(keyRef: string) {
      try {
        const has = await api.hasApiKey(keyRef);
        if (!keyDisposed) missingKey = !has;
      } catch (error) {
        if (!keyDisposed) keyError = errorText(error);
      } finally {
        if (!keyDisposed) keyBusy = false;
      }
    }
    void checkKey(ref);
    return () => { keyDisposed = true; };
  });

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

  async function copy(item: Dictation) {
    if (copyingId !== null || disposed) return;
    copyingId = item.id;
    copyError = null;
    try {
      await navigator.clipboard.writeText(item.text);
      if (!disposed) toast(t("common.copied"));
    } catch (error) {
      if (!disposed) copyError = errorText(error);
    } finally {
      if (!disposed) copyingId = null;
    }
  }
</script>

<div>
  <PageHeader title={t("home.title")} />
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
      shortcutEnabled={app.config?.hotkey.enabled ?? false} mode={app.capabilities?.platform === "linux" && !app.capabilities.shortcut_release ? "toggle" : app.config?.hotkey.mode ?? "toggle"}
      ontoggle={() => void runDictation(api.toggleDictation)} oncancel={() => void runDictation(api.cancelDictation)}>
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
                <Button onclick={() => navigate("profiles")}>{t("home.open_profiles")}</Button>
              {/if}
            </div>
          {/snippet}
        </Banner>
      {/if}
      {#if actionError}<Banner tone="error">{actionError}</Banner>{/if}
      {/snippet}
    </DictationControl>

    {#if (app.config?.profiles.length ?? 0) >= 2 || app.config?.cleanup.enabled || profileError || keyError || missingKey}
    <section class="card stack" in:rise aria-label={t("home.profile")} aria-busy={profileBusy || keyBusy || styleBusy}>
      {#if (app.config?.profiles.length ?? 0) >= 2}
      <Select label={t("home.profile")}
        bind:value={selectedProfile, (id) => void setProfile(id)}
        options={app.config?.profiles.map((profile) => ({ value: profile.id, label: profile.name })) ?? []}
        disabled={!app.config || app.status.state !== "idle" || profileBusy || actionBusy} />
      {/if}
      {#if profileError}<Banner tone="error">{profileError}</Banner>{/if}
      {#if app.config?.cleanup.enabled}
        <Select label={t("home.style")} bind:value={selectedStyle, (id) => void setStyle(id)} options={styleOptions} />
        {#if styleError}<Banner tone="error">{styleError}</Banner>{/if}
      {/if}
      {#if keyError}<Banner tone="error">{keyError}</Banner>{/if}
      {#if missingKey}
        <Banner tone="warning">
          {t("home.no_key")}
          {#snippet action()}
            <Button onclick={() => navigate("profiles")}>{t("home.add_key")}</Button>
          {/snippet}
        </Banner>
      {/if}
    </section>

    {/if}

    <section class="card stack" aria-labelledby="home-recent">
      <div class="recent-header">
        <h2 id="home-recent">{t("home.recent")}</h2>
        <a href="#/history">{t("home.show_all")}</a>
      </div>
      {#if app.config?.history.enabled === false}
        <p class="muted">{t("home.history_off")} <a href="#/settings">{t("home.open_settings")}</a></p>
      {:else}
        {#if listError}<Banner tone="error">{listError}</Banner>{/if}
        {#if copyError}<Banner tone="error">{copyError}</Banner>{/if}
        <div aria-busy={listBusy}>
          {#if listBusy && recent.length === 0}
            <p class="muted" role="status">{t("common.loading")}</p>
          {:else if recent.length === 0 && !listError}
            <p class="muted">{t("home.empty")}</p>
          {:else if recent.length}
            <ul class="recent-list">
              {#each recent as item (item.id)}
                <li in:rise out:leave animate:shift>
                  <div class="dictation-content">
                    <div class="metadata muted">
                      <time datetime={new Date(item.created_at_ms).toISOString()}>{formatDateTime(item.created_at_ms, app.lang)}</time>
                      <span>{formatSeconds(item.latency_ms, app.lang)}</span>
              {#if isVoiceMode(item.mode)}<ModeBadge mode={item.mode} model={item.cleanup_model} />
              {:else}<CleanupMarker status={item.cleanup_status} model={item.cleanup_model} styleId={item.cleanup_style_id} />{/if}
                    </div>
                    <p class="transcript" class:muted={item.status !== "ok"}>
                      {#if item.status === "failed"}{t("history.failed")} — {t(`error.kind.${item.error_code ?? "rejected"}`)}{:else}
                      {item.status === "empty" ? t("dictation.empty") : item.status === "hallucination" ? t("dictation.hallucination") : item.text}
                      {/if}
                    </p>
                  </div>
                  <Button variant="ghost" aria-label={t("common.copy")} title={t("common.copy")}
                    busy={copyingId === item.id} disabled={copyingId !== null || item.status === "failed"} onclick={() => void copy(item)}>
                    <Icon name="copy" />
                  </Button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}
    </section>
  </div>
</div>

<style>
  .home-cards { display: flex; flex-direction: column; gap: var(--space-4); }
  .recent-header { display: flex; align-items: baseline; justify-content: space-between; gap: var(--space-3); flex-wrap: wrap; }
  a { color: var(--accent); text-underline-offset: 2px; }
  a:hover { color: var(--accent-hover); }
  .recent-list { list-style: none; padding: 0; margin: 0; }
  li { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-3) 0; }
  li + li { border-top: 1px solid var(--border); }
  .dictation-content { flex: 1; min-width: 0; }
  .metadata { display: flex; justify-content: space-between; gap: var(--space-3); flex-wrap: wrap; font-size: var(--text-sm); margin-bottom: var(--space-1); }
  .recovery-text { flex: 1; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .transcript { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; white-space: pre-wrap; }
</style>
