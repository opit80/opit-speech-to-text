<script lang="ts">
  import { tick, untrack } from "svelte";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, saveConfig, t } from "../../lib/state/app.svelte";
  import { supportsLiveText, uniqueProfileId } from "./profiles";
  import { toast } from "../../lib/state/toast.svelte";
  import type { Profile } from "../../lib/bridge/types";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Dialog from "../../lib/components/Dialog.svelte";
  import ChoiceTiles, { type ChoiceTile } from "../../lib/components/ChoiceTiles.svelte";
  import ProfileForm, { KeySaveError, type ConnectionCheck } from "./ProfileForm.svelte";
  import { keyPage, newKey, serviceItems, type ServiceItem } from "./service-list";

  let presets = $state<Profile[]>([]);
  let presetsBusy = $state(true);
  let presetsError = $state<string | null>(null);
  let keyState = $state<Record<string, boolean>>({});
  let keysError = $state<string | null>(null);
  let keysRevision = $state(0);
  // The service whose form is shown; null follows the active one.
  let selected = $state<string | null>(null);
  // Forms stay mounted once opened, so looking at another service keeps what was typed.
  let opened = $state<string[]>([]);
  // Bumped after a save: that form starts again from the stored values.
  let sessions = $state<Record<string, number>>({});
  let checks = $state<Record<string, ConnectionCheck>>({});
  let extra = $state<Profile | null>(null);
  let root = $state<HTMLElement>();
  let listError = $state<string | null>(null);
  let deleteTarget = $state<Profile | null>(null);
  let deleteOpen = $state(false);
  let deleteBusy = $state(false);
  let deleteError = $state<string | null>(null);
  let disposed = false;

  const profiles = $derived(app.config?.profiles ?? []);
  const activeId = $derived(app.config?.active_profile_id ?? "");
  // The marker matters only while live text is switched on.
  const liveText = $derived(app.config?.recording.live_text ?? false);
  const items = $derived(serviceItems(profiles, presets, extra));
  const current = $derived(items.some((item) => item.key === selected) ? selected! : activeId);
  const tiles = $derived(items.map(tile));

  function tile({ key, profile, isNew }: ServiceItem): ChoiceTile {
    const local = profile.provider === "local_whisper";
    const label = isNew && !profile.id ? t("services.custom") : local && isNew ? t("profiles.preset.local") : profile.name;
    if (isNew) {
      return { value: key, label, note: t(local ? "services.on_device" : profile.id === "elevenlabs" ? "services.recommended" : profile.id ? "services.key_needed" : "profiles.provider.openai") };
    }
    const noKey = !!profile.api_key_ref && keyState[profile.api_key_ref] === false;
    const active = key === activeId;
    const state = t(noKey ? "services.key_needed" : active ? "services.in_use" : "services.ready");
    return {
      value: key, label, tone: noKey ? "warning" : active ? "success" : undefined,
      note: liveText && supportsLiveText(profile.provider) ? `${state} · ${t("profiles.live_badge")}` : state,
    };
  }

  async function loadPresets() {
    presetsBusy = true;
    presetsError = null;
    try {
      const loaded = await api.profilePresets();
      if (!disposed) presets = app.capabilities?.local_models === false ? loaded.filter((preset) => preset.provider !== "local_whisper") : loaded;
    } catch (error) {
      if (!disposed) presetsError = errorText(error);
    } finally {
      if (!disposed) presetsBusy = false;
    }
  }

  $effect(() => {
    untrack(() => void loadPresets());
    return () => { disposed = true; };
  });

  // "No key" badges: re-checked on every adopted config and after the form closes.
  $effect(() => {
    void keysRevision;
    const refs = [...new Set(profiles.flatMap((p) => (p.api_key_ref ? [p.api_key_ref] : [])))];
    let stale = false;
    async function check() {
      try {
        const entries = await Promise.all(refs.map(async (ref) => [ref, await api.hasApiKey(ref)] as const));
        if (!stale && !disposed) { keyState = Object.fromEntries(entries); keysError = null; }
      } catch (error) {
        if (!stale && !disposed) keysError = errorText(error);
      }
    }
    void check();
    return () => { stale = true; };
  });

  function select(key: string) {
    if (!opened.includes(current)) opened.push(current);
    selected = key;
  }

  function addSecond(profile: Profile) {
    const ids = profiles.map((p) => p.id);
    const id = uniqueProfileId(profile.name, ids);
    extra = { ...$state.snapshot(profile), id, name: uniqueName(profile.name) };
    select(newKey(id));
    void tick().then(() => root?.querySelector<HTMLElement>("input:checked")?.focus());
  }

  function uniqueName(name: string): string {
    for (let n = 2; ; n++) if (!profiles.some((p) => p.name === `${name} ${n}`)) return `${name} ${n}`;
  }

  async function saveProfile(item: ServiceItem, profile: Profile, key: string | null, use: boolean) {
    const originalId = item.isNew ? null : item.profile.id;
    if (key !== null && profile.api_key_ref) {
      try {
        await api.setApiKey(profile.api_key_ref, key, { kind: "profile", id: profile.id });
      } catch (error) {
        throw new KeySaveError(error);
      }
    }
    await saveConfig((config) => {
      const index = originalId === null ? -1 : config.profiles.findIndex((p) => p.id === originalId);
      if (index >= 0) config.profiles[index] = profile;
      else config.profiles.push(profile);
    });
    if (disposed) return;
    // Not `current`: a new service has just left the list under its old key.
    const shown = (selected ?? activeId) === item.key;
    opened = opened.filter((k) => k !== item.key);
    if (extra?.id === profile.id) extra = null;
    delete checks[profile.id];
    sessions[item.key] = (sessions[item.key] ?? 0) + 1;
    if (shown) selected = profile.id;
    keysRevision++;
    toast(t("profiles.saved"));
    // The form starts again, so its focused button is gone.
    if (shown) void tick().then(() => root?.querySelector<HTMLElement>("[data-shown] [data-test-connection]")?.focus());
    void finishSave(profile, (key !== null || item.isNew) && profile.provider !== "local_whisper", use);
  }

  /** Checks a new key or service and switches to it only when it answers. */
  async function finishSave(profile: Profile, verify: boolean, use: boolean) {
    if (verify) {
      const check: ConnectionCheck = { state: "busy" };
      checks[profile.id] = check;
      const pending = checks[profile.id];
      try {
        await api.testConnection(profile, null);
        if (checks[profile.id] !== pending) return;
        checks[profile.id] = { state: "ok" };
      } catch (error) {
        if (checks[profile.id] === pending) checks[profile.id] = { state: "failed", error: errorText(error) };
        return;
      }
    }
    if (use && !disposed) await makeActive(profile.id);
  }

  async function makeActive(id: string) {
    listError = null;
    try {
      await api.setActiveProfile(id);
      // The config-changed event updates the live config.
    } catch (error) {
      if (!disposed) listError = errorText(error);
    }
  }

  function askDelete(profile: Profile) {
    deleteTarget = $state.snapshot(profile);
    deleteError = null;
    deleteOpen = true;
  }

  async function confirmDelete() {
    const target = deleteTarget;
    if (!target || deleteBusy || disposed) return;
    deleteBusy = true;
    deleteError = null;
    try {
      const saved = await saveConfig((config) => {
        // Never the active profile, even if it became active since the dialog opened.
        if (config.active_profile_id === target.id) return;
        config.profiles = config.profiles.filter((p) => p.id !== target.id);
      });
      if (!disposed) { deleteOpen = false; selected = null; }
      const ref = target.api_key_ref;
      const removed = !saved.profiles.some((p) => p.id === target.id);
      if (removed && ref) {
        try {
          await api.deleteApiKey(ref);
        } catch (error) {
          if (!disposed) toast(errorText(error), "error");
        }
      }
    } catch (error) {
      if (!disposed) deleteError = errorText(error);
    } finally {
      if (!disposed) deleteBusy = false;
    }
  }
</script>

<div class="stack service" bind:this={root}>
  {#if presetsError}
    <Banner tone="error">
      {presetsError}
      {#snippet action()}<Button busy={presetsBusy} onclick={() => void loadPresets()}>{t("common.retry")}</Button>{/snippet}
    </Banner>
  {/if}
  {#if keysError}<Banner tone="error">{keysError}</Banner>{/if}
  {#if listError}<Banner tone="error">{listError}</Banner>{/if}
  <ChoiceTiles legend={t("profiles.title")} options={tiles} value={current} onchange={select} />
  {#each items as item (item.key)}
    {#if item.key === current || opened.includes(item.key)}
      <div hidden={item.key !== current} data-shown={item.key === current || undefined}>
        {#key sessions[item.key]}
          <ProfileForm profile={item.profile} all={profiles} isNew={item.isNew} active={item.key === activeId} check={checks[item.key]}
            onsave={(profile, key, use) => saveProfile(item, profile, key, use)} onuse={() => makeActive(item.profile.id)}
            ondelete={() => askDelete(item.profile)} onkeyremoved={() => { delete checks[item.key]; keysRevision++; }}
            onduplicate={keyPage(item.profile) ? () => addSecond(item.profile) : undefined} />
        {/key}
      </div>
    {/if}
  {/each}
</div>

<Dialog bind:open={deleteOpen} title={t("profiles.delete_title", { name: deleteTarget?.name ?? "" })}>
  <div class="stack">
    <p>{t("profiles.delete_body")}</p>
    {#if deleteError}<Banner tone="error">{deleteError}</Banner>{/if}
  </div>
  {#snippet actions()}
    <Button disabled={deleteBusy} onclick={() => deleteOpen = false}>{t("common.cancel")}</Button>
    <Button variant="danger" busy={deleteBusy} onclick={() => void confirmDelete()}>{t("common.delete")}</Button>
  {/snippet}
</Dialog>

<style>
  .service { gap: var(--space-4); }
  /* Runs each time a form stops being hidden, not when a save restarts it. */
  .service > [data-shown] { animation: rise-in var(--motion) var(--ease-out); }
</style>
