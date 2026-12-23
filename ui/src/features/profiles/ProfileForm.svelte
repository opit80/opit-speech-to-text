<script module lang="ts">
  export interface ConnectionCheck {
    state: "busy" | "ok" | "failed";
    error?: string;
  }

  /** Thrown by `onsave` when the API key could not be stored; nothing was saved then. */
  export class KeySaveError extends Error {
    source: unknown;
    constructor(source: unknown) {
      super("the API key could not be stored");
      this.source = source;
    }
  }
</script>

<script lang="ts">
  import { revealFieldErrors } from "../../lib/utils/reveal-field-errors";
  import { untrack } from "svelte";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, t } from "../../lib/state/app.svelte";
  import type { MessageKey } from "../../lib/i18n";
  import {
    PROVIDER_KEYS, fixedAudioFormat, newProfileKeyRef, profileKeyNonce, profileProblems, storedAudioFormat, transcriptionLanguages, uniqueProfileId, type ProfileProblem,
  } from "./profiles";
  import type { Profile } from "../../lib/bridge/types";
  import { rise } from "../../lib/utils/motion";
  import { trackUnsaved } from "../../lib/navigation/unsaved";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Dialog from "../../lib/components/Dialog.svelte";
  import Field from "../../lib/components/Field.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import Select from "../../lib/components/Select.svelte";
  import Switch from "../../lib/components/Switch.svelte";
  import ApiKeyField from "./ApiKeyField.svelte";
  import LocalSettings from "./LocalSettings.svelte";
  import { keyPage } from "./service-list";

  interface Props {
    profile: Profile;
    all: Profile[];
    isNew: boolean;
    /** The service new dictations use. */
    active: boolean;
    /** Result of the check that follows a save. */
    check?: ConnectionCheck | null;
    onsave: (p: Profile, key: string | null, use: boolean) => Promise<void>;
    onuse: () => Promise<void>;
    ondelete: () => void;
    /** Adds a second account of the same service; only for saved, known services. */
    onduplicate?: () => void;
    onkeyremoved: () => void;
  }
  let { profile, all, isNew, active, check = null, onsave, onuse, ondelete, onduplicate, onkeyremoved }: Props = $props();

  const problemKeys: Record<ProfileProblem, MessageKey> = {
    name: "profiles.problem.name",
    base_url: "profiles.problem.base_url",
    model: "profiles.problem.model",
    fallback_self: "profiles.problem.fallback_self",
    fallback_missing: "profiles.problem.fallback_missing",
  };

  // The form edits a local draft; `original` is the version it started from.
  let original = $state<Profile>(untrack(() => $state.snapshot(profile)));
  let draft = $state<Profile>(untrack(() => $state.snapshot(profile)));
  let touched = $state<Record<string, boolean>>({});
  let keyInput = $state("");
  let keyError = $state<string | null>(null);
  let storedKey = $state(false);
  let saveBusy = $state(false);
  let saveError = $state<string | null>(null);
  let testBusy = $state(false);
  let testOk = $state(false);
  let testError = $state<string | null>(null);
  let removeOpen = $state(false);
  let removeBusy = $state(false);
  let removeError = $state<string | null>(null);
  let useBusy = $state(false);
  let disposed = false;
  let testRequest = 0;

  /** A new custom profile gets its id from its name when it is saved. */
  const derivesId = untrack(() => isNew && !profile.id);
  const keyNonce = profileKeyNonce();
  const problems = $derived(profileProblems(draft, all));
  const needsKey = $derived(draft.api_key_ref !== null);
  const edited = $derived(!!keyInput || canonical($state.snapshot(draft)) !== canonical($state.snapshot(original)));
  const dirty = $derived(isNew || edited);
  const usable = $derived(!needsKey || storedKey || !!keyInput);
  /** Known services need no address; it moves under "Advanced". Fixed, so fields never jump while typing. */
  const known = untrack(() => !isNew ? !!keyPage(profile) || profile.provider === "local_whisper" : !!profile.id);
  const fallbackName = $derived(all.find((p) => p.id === draft.fallback_profile_id)?.name);
  const scribe = $derived(draft.provider === "elevenlabs");
  const local = $derived(draft.provider === "local_whisper");
  const deepgram = $derived(draft.provider === "deepgram");
  const gemini = $derived(draft.provider === "gemini");
  /** Native adapters ignore prompt context and the response format. */
  const native = $derived(scribe || deepgram || gemini);
  const insecure = $derived(draft.base_url.trim().toLowerCase().startsWith("http://"));
  const live = $derived(app.config?.profiles.find((p) => p.id === original.id) ?? null);
  const changedElsewhere = $derived(!isNew && !saveBusy && live !== null && canonical(live) !== canonical(original));
  const languageOptions = $derived(transcriptionLanguages(app.lang, draft.language, t("profiles.language_auto")));
  const fallbackOptions = $derived.by(() => {
    const others = all.filter((p) => p.id !== draft.id).map((p) => ({ value: p.id, label: p.name }));
    const current = draft.fallback_profile_id;
    if (current && !others.some((o) => o.value === current)) others.push({ value: current, label: current });
    return [{ value: "", label: t("common.none") }, ...others];
  });

  function canonical(p: Profile): string {
    return JSON.stringify(p, Object.keys(p).sort());
  }

  function problemFor(...kinds: ProfileProblem[]): string | null {
    const found = problems.find((p) => kinds.includes(p));
    if (!found) return null;
    // A new profile shows a field's problem only once the user has left that field.
    if (isNew && !touched[found] && found !== "fallback_self" && found !== "fallback_missing") return null;
    return t(problemKeys[found]);
  }

  function touch(field: ProfileProblem) {
    touched[field] = true;
  }

  /** The draft as it would be stored. Existing profiles keep their credential references. */
  function resolved(): Profile {
    const p: Profile = $state.snapshot(draft);
    p.name = p.name.trim();
    p.base_url = p.base_url.trim();
    p.model = p.model.trim();
    p.audio_format = storedAudioFormat(p.provider, p.audio_format);
    if (derivesId) {
      const otherIds = all.map((other) => other.id);
      p.id = uniqueProfileId(p.name, otherIds);
    }
    if (p.api_key_ref !== null && (isNew || original.api_key_ref === null)) {
      p.api_key_ref = newProfileKeyRef(p.id, app.config!, keyNonce);
    }
    return p;
  }

  function setNeedsKey(on: boolean) {
    if (on) draft.api_key_ref = original.api_key_ref ?? "";
    else {
      draft.api_key_ref = null;
      keyInput = "";
      keyError = null;
    }
  }

  function reload() {
    if (!live) return;
    const next: Profile = $state.snapshot(live);
    original = next;
    draft = $state.snapshot(next);
    touched = {};
  }

  $effect(() => () => { disposed = true; });
  $effect(() => trackUnsaved(() => edited && !saveBusy));

  // Whether a key is stored under this profile's key name (none yet for an unsaved custom profile).
  $effect(() => {
    const ref = draft.api_key_ref;
    let stale = false;
    storedKey = false;
    if (isNew || !ref) return;
    api.hasApiKey(ref)
      .then((has) => { if (!stale) storedKey = has; })
      .catch((error: unknown) => { if (!stale) keyError = errorText(error); });
    return () => { stale = true; };
  });

  // A connection result only describes the draft it was made with.
  $effect(() => {
    void JSON.stringify(draft);
    void keyInput;
    untrack(() => {
      testRequest++;
      testBusy = false;
      testOk = false;
      testError = null;
    });
  });

  async function testConnection() {
    if (testBusy || disposed) return;
    const request = ++testRequest;
    testBusy = true;
    testOk = false;
    testError = null;
    try {
      await api.testConnection(resolved(), needsKey && keyInput ? keyInput : null);
      if (!disposed && request === testRequest) testOk = true;
    } catch (error) {
      if (!disposed && request === testRequest) testError = errorText(error);
    } finally {
      if (!disposed && request === testRequest) testBusy = false;
    }
  }

  async function use() {
    useBusy = true;
    try { await onuse(); } finally { if (!disposed) useBusy = false; }
  }

  async function save(use: boolean) {
    if (saveBusy || problems.length || disposed) return;
    saveBusy = true;
    saveError = null;
    keyError = null;
    try {
      const p = resolved();
      await onsave(p, p.api_key_ref !== null && keyInput ? keyInput : null, use);
      keyInput = "";
    } catch (error) {
      if (disposed) return;
      if (error instanceof KeySaveError) keyError = errorText(error.source);
      else saveError = errorText(error);
    } finally {
      if (!disposed) saveBusy = false;
    }
  }

  async function removeKey() {
    const ref = draft.api_key_ref;
    if (!ref || removeBusy || disposed) return;
    removeBusy = true;
    removeError = null;
    try {
      await api.deleteApiKey(ref, { kind: "profile", id: original.id });
      if (disposed) return;
      storedKey = false;
      removeOpen = false;
      onkeyremoved();
    } catch (error) {
      if (!disposed) removeError = errorText(error);
    } finally {
      if (!disposed) removeBusy = false;
    }
  }
</script>

{#snippet nameField()}
  <Field label={t("profiles.name")} error={problemFor("name")}>
    {#snippet children(id, describedBy)}
      <input {id} type="text" bind:value={draft.name} onblur={() => touch("name")}
        autocomplete="off" aria-invalid={!!problemFor("name")}
        aria-describedby={describedBy} />
    {/snippet}
  </Field>
{/snippet}

{#snippet addressField()}
  <Field label={t("profiles.base_url")} error={problemFor("base_url")}>
    {#snippet children(id, describedBy)}
      <input {id} type="url" class="mono" bind:value={draft.base_url} onblur={() => touch("base_url")}
        autocomplete="off" spellcheck="false" aria-invalid={!!problemFor("base_url")}
        aria-describedby={[insecure ? `${id}-warning` : "", describedBy ?? ""].filter(Boolean).join(" ") || undefined} />
      {#if insecure}
        <p id={`${id}-warning`} class="warning"><Icon name="warning" />{t("profiles.insecure_warning")}</p>
      {/if}
    {/snippet}
  </Field>
{/snippet}

<form use:revealFieldErrors class="stack" novalidate aria-label={draft.name || t("services.custom")} aria-busy={saveBusy}
  onsubmit={(event) => { event.preventDefault(); if (dirty) void save(!active && usable); }}>
  {#if changedElsewhere}
    <Banner tone="warning">
      {t("profiles.changed_elsewhere")}
      {#snippet action()}<Button onclick={reload}>{t("common.reload")}</Button>{/snippet}
    </Banner>
  {/if}

  {#if !known}{@render nameField()}{@render addressField()}{/if}
  {#if !local && needsKey}
    <ApiKeyField bind:value={keyInput} stored={storedKey} url={keyPage(draft)} error={keyError}
      onremove={() => { removeError = null; removeOpen = true; }} />
  {/if}
  {#if local}<LocalSettings bind:model={draft.model} />{/if}

  <div class="pair">
    {#if !local}
      <Field label={t("profiles.model")} error={problemFor("model")}>
        {#snippet children(id, describedBy)}
          <input {id} type="text" class="mono" bind:value={draft.model} onblur={() => touch("model")}
            autocomplete="off" spellcheck="false" aria-invalid={!!problemFor("model")}
            aria-describedby={describedBy} />
        {/snippet}
      </Field>
    {/if}
    <Select label={t("profiles.language")} options={languageOptions}
      bind:value={() => draft.language, (value) => { draft.language = value; }} />
  </div>

  <details open={!!problemFor("fallback_self", "fallback_missing")}>
    <summary>{t("settings.advanced")}{#if fallbackName}<span class="muted"> · {t("profiles.fallback_badge", { name: fallbackName })}</span>{/if}</summary>
    <div class="stack more-body">
      {#if known}{@render nameField()}{#if !local}{@render addressField()}{/if}{/if}
      <Field label={t("profiles.fallback")} error={problemFor("fallback_self", "fallback_missing")}>
        {#snippet children(id, describedBy)}
          <select {id} aria-describedby={describedBy} aria-invalid={!!problemFor("fallback_self", "fallback_missing")}
            bind:value={() => draft.fallback_profile_id ?? "", (value) => { draft.fallback_profile_id = value || null; }}>
            {#each fallbackOptions as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
          </select>
        {/snippet}
      </Field>
      <div class="pair">
        <Select label={t("profiles.audio_format")} disabled={fixedAudioFormat(draft.provider)}
          options={[{ value: "flac", label: "FLAC" }, { value: "wav", label: "WAV" }]}
          bind:value={() => storedAudioFormat(draft.provider, draft.audio_format), (value) => { draft.audio_format = value === "wav" ? "wav" : "flac"; }} />
        <Select label={t("profiles.response_format")} info={t("profiles.response_format_hint")} disabled={native}
          options={[{ value: "verbose_json", label: "verbose_json" }, { value: "json", label: "json" }]}
          bind:value={() => draft.response_format, (value) => { draft.response_format = value === "verbose_json" ? "verbose_json" : "json"; }} />
      </div>
      <Field label={t("profiles.provider")} info={scribe ? t("profiles.scribe_hint") : deepgram ? t("profiles.deepgram_hint") : gemini ? t("profiles.gemini_hint") : undefined}>
        {#snippet children(id, describedBy)}
          <input {id} type="text" readonly aria-describedby={describedBy} value={t(PROVIDER_KEYS[draft.provider])} />
        {/snippet}
      </Field>
      <Switch label={t("cleanup.profile")} bind:checked={draft.apply_cleanup} />
      <Switch label={t("profiles.apply_rules")} bind:checked={draft.apply_rules} />
      {#if !native}<Switch label={t("profiles.send_prompt")} bind:checked={draft.send_prompt} />{/if}
      {#if !local}
        <Switch label={t("profiles.send_keywords")} info={t(scribe ? "profiles.scribe_keywords_hint" : deepgram ? "profiles.deepgram_keywords_hint" : gemini ? "profiles.gemini_keywords_hint" : "profiles.send_keywords_hint")} bind:checked={draft.send_keywords} />
        <Switch label={t("profiles.needs_key")} bind:checked={() => needsKey, setNeedsKey} />
      {/if}
      {#if !isNew}
        <div class="row">
          {#if onduplicate}<Button onclick={onduplicate}><Icon name="plus" />{t("services.second_account")}</Button>{/if}
          {#if !active}<Button variant="ghost" onclick={ondelete}><Icon name="trash" />{t("common.delete")}</Button>{/if}
        </div>
      {/if}
    </div>
  </details>

  {#if saveError}<Banner tone="error">{saveError}</Banner>{/if}

  <div class="actions">
    <div class="result">
      {#if testBusy || (check?.state === "busy" && !dirty)}<p class="muted" role="status">{t("services.testing")}</p>
      {:else if testOk || (check?.state === "ok" && !dirty && !testError)}<p class="connected" role="status" in:rise><Icon name="check" />{t("profiles.connected")}</p>
      {:else if testError}<p class="failed" role="alert" in:rise>{testError}</p>
      {:else if check?.state === "failed" && !dirty}<p class="failed" role="alert" in:rise>{t("services.saved_not_connected", { reason: check.error ?? "" })}</p>{/if}
    </div>
    <Button data-test-connection busy={testBusy} disabled={saveBusy} onclick={() => void testConnection()}>{t("profiles.test")}</Button>
    {#if dirty && !active && !isNew}<Button disabled={saveBusy || problems.length > 0} onclick={() => void save(false)}>{t("common.save")}</Button>{/if}
    {#if dirty}
      <Button type="submit" variant="primary" busy={saveBusy} disabled={problems.length > 0 || (!active && !usable)}>{t(active ? "common.save" : "services.save_use")}</Button>
    {:else if !active}
      <Button variant="primary" busy={useBusy} disabled={!usable} onclick={() => void use()}>{t("services.use")}</Button>
    {/if}
  </div>
</form>

<Dialog bind:open={removeOpen} title={t("profiles.remove_key_title")}>
  {#if removeError}<Banner tone="error">{removeError}</Banner>{/if}
  {#snippet actions()}
    <Button disabled={removeBusy} onclick={() => removeOpen = false}>{t("common.cancel")}</Button>
    <Button variant="danger" busy={removeBusy} onclick={() => void removeKey()}>{t("common.remove")}</Button>
  {/snippet}
</Dialog>

<style>
  input, select { width: 100%; }
  .pair { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: var(--space-3); align-items: start; }
  summary { font-weight: 600; }
  summary span { font-weight: 400; }
  .more-body { margin-top: var(--space-3); }
  .warning { display: flex; align-items: center; gap: var(--space-2); color: var(--warning); font-size: var(--text-sm); }
  .connected { display: inline-flex; align-items: center; gap: var(--space-1); color: var(--success); }
  .failed { color: var(--danger); overflow-wrap: anywhere; }
  .actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: var(--space-2); }
  .result { flex: 1 1 0; min-width: 0; }
  .result:has(.failed) { flex-basis: 100%; }
</style>
