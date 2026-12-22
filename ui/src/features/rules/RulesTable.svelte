<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { toast } from "../../lib/state/toast.svelte";
  import { t } from "../../lib/state/app.svelte";
  import { ruleCorrections } from "./rules";
  import type { Replacement, RulePack } from "../../lib/bridge/types";
  import { leave, rise, shift } from "../../lib/utils/motion";
  import Button from "../../lib/components/Button.svelte";
  import Field from "../../lib/components/Field.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import InfoTip from "../../lib/components/InfoTip.svelte";

  /** `quiet`: the change already has its own message. */
  interface Props { pack: RulePack; onchange: (pack: RulePack, quiet?: boolean) => void; }
  interface Variant { id: number; text: string; }
  interface Correction { id: number; canonical: string; variants: Variant[]; }
  let { pack, onchange }: Props = $props();
  let nextId = 0;
  let table = $state<HTMLDivElement>();
  let terms = $state<{ id: number; text: string }[]>([]);
  let corrections = $state<Correction[]>([]);
  let replacements = $state<(Replacement & { id: number })[]>([]);
  let hallucinations = $state<{ id: number; text: string }[]>([]);

  let newTerm = $state("");
  let termInput = $state<HTMLInputElement>();
  // Corrections read as one line; only the opened one shows its fields.
  let openCorrection = $state<number | null>(null);

  // Keep blank rows locally; the pack sent to Rust contains only completed rules.
  $effect(() => {
    terms = (pack.terms ?? []).map((text) => ({ id: nextId++, text }));
    corrections = Object.entries(pack.corrections ?? {}).map(([canonical, variants]) => ({
      id: nextId++, canonical, variants: variants.map((text) => ({ id: nextId++, text })),
    }));
    replacements = (pack.replacements ?? []).map((row) => ({ ...row, id: nextId++ }));
    hallucinations = (pack.hallucinations ?? []).map((text) => ({ id: nextId++, text }));
  });

  // A field holds input that has not been reported yet (its change event comes when it loses focus).
  let typing = false;
  let dismissUndo: (() => void) | null = null;

  onDestroy(() => {
    // Leaving with the keyboard or the mouse's back button takes the field away without that event.
    if (typing) { addTerm(); if (typing) changed(); }
    dismissUndo?.();
  });

  /** Reports a removal that can be taken back for a few seconds. Rows without a name were never saved. */
  function removed(name: string, restore: () => void) {
    report(!!name);
    dismissUndo?.();
    dismissUndo = name ? toast(t("rules.removed", { name }), "info", { label: t("common.undo"), run: () => { restore(); report(true); } }) : null;
  }

  const changed = () => report();

  function report(quiet = false) {
    typing = false;
    const next: RulePack = { schema: pack.schema, id: pack.id, name: pack.name, language: pack.language };
    const cleanTerms = terms.map((row) => row.text.trim()).filter(Boolean);
    const cleanPhrases = hallucinations.map((row) => row.text.trim()).filter(Boolean);
    const cleanCorrections = ruleCorrections(corrections);
    const cleanReplacements = replacements.filter((row) => row.from.trim()).map((row) => ({
      from: row.from, to: row.to, case_sensitive: !!row.case_sensitive, regex: !!row.regex,
    }));
    if (cleanTerms.length) next.terms = cleanTerms;
    if (cleanCorrections) next.corrections = cleanCorrections;
    if (cleanReplacements.length) next.replacements = cleanReplacements;
    if (cleanPhrases.length) next.hallucinations = cleanPhrases;
    onchange(next, quiet);
  }

  /** Also runs when the field loses focus, so a typed word is never left out of a save. */
  function addTerm() {
    const text = newTerm.trim();
    newTerm = "";
    if (!text || terms.some((row) => row.text === text)) return;
    terms.push({ id: nextId++, text });
    changed();
  }

  async function removeTerm(id: number) {
    const index = terms.findIndex((item) => item.id === id);
    const [row] = terms.splice(index, 1);
    removed(row.text.trim(), () => terms.splice(index, 0, row));
    await tick();
    termInput?.focus();
  }

  async function addCorrection() {
    const id = nextId++;
    corrections.push({ id, canonical: "", variants: [{ id: nextId++, text: "" }] });
    openCorrection = id;
    await tick();
    table?.querySelector<HTMLInputElement>(`#correction-${id} input`)?.focus();
  }

  function removeCorrection(id: number) {
    const index = corrections.findIndex((item) => item.id === id);
    const [row] = corrections.splice(index, 1);
    removed(row.canonical.trim(), () => corrections.splice(index, 0, row));
  }

  function removeReplacement(id: number) {
    const index = replacements.findIndex((item) => item.id === id);
    const [row] = replacements.splice(index, 1);
    removed(row.from.trim(), () => replacements.splice(index, 0, row));
  }

  function removePhrase(id: number) {
    const index = hallucinations.findIndex((item) => item.id === id);
    const [row] = hallucinations.splice(index, 1);
    removed(row.text.trim(), () => hallucinations.splice(index, 0, row));
  }

  async function addVariant(row: Correction) {
    const id = nextId++;
    row.variants.push({ id, text: "" });
    await tick();
    table?.querySelector<HTMLInputElement>(`[data-variant="${id}"]`)?.focus();
  }

  async function removeVariant(row: Correction, index: number) {
    row.variants.splice(index, 1);
    changed();
    await tick();
    const next = row.variants[index] ?? row.variants[index - 1];
    const selector = next ? `[data-variant="${next.id}"]` : `[data-add-variant="${row.id}"]`;
    table?.querySelector<HTMLElement>(selector)?.focus();
  }

  function commitOnEnter(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      (event.currentTarget as HTMLInputElement).blur();
    }
  }

  function move(index: number, direction: -1 | 1) {
    const destination = index + direction;
    if (destination < 0 || destination >= replacements.length) return;
    [replacements[index], replacements[destination]] = [replacements[destination], replacements[index]];
    changed();
  }
</script>

<div class="table-sections" bind:this={table} oninput={() => { typing = true; }}>
  <section class="card stack" aria-labelledby="rules-terms">
    <h2 id="rules-terms">{t("rules.words")}</h2>
    {#if terms.length}
      <ul class="chips">
        {#each terms as row (row.id)}
          <li class="chip" in:rise out:leave animate:shift><span>{row.text}</span>
            <button type="button" aria-label={t("rules.remove_term", { term: row.text })} title={t("common.remove")} onclick={() => void removeTerm(row.id)}><Icon name="x" size={14} /></button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="add-term">
      <input type="text" bind:this={termInput} bind:value={newTerm} aria-label={t("rules.add_term")} placeholder={t("rules.term_placeholder")}
        autocomplete="off" spellcheck="false" onchange={addTerm}
        onkeydown={(event) => { if (event.key === "Enter" && !event.isComposing) { event.preventDefault(); addTerm(); } }} />
      <Button onclick={() => { addTerm(); termInput?.focus(); }}>{t("common.add")}</Button>
    </div>
  </section>

  <section class="card stack" aria-labelledby="rules-corrections">
    <h2 id="rules-corrections">{t("rules.misheard")}</h2>
    {#if corrections.length}
    <ul class="corrections">
      {#each corrections as row (row.id)}
        {@const open = openCorrection === row.id}
        <li in:rise out:leave animate:shift>
          <div class="correction-line">
            <span class="pair"><span class="muted">{row.variants.map((v) => v.text.trim()).filter(Boolean).join(", ") || "…"}</span> → <strong>{row.canonical || "…"}</strong></span>
            <Button variant="ghost" aria-expanded={open} aria-label={t(open ? "rules.close_named" : "rules.edit_named", { name: row.canonical || "…" })}
              title={t(open ? "common.close" : "common.edit")} onclick={() => { openCorrection = open ? null : row.id; }}><Icon name={open ? "up" : "pencil"} /></Button>
            <Button variant="ghost" title={t("rules.remove_correction")} aria-label={t("rules.remove_named", { name: row.canonical || "…" })}
              onclick={() => removeCorrection(row.id)}><Icon name="trash" /></Button>
          </div>
          {#if open}
            <div id={`correction-${row.id}`} class="correction-editor stack" in:rise role="group" aria-label={row.canonical || t("rules.corrections")}>
              <Field label={t("rules.correct")}>
                {#snippet children(id)}<input {id} type="text" bind:value={row.canonical} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
              </Field>
              {#each row.variants as variant, index (variant.id)}
                <div class="edit-row" in:rise out:leave animate:shift>
                  <Field label={t("rules.variant", { n: index + 1 })}>
                    {#snippet children(id)}<input {id} type="text" data-variant={variant.id} bind:value={variant.text} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
                  </Field>
                  <Button variant="ghost" aria-label={t("rules.remove_variant", { n: index + 1 })} onclick={() => void removeVariant(row, index)}>{t("common.remove")}</Button>
                </div>
              {/each}
              <div><Button data-add-variant={row.id} onclick={() => void addVariant(row)}>{t("rules.add_variant")}</Button></div>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    {/if}
    <div><Button onclick={() => void addCorrection()}><Icon name="plus" />{t("rules.add_correction")}</Button></div>
  </section>

  <details class="card">
    <summary>{t("rules.more_rules")}</summary>
    <div class="more">
  <section class="stack" aria-label={t("rules.replacements")}>
    <h3>{t("rules.replacements")}</h3>
    {#each replacements as row, index (row.id)}
      <div class="replacement-row stack" in:rise out:leave animate:shift>
        <div class="edit-row">
          <Field label={t("rules.from")}>
            {#snippet children(id)}<input {id} type="text" bind:value={row.from} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
          </Field>
          <Field label={t("rules.to")}>
            {#snippet children(id)}<input {id} type="text" bind:value={row.to} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
          </Field>
        </div>
        <div class="row replacement-options">
          <label><input type="checkbox" bind:checked={row.case_sensitive} onchange={changed} />{t("rules.case_sensitive")}</label>
          <label><input type="checkbox" bind:checked={row.regex} onchange={changed} />{t("rules.regex")}</label>
          <div class="row order-actions">
            <Button variant="ghost" disabled={index === 0} onclick={() => move(index, -1)}>{t("rules.move_up")}</Button>
            <Button variant="ghost" disabled={index === replacements.length - 1} onclick={() => move(index, 1)}>{t("rules.move_down")}</Button>
            <Button variant="ghost" onclick={() => removeReplacement(row.id)}>{t("common.remove")}</Button>
          </div>
        </div>
      </div>
    {/each}
    <div><Button onclick={() => { replacements.push({ id: nextId++, from: "", to: "", case_sensitive: false, regex: false }); changed(); }}>{t("rules.add_replacement")}</Button></div>
  </section>

  <section class="stack" aria-label={t("rules.hallucinations")}>
    <h3><InfoTip text={t("rules.hallucinations_hint")}>{t("rules.hallucinations")}</InfoTip></h3>
    {#each hallucinations as row (row.id)}
      <div class="edit-row" in:rise out:leave animate:shift>
        <Field label={t("rules.hallucinations")}>
          {#snippet children(id)}<input {id} type="text" bind:value={row.text} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
        </Field>
        <Button variant="ghost" onclick={() => removePhrase(row.id)}>{t("common.remove")}</Button>
      </div>
    {/each}
    <div><Button onclick={() => { hallucinations.push({ id: nextId++, text: "" }); changed(); }}>{t("rules.add_phrase")}</Button></div>
  </section>
    </div>
  </details>
</div>

<style>
  .table-sections { display: flex; flex-direction: column; gap: var(--space-4); }
  .more { display: flex; flex-direction: column; gap: var(--space-5); margin-top: var(--space-4); }
  summary { font-weight: 600; }
  ul { list-style: none; margin: 0; padding: 0; }
  .chips { display: flex; flex-wrap: wrap; gap: var(--space-2); }
  .chip { display: inline-flex; align-items: center; gap: var(--space-1); max-width: 100%; padding-left: var(--space-3); border-radius: var(--radius-sm); background: var(--control); }
  .chip span { min-width: 0; overflow-wrap: anywhere; }
  .chip button { display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; width: 28px; height: 28px; padding: 0; border: 0; border-radius: var(--radius-sm); background: transparent; color: var(--text-muted); cursor: pointer; transition: color var(--motion-fast) var(--ease-out); }
  .chip button:hover { color: var(--danger); }
  .add-term { display: flex; gap: var(--space-2); }
  .add-term input { flex: 1; min-width: 0; }
  .corrections li + li { border-top: 1px solid var(--border); }
  .correction-line { display: flex; align-items: center; gap: var(--space-1); min-height: 44px; }
  .pair { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .correction-editor { margin-bottom: var(--space-3); padding: var(--space-3); border-radius: var(--radius-sm); background: var(--surface-2); }
  .more > section + section { border-top: 1px solid var(--border); padding-top: var(--space-4); }
  h3 { font-size: var(--text-md); }
  .edit-row { display: flex; align-items: flex-end; gap: var(--space-2); flex-wrap: wrap; }
  .edit-row :global(.field) { flex: 1 1 160px; min-width: 0; }
  input[type="text"] { width: 100%; }
  label { display: inline-flex; align-items: center; gap: var(--space-2); }
  input[type="checkbox"] { min-height: 0; margin: 0; accent-color: var(--accent); }
  .replacement-row + .replacement-row { border-top: 1px solid var(--border); padding-top: var(--space-3); }
  .replacement-options { gap: var(--space-3); }
  .order-actions { margin-left: auto; }
</style>
