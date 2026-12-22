<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, loadStyleDefaults, saveConfig, setActiveStyle, t } from "../../lib/state/app.svelte";
  import { chatEndpointIssue, cleanupEnabledAfterTest, cleanupSaveNeedsTest, sameCleanupConnection, cleanupService, cleanupServices, cleanupShowsConnection, cleanupValid, hasBlank, recentConnection, withCleanupService, withLiveStyles, type CleanupService } from "./cleanup";
  import { toast } from "../../lib/state/toast.svelte";
  import type { CleanupConfig, CleanupTestResult } from "../../lib/bridge/types";
  import { rise } from "../../lib/utils/motion";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Field from "../../lib/components/Field.svelte";
  import ChoiceTiles, { type ChoiceTile } from "../../lib/components/ChoiceTiles.svelte";
  import Dialog from "../../lib/components/Dialog.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import PickerDialog, { type PickerItem } from "../../lib/components/PickerDialog.svelte";
  import ApiKeyField from "../profiles/ApiKeyField.svelte";
  import { styleDisplayName } from "../dictation/styles";
  import { cleanupConnectionReady } from "../dictation/voice-modes";
  import { routeHash } from "../../lib/navigation/route";
  import { leaving } from "../../lib/navigation/router.svelte";
  import { trackUnsaved } from "../../lib/navigation/unsaved";
  import { serviceName } from "./service-name";
  import ServiceCard from "./ServiceCard.svelte";
  import Switch from "../../lib/components/Switch.svelte";

  let { onkeysaved }: {
    /** Called after a key is stored, including through the test action. */
    onkeysaved?: () => void;
  } = $props();
  // A form draft, never an independent live config. Saving uses the shared serialized chain.
  let draft = $state<CleanupConfig>(untrack(() => structuredClone($state.snapshot(app.config!.cleanup))));
  // The draft before anything was typed; only looking at another service is not a change to lose.
  let untouched = $state.raw<CleanupConfig>(untrack(() => $state.snapshot(draft) as CleanupConfig));
  // Several thousand model names that never change: no deep reactivity.
  let services = $state.raw<CleanupService[]>([]);
  let servicesOpen = $state(false);
  let modelsOpen = $state(false);
  let loaded = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let keyInput = $state("");
  // Which key names have a stored key; missing until checked.
  let keys = $state<Record<string, boolean>>({});
  // Bumped after a key is stored or removed, so the key field shows the stored state again.
  let keyVersion = $state(0);
  let needsSetup = $state(false);
  let skipped = $state(false);
  let toggleBusy = $state(false);
  let revision = $state(0);
  let styleBusy = $state(false);
  let removeOpen = $state(false);
  let removeBusy = $state(false);
  let removeError = $state<string | null>(null);
  let root = $state<HTMLElement>();
  let result = $state<CleanupTestResult | null>(null);
  let resultFor = $state("");
  let disposed = false;
  const valid = $derived(!!draft && cleanupValid(draft));
  const insecureEndpoint = $derived(chatEndpointIssue(draft.base_url) === "insecure");
  const selected = $derived(cleanupService(draft, services));
  const service = $derived(services.find((s) => s.id === selected));
  const live = $derived(app.config!.cleanup);
  const savedService = $derived(cleanupService(live, services));
  const storedKey = $derived(!!draft.api_key_ref && keys[draft.api_key_ref] === true);
  const liveReady = $derived(cleanupConnectionReady(live, !!live.api_key_ref && keys[live.api_key_ref] === true));
  const changed = $derived(!sameCleanupConnection(draft, live));
  const dirty = $derived(changed || !!keyInput.trim());
  const usable = $derived(draft.api_key_ref === null || storedKey || !!keyInput.trim());
  $effect(() => trackUnsaved(() => !busy && (!!keyInput.trim() || !sameCleanupConnection(draft, untouched))));
  // A new object after a refused or failed change makes the switch show the live value again.
  const view = $derived.by(() => { void revision; return { enabled: live.enabled }; });
  const activeStyle = $derived(live.styles.find((s) => s.id === live.active_style_id));
  const styleTiles = $derived(live.styles.map((style) => ({ value: style.id, label: styleDisplayName(style, app.styleDefaults, app.lang) })));
  const tiles = $derived(services.filter((s) => s.featured || s.id === selected || s.id === savedService).map((preset): ChoiceTile => {
    const label = serviceName(preset);
    // The saved connection may use its own key name.
    const ref = preset.id === savedService ? live.api_key_ref : preset.connection.api_key_ref;
    if (preset.id === savedService && liveReady) {
      return { value: preset.id, label, active: live.enabled, tone: live.enabled ? "success" : undefined, note: t(live.enabled ? "services.in_use" : "services.ready") };
    }
    if (preset.id === savedService && live.enabled && ref && keys[ref] === false) return { value: preset.id, label, active: true, tone: "warning", note: t("services.key_needed") };
    if (ref && keys[ref]) return { value: preset.id, label, note: t("services.ready") };
    return { value: preset.id, label };
  }));
  const serviceItems = $derived(services.map((s): PickerItem => ({
    value: s.id,
    label: serviceName(s),
    note: s.id === "custom" ? t("profiles.provider.openai") : s.connection.base_url.replace(/^https?:\/\//, ""),
    unavailable: s.supported ? undefined : t("services.unsupported"),
  })));
  const modelItems = $derived((service?.models ?? []).map((model): PickerItem => ({ value: model, label: model })));
  const showConnection = $derived(cleanupShowsConnection(draft, services));
  // The test uses the active style, so switching it hides an earlier result too.
  const signature = $derived(JSON.stringify([draft, app.config?.cleanup.active_style_id]));

  // The key state of every service, for the tiles and the key field.
  $effect(() => {
    void keyVersion;
    const refs = [...new Set([live.api_key_ref, draft.api_key_ref, ...services.filter((s) => s.featured).map((s) => s.connection.api_key_ref)].flatMap((ref) => ref ? [ref] : []))];
    let stale = false;
    Promise.all(refs.map(async (ref) => [ref, await api.hasApiKey(ref)] as const))
      .then((entries) => { if (!stale && !disposed) keys = Object.fromEntries(entries); })
      .catch((e: unknown) => { if (!stale && !disposed) error = errorText(e); });
    return () => { stale = true; };
  });

  // Built-in style names arrive asynchronously; until then the stored names are shown.
  $effect(() => { loadStyleDefaults().catch(() => {}); });

  // Opened from the dictation page to change this service, which is below the speech service.
  $effect(() => {
    if (!loaded || leaving.focus !== "cleanup") return;
    leaving.focus = null;
    void tick().then(() => root?.scrollIntoView({ block: "start" }));
  });

  async function setEnabled(on: boolean) {
    if (toggleBusy) return;
    needsSetup = on && !liveReady;
    if (needsSetup) {
      await tick();
      revision++;
      root?.querySelector<HTMLElement>('input[type="password"], input[type="url"]')?.focus();
      return;
    }
    toggleBusy = true;
    error = null;
    try {
      await saveConfig((c) => { c.cleanup.enabled = on; });
    } catch (e) {
      if (!disposed) { error = errorText(e); revision++; }
    } finally {
      if (!disposed) toggleBusy = false;
    }
  }

  async function pickStyle(id: string) {
    if (styleBusy) return;
    styleBusy = true;
    error = null;
    try { await setActiveStyle(id); }
    catch (e) { if (!disposed) error = errorText(e); }
    finally { if (!disposed) styleBusy = false; }
  }

  async function removeKey() {
    const ref = draft.api_key_ref;
    if (!ref || removeBusy) return;
    removeBusy = true;
    removeError = null;
    try {
      await api.deleteApiKey(ref, { kind: "cleanup" });
      if (disposed) return;
      keys[ref] = false;
      keyVersion++;
      result = null;
      removeOpen = false;
      onkeysaved?.();
    } catch (e) { if (!disposed) removeError = errorText(e); }
    finally { if (!disposed) removeBusy = false; }
  }

  onMount(() => {
    void load();
    return () => { disposed = true; keyInput = ""; };
  });

  async function load() {
    error = null;
    try {
      const [presets, catalog] = await Promise.all([api.cleanupPresets(), api.cleanupCatalog()]);
      if (!disposed) { services = cleanupServices(presets, catalog); loaded = true; }
    } catch (e) { if (!disposed) error = errorText(e); }
  }

  function adopt(next: CleanupConfig) {
    draft = next;
    untouched = $state.snapshot(draft) as CleanupConfig;
  }

  function choose(id: string) {
    const preset = services.find((s) => s.id === id);
    if (!preset?.supported || id === selected) return;
    // Going back to the service in use restores its saved connection.
    adopt(id === savedService ? structuredClone($state.snapshot(live)) : withCleanupService(draft, recentConnection(id, live, services) ?? preset.connection));
    keyInput = "";
    error = null;
    result = null;
    skipped = false;
  }

  async function storeKey(config: CleanupConfig) {
    if (config.api_key_ref && keyInput.trim()) {
      await api.setApiKey(config.api_key_ref, keyInput, { kind: "cleanup" });
      keyInput = "";
      keys[config.api_key_ref] = true;
      keyVersion++;
      needsSetup = false;
      onkeysaved?.();
      return true;
    }
    return false;
  }

  async function save() { await verify(true); }
  async function test() { await verify(false); }

  async function verify(saveSettings: boolean) {
    if (!draft || busy || !valid || !app.config) return;
    busy = true;
    error = null;
    result = null;
    skipped = false;
    const wasEnabled = app.config.cleanup.enabled;
    // The switch saves by itself, so the form always keeps the live value.
    const config = { ...$state.snapshot(draft), enabled: wasEnabled };
    const switching = changed;
    try {
      const keySaved = await storeKey(config);
      if (disposed) return;
      // The Test action also stores a newly entered key. Persist its connection so any
      // successful auto-enable applies to the connection that was actually tested.
      const persist = saveSettings || keySaved;
      const credentialSaved = persist && (cleanupSaveNeedsTest(config, keySaved, wasEnabled) || switching);
      if (persist) {
        const saved = await saveConfig((c) => { c.cleanup = withLiveStyles(config, c.cleanup); });
        if (!disposed) adopt(structuredClone(saved.cleanup));
      }
      if (disposed || !app.config) return;
      if (!saveSettings || credentialSaved) {
        const tested = withLiveStyles(config, $state.snapshot(app.config.cleanup));
        const outcome = tested.active_style_id === "raw" ? "skipped" : "passed";
        if (!disposed) skipped = outcome === "skipped";
        // Raw mode returns a local no-op result; it provides no connection proof.
        const answer = outcome === "skipped" && saveSettings ? null : await api.testCleanup(tested);
        if (cleanupEnabledAfterTest(false, credentialSaved, outcome)) {
          const saved = await saveConfig((c) => {
            if (sameCleanupConnection(c.cleanup, tested)) {
              c.cleanup.enabled = cleanupEnabledAfterTest(c.cleanup.enabled, credentialSaved, outcome);
            }
          });
          if (!disposed) adopt(structuredClone(saved.cleanup));
        }
        if (!disposed && answer && sameCleanupConnection(draft, tested)) {
          result = answer;
          resultFor = JSON.stringify([$state.snapshot(draft), tested.active_style_id]);
        }
      }
      if (!disposed && persist) toast(t("common.saved"));
    } catch (e) { if (!disposed) error = errorText(e); }
    finally { if (!disposed) busy = false; }
  }
</script>

<div bind:this={root}>
<ServiceCard icon="wand" title={t("cleanup.title")}>
  {#snippet aside()}
    <Switch label={t("services.enabled")} ariaLabel={`${t("services.enabled")}: ${t("cleanup.title")}`} info={t("cleanup.privacy")}
      checked={view.enabled} disabled={!loaded || toggleBusy || busy} onchange={(on) => void setEnabled(on)} />
  {/snippet}
  {#if !loaded}
    <p class="muted" role="status">{t("common.loading")}</p>
    {#if error}<Banner tone="error">{error}{#snippet action()}<Button onclick={() => void load()}>{t("common.reload")}</Button>{/snippet}</Banner>{/if}
  {:else}
  <form class="stack" aria-busy={busy} onsubmit={(e) => { e.preventDefault(); if (dirty) void save(); }}>
    {#if needsSetup}<Banner tone="info">{t("services.need_key_first")}</Banner>{/if}
    <ChoiceTiles dense legend={t("cleanup.preset")} options={tiles} value={selected} disabled={busy} onchange={choose} />
    <div><Button disabled={busy} aria-haspopup="dialog" onclick={() => servicesOpen = true}><Icon name="search" />{t("services.all", { count: services.filter((s) => !["local", "custom"].includes(s.id)).length })}</Button></div>
    <fieldset class="stack" disabled={busy}>
      {#if showConnection}
        <Field label={t("profiles.base_url")} error={hasBlank(draft.base_url) ? t("services.fill_address") : null}>
          {#snippet children(id, describedBy)}<input {id} type="url" class="mono" bind:value={draft.base_url} aria-describedby={describedBy} autocomplete="off" spellcheck="false" required />{/snippet}
        </Field>
      {/if}
      <Field label={t("profiles.model")}>
        {#snippet children(id)}
          <div class="model">
            <input {id} class="mono" bind:value={draft.model} placeholder={t("services.model_placeholder")} autocomplete="off" spellcheck="false" required />
            {#if modelItems.length > 1}<Button aria-haspopup="dialog" onclick={() => modelsOpen = true}>{t("services.choose_model")}</Button>{/if}
          </div>
        {/snippet}
      </Field>
      {#if showConnection}
        <Switch label={t("profiles.needs_key")} checked={draft.api_key_ref !== null}
          onchange={(on) => { draft.api_key_ref = on ? service?.connection.api_key_ref ?? "cleanup-custom" : null; keyInput = ""; }} />
      {/if}
      {#if draft.api_key_ref !== null}
        {#key `${draft.api_key_ref}:${keyVersion}`}
          <ApiKeyField bind:value={keyInput} stored={storedKey} url={service?.key_url || service?.docs_url} docs={!service?.key_url} onremove={() => { removeError = null; removeOpen = true; }} />
        {/key}
      {/if}
      {#if showConnection || draft.reasoning_effort}
        <details>
          <summary>{t("settings.advanced")}</summary>
          <div class="pair more-body">
            <Field label={t("cleanup.timeout")}>
              {#snippet children(id)}<input {id} type="number" min="1" max="120" step="1" bind:value={draft.timeout_seconds} required />{/snippet}
            </Field>
            <Field label={t("cleanup.reasoning")} info={t("cleanup.reasoning_hint")}>
              {#snippet children(id, describedBy)}<input {id} value={draft.reasoning_effort ?? ""} aria-describedby={describedBy}
                onchange={(e) => { draft.reasoning_effort = e.currentTarget.value.trim() || null; }} />{/snippet}
            </Field>
          </div>
        </details>
      {/if}
    </fieldset>
    <div class="style">
      <div class="style-head">
        <h3>{t("services.style")}</h3>
        <a href={routeHash("settings", "styles")} data-section="styles">{t("services.edit_styles")}</a>
      </div>
      <ChoiceTiles compact legend={t("services.style")} options={styleTiles} value={live.active_style_id} onchange={(id) => void pickStyle(id)} />
      {#if live.active_style_id === "raw"}<p class="muted note">{t("services.raw_note")}</p>{/if}
    </div>
    {#if !valid && dirty && draft.model.trim() && !hasBlank(draft.base_url)}<Banner tone="warning">{t(insecureEndpoint ? "error.kind.insecure_endpoint" : "cleanup.invalid")}</Banner>{/if}
    {#if error}<Banner tone="error">{error}</Banner>{/if}
    {#if result && !skipped && resultFor === signature && !keyInput}
      <div class="result" role="status" in:rise>
        <p class="connected"><Icon name="check" />{t("cleanup.tested_style", { style: result.style })}</p>
        <dl>
          <div><dt>{t("cleanup.before")}</dt><dd class="muted">{result.before}</dd></div>
          <div><dt>{t("cleanup.after")}</dt><dd>{result.after}</dd></div>
        </dl>
      </div>
    {/if}
    <div class="actions">
      <p class="muted" role="status">{busy ? t("services.testing") : ""}</p>
      <Button disabled={!valid || !usable || busy || activeStyle?.id === "raw"} onclick={() => void test()}>{t("cleanup.test")}</Button>
      {#if dirty}<Button type="submit" variant="primary" {busy} disabled={!valid || !usable}>{t(changed || !live.enabled ? "services.save_use" : "common.save")}</Button>{/if}
    </div>
  </form>
  {/if}
</ServiceCard>
</div>

<PickerDialog bind:open={servicesOpen} title={t("cleanup.preset")} searchLabel={t("services.search")} items={serviceItems} value={selected} onpick={choose} />
<PickerDialog bind:open={modelsOpen} title={t("profiles.model")} searchLabel={t("services.search_model")} items={modelItems} value={draft.model} onpick={(model) => draft.model = model} />

<Dialog bind:open={removeOpen} title={t("profiles.remove_key_title")}>
  {#if removeError}<Banner tone="error">{removeError}</Banner>{/if}
  {#snippet actions()}
    <Button disabled={removeBusy} onclick={() => removeOpen = false}>{t("common.cancel")}</Button>
    <Button variant="danger" busy={removeBusy} onclick={() => void removeKey()}>{t("common.remove")}</Button>
  {/snippet}
</Dialog>

<style>
  form { gap: var(--space-4); }
  fieldset { border: 0; margin: 0; padding: 0; min-width: 0; }
  input { width: 100%; }
  .model { display: flex; align-items: center; gap: var(--space-2); }
  .model input { flex: 1; min-width: 0; }
  h3 { font-size: var(--text-md); font-weight: 600; }
  summary { font-weight: 600; }
  .more-body { margin-top: var(--space-3); }
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: var(--space-3); align-items: start; }
  .style { display: flex; flex-direction: column; gap: var(--space-2); }
  .style-head { display: flex; align-items: center; justify-content: space-between; gap: var(--space-3); }
  .note { font-size: var(--text-sm); }
  .result { padding: var(--space-3) var(--space-4); border-radius: var(--radius); background: var(--control); }
  .connected { display: inline-flex; align-items: center; gap: var(--space-1); color: var(--success); }
  dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: var(--space-4); margin: var(--space-2) 0 0; }
  dt { color: var(--text-muted); font-size: var(--text-sm); }
  dd { margin: 0; user-select: text; overflow-wrap: anywhere; white-space: pre-wrap; }
  .actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: var(--space-2); }
  .actions p { flex: 1 1 0; }
</style>
