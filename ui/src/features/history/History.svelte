<script lang="ts">
  import { tick } from "svelte";
  import CleanupMarker from "../dictation/CleanupMarker.svelte";
  import ModeBadge from "../dictation/ModeBadge.svelte";
  import { canRetryRow, isVoiceMode, originalOf } from "../dictation/voice-modes";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, loadStyleDefaults, t } from "../../lib/state/app.svelte";
  import { onHistoryAdded, onHistoryUpdated } from "../../lib/bridge/events";
  import { formatClock, formatDay, formatSeconds, formatTime } from "../../lib/utils/format";
  import { expandToWords } from "./selection";
  import { groupByDay, HISTORY_PAGE, refreshHistory, refreshWindow, sameList } from "./history";
  import { canEditRow, canLearnFrom, editIssue, editorRows, type EditIssue } from "./learning";
  import type { MessageKey } from "../../lib/i18n";
  import { toast } from "../../lib/state/toast.svelte";
  import type { Dictation, TermChange } from "../../lib/bridge/types";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Dialog from "../../lib/components/Dialog.svelte";
  import Field from "../../lib/components/Field.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import PageHeader from "../../lib/components/PageHeader.svelte";
  import CorrectionDialog from "./CorrectionDialog.svelte";
  import LearningDialog from "./LearningDialog.svelte";

  let rawIds = $state<number[]>([]);
  let query = $state("");
  let rows = $state<Dictation[]>([]);
  let listBusy = $state(true);
  let listError = $state<string | null>(null);
  let liveError = $state<string | null>(null);
  let moreBusy = $state(false);
  let moreError = $state<string | null>(null);
  let hasMore = $state(false);
  // Which copy button is busy: "<id>" for the row text, "<id>:original" for the original text.
  let copying = $state<string | null>(null);
  let retryingIds = $state<number[]>([]);
  let retryError = $state<string | null>(null);
  let copyError = $state<string | null>(null);
  let audioBusy = $state(false);
  let audioError = $state<string | null>(null);
  let audio = $state<HTMLAudioElement>();
  let audioId: number | null = null;
  let audioUrl = $state<string | null>(null);
  let audioRequest = 0;
  let deleteOpen = $state(false);
  let deleteTarget = $state<Dictation | null>(null);
  let clearOpen = $state(false);
  let clearCount = $state(0);
  let mutationBusy = $state(false);
  let mutationError = $state<string | null>(null);
  let correctionOpen = $state(false);
  let correctionTarget = $state<Dictation | null>(null);
  let variant = $state("");
  // Text editing: one row at a time; the draft lives here until saved or cancelled.
  let editingId = $state<number | null>(null);
  let editDraft = $state("");
  let editBusy = $state(false);
  let editError = $state<string | null>(null);
  let editInput = $state<HTMLTextAreaElement>();
  let searchInput = $state<HTMLInputElement>();
  // Rows edited while this page is open (the row data has no "edited" flag).
  let editedIds = $state<number[]>([]);
  // Suggestions from the last saved edit, offered once in LearningDialog.
  let offer = $state<TermChange[] | null>(null);
  let offerRow: number | null = null;
  const editIssueKeys: Record<EditIssue, MessageKey> = {
    empty: "history.edit_empty", nul: "history.edit_nul", too_long: "history.edit_too_long",
  };
  const days = $derived(groupByDay(rows));
  // A search or a failed load can show no rows while history still has some.
  const nothingToClear = $derived(!rows.length && !query && !listError);
  let disposed = false;
  let generation = 0;
  let listRequest = 0;
  let refreshPending = false;

  /** The profile's current name; a deleted profile leaves only its id. */
  function profileName(id: string): string {
    return app.config?.profiles.find((profile) => profile.id === id)?.name ?? id;
  }

  function merge(newRows: Dictation[], oldRows: Dictation[]): Dictation[] {
    return [...new Map([...oldRows, ...newRows].map((row) => [row.id, row])).values()]
      .sort((a, b) => b.id - a.id);
  }

  async function load(search: string, epoch: number, live = false) {
    if (disposed || mutationBusy) return;
    const request = ++listRequest;
    listBusy = true;
    listError = null;
    try {
      const snapshot = live && !search ? await refreshHistory(api.historyRecent, refreshWindow(rows.length, moreBusy)) : null;
      const page = snapshot?.rows ?? (search ? await api.historySearch(search, 100) : await api.historyRecent(HISTORY_PAGE, null));
      if (disposed || epoch !== generation || request !== listRequest) return;
      hasMore = snapshot?.hasMore ?? (!search && page.length === HISTORY_PAGE);
      rows = page;
      if (audioId !== null && !rows.some(row => row.id === audioId)) stopAudio();
    } catch (error) {
      if (!disposed && epoch === generation && request === listRequest) listError = errorText(error);
    } finally {
      if (!disposed && epoch === generation && request === listRequest) listBusy = false;
    }
  }

  $effect(() => {
    const search = query;
    const epoch = ++generation;
    rows = [];
    hasMore = false;
    moreBusy = false;
    moreError = null;
    listBusy = true;
    listError = null;
    const timer = setTimeout(() => void load(search, epoch, !search), 250);
    return () => clearTimeout(timer);
  });

  // Localized names of built-in cleanup styles; rows show the stored name until they arrive.
  $effect(() => { loadStyleDefaults().catch(() => {}); });

  $effect(() => {
    let unlisten: (() => void) | undefined;
    let stopUpdated: (() => void) | undefined;
    onHistoryUpdated((id) => {
      if (disposed) return;
      // The pending save reconciles the list from its own response.
      if (editBusy && editingId === id) return;
      if (mutationBusy) { refreshPending = true; return; }
      // An edit can change whether a row matches the search, so a search always reruns.
      if (query) void load(query, generation);
      else if (rows.some((row) => row.id === id)) void load("", generation, true);
    }).then((stop) => {
      if (disposed) stop();
      else stopUpdated = stop;
    }).catch((error: unknown) => {
      if (!disposed) liveError = errorText(error);
    });
    onHistoryAdded(() => {
      if (query || disposed) return;
      if (mutationBusy) refreshPending = true;
      else void load("", generation, true);
    }).then((stop) => {
      if (disposed) stop();
      else {
        unlisten = stop;
        // Catch any dictation completed while the subscription was being established.
        if (!query) void load("", generation, true);
      }
    }).catch((error: unknown) => {
      if (!disposed) liveError = errorText(error);
    });
    return () => {
      disposed = true;
      unlisten?.();
      stopUpdated?.();
      stopAudio();
    };
  });

  async function loadMore() {
    if (disposed || query || listBusy || moreBusy || mutationBusy || !hasMore || !rows.length) return;
    const epoch = generation;
    const started = { epoch, request: listRequest };
    const current = () => ({ epoch: generation, request: listRequest });
    moreBusy = true;
    moreError = null;
    try {
      const page = await api.historyRecent(HISTORY_PAGE, rows[rows.length - 1].id);
      // A live refresh meanwhile re-read the window from storage, including the rows of this
      // page (see refreshWindow), so a stale page is dropped.
      if (!disposed && sameList(started, current())) {
        rows = merge(page, rows);
        hasMore = page.length === HISTORY_PAGE;
      }
    } catch (error) {
      if (!disposed && sameList(started, current())) moreError = errorText(error);
    } finally {
      if (!disposed && epoch === generation) moreBusy = false;
    }
  }

  function copy(row: Dictation) {
    return copyText(String(row.id), rawIds.includes(row.id) ? row.raw_text : row.text);
  }

  async function copyText(key: string, text: string) {
    if (disposed || copying !== null) return;
    copying = key;
    copyError = null;
    try {
      await navigator.clipboard.writeText(text);
      if (!disposed) toast(t("common.copied"));
    } catch (error) {
      if (!disposed) copyError = errorText(error);
    } finally {
      if (!disposed) copying = null;
    }
  }

  async function retry(row: Dictation) {
    if (disposed || mutationBusy || retryingIds.includes(row.id)) return;
    retryingIds = [...retryingIds, row.id];
    retryError = null;
    try {
      const updated = await api.historyRetry(row.id);
      if (disposed) return;
      rows = rows.map((item) => item.id === row.id ? updated : item);
      if (audioId === row.id) stopAudio();
      toast(t(updated.text ? "history.retry_copied" : "dictation.empty"));
    } catch (error) {
      if (!disposed) retryError = errorText(error);
    } finally {
      if (!disposed) retryingIds = retryingIds.filter((id) => id !== row.id);
    }
  }

  function stopAudio() {
    ++audioRequest;
    audio?.pause();
    audio?.removeAttribute("src");
    audio?.load();
    if (audioUrl) URL.revokeObjectURL(audioUrl);
    audioUrl = null;
    audioId = null;
    audioBusy = false;
  }

  function playbackError(error: unknown) {
    if (disposed) return;
    audioError = errorText(error);
    toast(audioError, "error");
  }

  async function play(row: Dictation) {
    if (disposed || mutationBusy || !audio) return;
    stopAudio();
    const request = audioRequest;
    audioId = row.id;
    audioBusy = true;
    audioError = null;
    try {
      const bytes = await api.historyAudio(row.id);
      if (disposed || request !== audioRequest) return;
      audioUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
      audio.src = audioUrl;
      await audio.play();
    } catch (error) {
      if (!disposed && request === audioRequest) playbackError(error);
    } finally {
      if (!disposed && request === audioRequest) audioBusy = false;
    }
  }

  function addCorrection(row: Dictation, button: HTMLElement) {
    if (rawIds.includes(row.id)) return;
    const text = button.closest("li")?.querySelector("[data-transcript]");
    const selection = window.getSelection();
    variant = "";
    if (text && selection && !selection.isCollapsed && selection.anchorNode && selection.focusNode
      && text.contains(selection.anchorNode) && text.contains(selection.focusNode)) {
      // A range can end on the element itself at either side of its single text node.
      const start = selection.anchorNode === text ? (selection.anchorOffset ? row.text.length : 0) : selection.anchorOffset;
      const end = selection.focusNode === text ? (selection.focusOffset ? row.text.length : 0) : selection.focusOffset;
      const range = expandToWords(row.text, start, end);
      variant = row.text.slice(range.start, range.end);
    }
    correctionTarget = row;
    correctionOpen = true;
  }

  async function focusEditButton(id: number) {
    await tick();
    if (!disposed) (document.querySelector<HTMLElement>(`[data-edit-row="${id}"]`) ?? searchInput)?.focus();
  }

  async function startEdit(row: Dictation) {
    if (disposed || editBusy || offer || !canEditRow(row)) return;
    editingId = row.id;
    editDraft = row.text;
    editError = null;
    rawIds = rawIds.filter((id) => id !== row.id);
    await tick();
    if (!disposed && editingId === row.id) editInput?.focus();
  }

  async function cancelEdit() {
    if (editBusy || editingId === null) return;
    const id = editingId;
    editingId = null;
    editError = null;
    await focusEditButton(id);
  }

  async function saveEdit() {
    const id = editingId;
    if (disposed || editBusy || id === null) return;
    const row = rows.find((item) => item.id === id);
    const text = editDraft;
    const issue = editIssue(text);
    if (issue) { editError = t(editIssueKeys[issue]); return; }
    if (row?.text === text) { await cancelEdit(); return; }
    editBusy = true;
    editError = null;
    try {
      const { dictation, suggestions } = await api.historyUpdateText(id, text);
      if (disposed) return;
      if (!editedIds.includes(id)) editedIds = [...editedIds, id];
      editingId = null;
      if (query) await load(query, generation);
      else rows = rows.map((item) => item.id === id ? dictation : item);
      if (disposed) return;
      toast(t("common.saved"));
      if (suggestions.length && canLearnFrom(dictation) && app.config?.learning.enabled !== false) { offerRow = id; offer = suggestions; }
      else await focusEditButton(id);
    } catch (error) {
      if (!disposed) editError = errorText(error);
    } finally {
      if (!disposed) editBusy = false;
    }
  }

  function editKey(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void cancelEdit();
    } else if (event.key === "Enter" && event.ctrlKey) {
      event.preventDefault();
      void saveEdit();
    }
  }

  async function remove(clear: boolean) {
    if (disposed || mutationBusy || (!clear && !deleteTarget)) return;
    const target = deleteTarget;
    mutationBusy = true;
    mutationError = null;
    ++generation;
    ++listRequest;
    listBusy = false;
    moreBusy = false;
    try {
      if (clear) await api.historyClear();
      else if (target) await api.historyDelete(target.id);
      if (disposed) return;
      if (clear) {
        rows = [];
        editingId = null;
        hasMore = false;
        clearOpen = false;
        stopAudio();
        toast(t("history.cleared"));
      } else if (target) {
        rows = rows.filter((row) => row.id !== target.id);
        if (editingId === target.id) editingId = null;
        deleteOpen = false;
        if (audioId === target.id) stopAudio();
      }
    } catch (error) {
      if (!disposed) mutationError = errorText(error);
    } finally {
      if (!disposed) {
        mutationBusy = false;
        if (refreshPending && !query) void load("", generation, true);
        refreshPending = false;
      }
    }
  }
</script>

<div>
  <PageHeader title={t("history.title")}>
    {#snippet actions()}
      <a href="#/usage">{t("nav.usage")}</a>
      <Button disabled={mutationBusy || listBusy || nothingToClear} onclick={() => {
        clearCount = rows.length; mutationError = null; clearOpen = true;
      }}>{t("history.clear")}</Button>
    {/snippet}
  </PageHeader>
  <div class="stack">
    <Field label={t("history.search_label")}>
      {#snippet children(id)}
        <input {id} type="search" bind:this={searchInput} bind:value={query} placeholder={t("history.search")} disabled={mutationBusy}
          onkeydown={(event) => { if (event.key === "Escape") { event.preventDefault(); query = ""; } }} />
      {/snippet}
    </Field>
    {#if app.config?.history.enabled === false}<Banner tone="info">{t("history.off")}</Banner>{/if}
    <section class="card stack" aria-label={t("history.title")} aria-busy={listBusy}>
      {#if listError}
        <Banner tone="error">{listError}
          {#snippet action()}<Button disabled={mutationBusy} busy={listBusy} onclick={() => void load(query, generation, !query)}>{t("common.retry")}</Button>{/snippet}
        </Banner>
      {/if}
      {#if copyError}<Banner tone="error">{copyError}</Banner>{/if}
      {#if retryError}<Banner tone="error">{retryError}</Banner>{/if}
      {#if liveError}<Banner tone="error">{liveError}</Banner>{/if}
      {#if audioError}<Banner tone="error">{audioError}</Banner>{/if}
      {#if mutationError && !deleteOpen && !clearOpen}<Banner tone="error">{mutationError}</Banner>{/if}
      {#if listBusy && !rows.length}<p class="muted" role="status">{t("common.loading")}</p>
      {:else if !rows.length && !listError}<p class="muted">{query ? t("history.no_results", { query }) : t("history.empty")}</p>{/if}
      {#each days as day (day.key)}
      <section class="day" aria-labelledby={`day-${day.key}`}>
      <h2 id={`day-${day.key}`}>{formatDay(day.at, app.lang)}</h2>
      <ul>
        {#each day.rows as row (row.id)}
          {@const original = originalOf(row)}
          <li class:failed={row.status === "failed"}>
            <div class="row-top">
              <div class="metadata muted">
                <time datetime={new Date(row.created_at_ms).toISOString()}>{formatTime(row.created_at_ms, app.lang)}</time>
                <span>{row.mode === "ask" ? t("ask.history_agent", { agent: row.agent ?? "" }) : profileName(row.profile_id)}</span>
                {#if isVoiceMode(row.mode)}<ModeBadge mode={row.mode} model={row.cleanup_model} />
                {:else}<CleanupMarker status={row.cleanup_status} model={row.cleanup_model} styleId={row.cleanup_style_id} />{/if}
                {#if row.language}<span>{t("history.language", { language: row.language.toUpperCase() })}</span>{/if}
                <span>{t("history.latency", { seconds: formatSeconds(row.latency_ms, app.lang) })}</span>
                <span>{t("history.audio_length", { duration: formatClock(row.audio_ms) })}</span>
                {#if editedIds.includes(row.id)}<span class="edited">{t("history.edited")}</span>{/if}
              </div>
              <div class="actions">
                {#if row.status === "failed"}
                  {#if canRetryRow(row)}<Button busy={retryingIds.includes(row.id)} disabled={mutationBusy || !row.audio_path || app.config?.history.enabled === false}
                    onclick={() => void retry(row)}>{t("common.retry")}</Button>{/if}
                {:else}
                <Button variant="ghost" title={t("common.copy")} aria-label={t("common.copy")}
                  busy={copying === String(row.id)} disabled={copying !== null} onclick={() => void copy(row)}><Icon name="copy" /></Button>
                {/if}
                {#if row.audio_path}
                  <Button variant="ghost" title={t("history.play")} aria-label={t("history.play")}
                    disabled={mutationBusy} onclick={() => void play(row)}><Icon name="play" /></Button>
                {/if}
                {#if canEditRow(row)}<Button variant="ghost" title={t("history.edit")} aria-label={t("history.edit")} data-edit-row={row.id}
                  disabled={mutationBusy || editBusy || offer !== null || editingId === row.id} onclick={() => void startEdit(row)}><Icon name="pencil" /></Button>{/if}
                {#if row.status !== "failed" && row.mode === "dictation"}<Button variant="ghost" title={t("history.add_correction")} aria-label={t("history.add_correction")}
                  disabled={mutationBusy || rawIds.includes(row.id) || editingId === row.id} onpointerdown={(event) => event.preventDefault()}
                  onclick={(event) => addCorrection(row, event.currentTarget)}><Icon name="wand" /></Button>{/if}
                <Button variant="ghost" title={t("common.delete")} aria-label={t("common.delete")} disabled={mutationBusy}
                  onclick={() => { deleteTarget = row; mutationError = null; deleteOpen = true; }}><Icon name="trash" /></Button>
              </div>
            </div>
            {#if row.status === "failed"}
              <p class="failure"><span class="failed-badge">{t("history.failed")}</span> {t(`error.kind.${row.error_code ?? "rejected"}`)}</p>
            {:else if editingId === row.id}
            <form class="stack" onsubmit={(event) => { event.preventDefault(); void saveEdit(); }}>
              <Field label={t("history.transcript")} info={t("history.edit_hint")} error={editError}>
                {#snippet children(id, describedBy)}
                  <textarea {id} bind:this={editInput} bind:value={editDraft} rows={editorRows(editDraft)} spellcheck="false"
                    readonly={editBusy} aria-invalid={!!editError} aria-describedby={describedBy}
                    oninput={() => { editError = null; }} onkeydown={editKey}></textarea>
                {/snippet}
              </Field>
              <div class="row edit-actions">
                <Button disabled={editBusy} onclick={() => void cancelEdit()}>{t("common.cancel")}</Button>
                <Button type="submit" variant="primary" busy={editBusy}>{t("common.save")}</Button>
              </div>
            </form>
            {:else}
            <!-- A caret enables keyboard selection; beforeinput keeps the single text node read-only. -->
            <div class="transcript" data-transcript contenteditable="plaintext-only" role="textbox" aria-readonly="true"
              aria-label={t("history.transcript")} onbeforeinput={(event) => event.preventDefault()}>{rawIds.includes(row.id) ? row.raw_text : row.text}</div>
            {#if row.status !== "ok"}<p class="muted">{t(row.status === "empty" ? "dictation.empty" : "dictation.hallucination")}</p>{/if}
            {#if row.raw_text !== row.text && !isVoiceMode(row.mode)}
              <div class="raw-toggle"><Button variant="ghost" aria-pressed={rawIds.includes(row.id)} onclick={() => { rawIds = rawIds.includes(row.id) ? rawIds.filter((id) => id !== row.id) : [...rawIds, row.id]; }}>{t(row.mode === "ask" ? (rawIds.includes(row.id) ? "ask.answer" : "ask.request") : (rawIds.includes(row.id) ? "cleanup.final" : "cleanup.raw"))}</Button></div>
            {/if}
            {/if}
            {#if original}
              <details class="original">
                <summary>{t("history.show_original")}</summary>
                <dl>
                  {#if original.source}
                    <div>
                      <dt>{t("history.original_text")}</dt>
                      <dd>
                        <span class="selectable">{original.source}</span>
                        <Button variant="ghost" title={t("history.copy_original")} aria-label={t("history.copy_original")}
                          busy={copying === `${row.id}:original`} disabled={copying !== null}
                          onclick={() => void copyText(`${row.id}:original`, original.source ?? "")}><Icon name="copy" /></Button>
                      </dd>
                    </div>
                  {/if}
                  {#if original.instruction}
                    <div><dt>{t("history.instruction")}</dt><dd><span class="selectable">{original.instruction}</span></dd></div>
                  {/if}
                </dl>
              </details>
            {/if}
          </li>
        {/each}
      </ul>
      </section>
      {/each}
      {#if audioBusy}<p class="muted" role="status">{t("common.loading")}</p>{/if}
      <audio bind:this={audio} controls hidden={!audioUrl} aria-label={t("history.play")} onerror={() => {
        if (audioUrl) playbackError({ code: "provider", kind: "audio", message: "" });
      }}></audio>
      {#if moreError}<Banner tone="error">{moreError}</Banner>{/if}
      {#if !query && hasMore}
        <div><Button busy={moreBusy} disabled={listBusy || mutationBusy} onclick={() => void loadMore()}>{t("history.load_more")}</Button></div>
      {/if}
    </section>
  </div>
</div>

<Dialog bind:open={deleteOpen} title={t("history.delete_title")}>
  <div class="stack"><p>{t("history.delete_body")}</p>{#if mutationError}<Banner tone="error">{mutationError}</Banner>{/if}</div>
  {#snippet actions()}
    <Button disabled={mutationBusy} onclick={() => deleteOpen = false}>{t("common.cancel")}</Button>
    <Button variant="danger" busy={mutationBusy} onclick={() => void remove(false)}>{t("common.delete")}</Button>
  {/snippet}
</Dialog>
<Dialog bind:open={clearOpen} title={t("history.clear_title")}>
  <div class="stack">
    <p>{t("history.shown_count", { count: clearCount })}</p><p>{t("history.clear_body")}</p>
    {#if mutationError}<Banner tone="error">{mutationError}</Banner>{/if}
  </div>
  {#snippet actions()}
    <Button disabled={mutationBusy} onclick={() => clearOpen = false}>{t("common.cancel")}</Button>
    <Button variant="danger" busy={mutationBusy} onclick={() => void remove(true)}>{t("history.clear")}</Button>
  {/snippet}
</Dialog>
<CorrectionDialog bind:open={correctionOpen} dictation={correctionTarget} {variant} />
<LearningDialog bind:suggestions={offer} ondone={() => { if (offerRow !== null) void focusEditButton(offerRow); }} />

<style>
  input { width: 100%; }
  ul { list-style: none; margin: 0; padding: 0; }
  .day + .day { border-top: 1px solid var(--border); padding-top: var(--space-4); }
  h2 { font-size: var(--text-md); margin-bottom: var(--space-1); }
  li { padding: var(--space-2) 0; }
  li + li { border-top: 1px solid var(--border); }
  .row-top { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--space-3); }
  /* Lines up with the 32px icon buttons beside it. */
  .metadata { display: flex; column-gap: var(--space-3); flex-wrap: wrap; min-width: 0; font-size: var(--text-sm); line-height: 20px; padding: 6px 0; }
  .transcript { white-space: pre-wrap; overflow-wrap: anywhere; }
  textarea { width: 100%; resize: vertical; }
  .edit-actions { justify-content: flex-end; }
  .edited { font-weight: 600; color: var(--text); }
  .failure { color: var(--danger); }
  .failed-badge { display: inline-block; font-size: var(--text-sm); font-weight: 600; border: 1px solid currentColor; border-radius: var(--radius-sm); padding: var(--space-1) var(--space-2); margin-right: var(--space-2); }
  .actions { display: flex; flex-shrink: 0; }
  .actions :global(button.ghost) { min-width: 32px; padding: 0 var(--space-2); }
  .raw-toggle :global(button) { min-height: 24px; padding: 0; color: var(--accent); font-size: var(--text-sm); }
  audio { width: 100%; }
  .original { margin-top: var(--space-2); }
  .original summary { cursor: pointer; color: var(--accent); font-size: var(--text-sm); width: fit-content; }
  .original dl { display: flex; flex-direction: column; gap: var(--space-2); margin: var(--space-2) 0 0; padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-sm); }
  .original dt { font-size: var(--text-sm); font-weight: 600; }
  .original dd { display: flex; align-items: flex-start; gap: var(--space-2); margin: 0; }
  .selectable { flex: 1; min-width: 0; user-select: text; white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
