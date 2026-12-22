<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, t } from "../../lib/state/app.svelte";
  import { onFileProgress } from "../../lib/bridge/events";
  import { acceptFileSnapshot, fileRunning, mergeFileEvent } from "./files";
  import { navigate } from "../../lib/navigation/router.svelte";
  import { activeKey } from "../profiles/active-key.svelte";
  import { transcriptionLanguages } from "../profiles/profiles";
  import { rise } from "../../lib/utils/motion";
  import type { FileOutputFormat, FileState } from "../../lib/bridge/types";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Dialog from "../../lib/components/Dialog.svelte";
  import Field from "../../lib/components/Field.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import PageHeader from "../../lib/components/PageHeader.svelte";
  import Select from "../../lib/components/Select.svelte";
  import Switch from "../../lib/components/Switch.svelte";

  let job = $state<FileState>({ revision: -1, name: null, phase: "idle", progress: null, result: null, error: null,
    options: { language: null, cleanup: false, speakers: false }, unsaved: false });
  let loading = $state(true);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let language = $state("");
  let cleanup = $state(false);
  let speakers = $state(false);
  let prefixes = $state(false);
  let format = $state<FileOutputFormat>("txt");
  let preview = $state("");
  let rendering = $state(false);
  let discardOpen = $state(false);
  type Replacement = "pick" | "start" | "discard";
  let pendingReplacement: { action: Replacement; revision: number } | null = null;
  const key = activeKey();
  let disposed = false;
  let renderRequest = 0;
  const running = $derived(fileRunning(job.phase));
  const activeProfile = $derived(app.config?.profiles.find((p) => p.id === app.config?.active_profile_id));
  const canSpeakers = $derived(activeProfile?.provider === "elevenlabs");
  const languages = $derived([
    { value: "", label: t("files.profile_default") },
    ...transcriptionLanguages(app.lang, language, t("profiles.language_auto")),
  ]);
  const formats = $derived([
    { value: "txt", label: t("files.txt") },
    { value: "srt", label: t("files.srt"), disabled: !job.result?.timestamps_available },
  ]);

  function accept(snapshot: FileState) {
    job = acceptFileSnapshot(job, snapshot);
    if (job.phase !== "idle") {
      language = job.options.language ?? "";
      cleanup = job.options.cleanup;
      speakers = job.options.speakers;
    }
  }

  async function load() {
    const snapshot = await api.fileState();
    if (!disposed) accept(snapshot);
  }

  onMount(() => {
    let stop: (() => void) | undefined;
    onFileProgress((event) => {
      if (disposed) return;
      const previous = job;
      job = mergeFileEvent(job, event);
      // Recover options/name as well when progress beats the start response.
      if (job !== previous) void load().catch((e: unknown) => { if (!disposed) error = errorText(e); });
    }).then(async (unlisten) => {
      if (disposed) { unlisten(); return; }
      stop = unlisten;
      await load();
      if (!disposed) loading = false;
    }).catch((e: unknown) => { if (!disposed) { error = errorText(e); loading = false; } });
    return () => { disposed = true; renderRequest++; stop?.(); };
  });

  $effect(() => {
    const result = job.result;
    const selected = format;
    const withPrefixes = prefixes;
    const withSpeakers = speakers && job.options.speakers;
    const request = ++renderRequest;
    preview = "";
    if (!result) { rendering = false; return; }
    if (selected === "srt" && !result.timestamps_available) { format = "txt"; return; }
    rendering = true;
    api.fileRender(selected, withPrefixes, withSpeakers).then((text) => {
      if (!disposed && request === renderRequest) preview = text;
    }).catch((e: unknown) => { if (!disposed && request === renderRequest) error = errorText(e); })
      .finally(() => { if (!disposed && request === renderRequest) rendering = false; });
  });

  async function act(work: () => Promise<void>) {
    if (busy || disposed) return;
    busy = true; error = null; notice = null;
    try { await work(); } catch (e) { if (!disposed) error = errorText(e); }
    finally { if (!disposed) busy = false; }
  }

  function cancel() { return act(async () => { await api.fileCancel(); await load(); }); }
  // Saving or copying keeps the revision and the result; only `unsaved` changes, set in place so
  // the preview is not rendered again.
  function markHandled(revision: number) {
    if (!disposed && job.revision === revision) job.unsaved = false;
  }
  function save() { return act(async () => {
    const revision = job.revision;
    if (await api.fileSave(format, prefixes, speakers && job.options.speakers)) {
      markHandled(revision);
      notice = t("files.saved");
    }
  }); }
  function copy() { return act(async () => {
    const revision = job.revision;
    await navigator.clipboard.writeText(preview);
    notice = t("files.copied");
    if (!(await api.fileHandled(revision)).unsaved) markHandled(revision);
  }); }
  function replace(action: Replacement, confirmedRevision: number | null = null) {
    return act(async () => {
      let next: FileState;
      switch (action) {
        case "pick": next = await api.filePick(confirmedRevision); break;
        case "start":
          next = await api.fileStart({ language: language || null, cleanup, speakers: speakers && canSpeakers }, confirmedRevision);
          break;
        case "discard": next = await api.fileDiscard(confirmedRevision ?? job.revision); break;
      }
      if (!disposed) accept(next);
    });
  }

  function askReplacement(action: Replacement) {
    if (job.unsaved) {
      pendingReplacement = { action, revision: job.revision };
      discardOpen = true;
    } else void replace(action);
  }

  function confirmReplacement() {
    const pending = pendingReplacement;
    pendingReplacement = null;
    discardOpen = false;
    if (pending) void replace(pending.action, pending.revision);
  }
</script>

<div class="files">
  <PageHeader title={t("files.title")} info={t("files.privacy")} />
  {#if error}<Banner tone="error">{error}</Banner>{/if}
  {#if job.error}<Banner tone="error">{errorText(job.error)}</Banner>{/if}
  {#if key.missing}
    <Banner tone="warning">{t("home.no_key")}
      {#snippet action()}<Button onclick={() => navigate("settings", "service")}>{t("home.add_key")}</Button>{/snippet}
    </Banner>
  {/if}
  {#if notice}<Banner tone="info">{notice}</Banner>{/if}
  {#if loading}<p class="muted" role="status">{t("common.loading")}</p>
  {:else}
    <section class="card source" class:chosen={!!job.name}>
      {#if job.name}
        <Icon name="files" size={20} /><span class="filename">{job.name}</span>
        <Button disabled={running} {busy} onclick={() => askReplacement("pick")}>{t("files.change")}</Button>
      {:else}
        <Icon name="files" size={36} />
        <p>{t("files.empty")}</p>
        <Button variant="primary" disabled={running} {busy} onclick={() => askReplacement("pick")}>{t("files.pick")}</Button>
      {/if}
    </section>
    {#if job.name}
    <fieldset class="card" in:rise disabled={running || busy}>
      <legend class="visually-hidden">{t("files.options")}</legend>
      <Select label={t("files.language")} options={languages} bind:value={language} />
      <Switch checked={cleanup} label={t("files.cleanup")} onchange={(value) => cleanup = value} />
      {#if canSpeakers}<Switch checked={speakers} label={t("files.speakers")} info={t("files.speakers_hint")} onchange={(value) => speakers = value} />{/if}
    </fieldset>
    {/if}
    {#if running}
      <section class="card" in:rise aria-label={t("files.progress")} aria-busy="true">
        <p role="status">{job.phase === "decoding" ? t("files.decoding") : job.phase === "cancelling" ? t("files.cancelling") : t("files.chunk", { n: job.progress?.chunk ?? 0, total: job.progress?.chunks ?? 0, percent: job.progress?.percent ?? 0 })}</p>
        {#if job.progress}<progress aria-label={t("files.progress")} max="100" value={job.progress.percent}></progress>{/if}
        <Button disabled={job.phase === "cancelling"} {busy} onclick={cancel}>{t("common.cancel")}</Button>
      </section>
    {:else}
      {#if job.name}<div><Button variant={job.result ? "secondary" : "primary"} disabled={!activeProfile || key.missing} {busy} onclick={() => askReplacement("start")}>{t("files.start")}</Button></div>{/if}
      {#if job.phase === "cancelled"}<p role="status">{t("files.cancelled")}</p>{/if}
    {/if}
    {#if job.result}
      <section class="card result" in:rise aria-label={t("files.result")}>
        <h2>{t("files.result")}</h2>
        {#if !job.result.timestamps_available}<Banner tone="info">{t("files.no_timestamps")}</Banner>{/if}
        {#if job.result.cleanup_failed}<Banner tone="warning">{t("files.cleanup_failed")}</Banner>{/if}
        <Select label={t("files.format")} value={format} options={formats} onchange={(value) => format = value as FileOutputFormat} />
        {#if format === "txt"}<Switch checked={prefixes} disabled={!job.result.timestamps_available} label={t("files.prefixes")} onchange={(value) => prefixes = value} />{/if}
        <Field label={t("files.preview")}>
          {#snippet children(id)}<textarea {id} readonly value={preview} rows="12" spellcheck="false" aria-busy={rendering}></textarea>{/snippet}
        </Field>
        <div class="actions">
          <Button variant="primary" disabled={rendering} {busy} onclick={save}>{t("files.save")}</Button>
          <Button disabled={rendering} {busy} onclick={copy}><Icon name="copy" />{t("common.copy")}</Button>
          <Button {busy} onclick={() => askReplacement("discard")}>{t("files.discard")}</Button>
        </div>
      </section>
    {/if}
  {/if}
</div>

<Dialog bind:open={discardOpen} title={t("files.discard_title")}>
  <p>{t("files.discard_body")}</p>
  {#snippet actions()}
    <Button onclick={() => discardOpen = false}>{t("common.cancel")}</Button>
    <Button variant="danger" {busy} onclick={confirmReplacement}>{t("files.discard")}</Button>
  {/snippet}
</Dialog>

<style>
  .files, .result, fieldset { display: flex; flex-direction: column; gap: var(--space-4); }
  .files :global(header) { margin-bottom: 0; }
  .actions { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; }
  .source { display: flex; flex-direction: column; align-items: center; gap: var(--space-3); padding: var(--space-6) var(--space-4); text-align: center; }
  .source.chosen { flex-direction: row; padding: var(--space-3) var(--space-4); text-align: left; }
  .source :global(svg) { color: var(--text-muted); }
  .filename { flex: 1; min-width: 0; font-weight: 600; overflow-wrap: anywhere; }
  fieldset { margin: 0; min-width: 0; }
  section > p[role="status"] { margin-bottom: var(--space-3); }
  progress { width: 100%; margin-bottom: var(--space-3); }
  textarea { width: 100%; min-height: 12rem; resize: vertical; font-family: var(--font-mono); }
</style>
