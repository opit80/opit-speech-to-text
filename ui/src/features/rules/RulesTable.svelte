<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../../lib/state/app.svelte";
  import { ruleCorrections } from "./rules";
  import type { Replacement, RulePack } from "../../lib/bridge/types";
  import Button from "../../lib/components/Button.svelte";
  import Field from "../../lib/components/Field.svelte";
  import InfoTip from "../../lib/components/InfoTip.svelte";

  interface Props { pack: RulePack; onchange: (pack: RulePack) => void; }
  interface Variant { id: number; text: string; }
  interface Correction { id: number; canonical: string; variants: Variant[]; }
  let { pack, onchange }: Props = $props();
  let nextId = 0;
  let table = $state<HTMLDivElement>();
  let terms = $state<{ id: number; text: string }[]>([]);
  let corrections = $state<Correction[]>([]);
  let replacements = $state<(Replacement & { id: number })[]>([]);
  let hallucinations = $state<{ id: number; text: string }[]>([]);

  // Keep blank rows locally; the pack sent to Rust contains only completed rules.
  $effect(() => {
    terms = (pack.terms ?? []).map((text) => ({ id: nextId++, text }));
    corrections = Object.entries(pack.corrections ?? {}).map(([canonical, variants]) => ({
      id: nextId++, canonical, variants: variants.map((text) => ({ id: nextId++, text })),
    }));
    replacements = (pack.replacements ?? []).map((row) => ({ ...row, id: nextId++ }));
    hallucinations = (pack.hallucinations ?? []).map((text) => ({ id: nextId++, text }));
  });

  function changed() {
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
    onchange(next);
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

<div class="table-sections" bind:this={table}>
  <section class="stack" aria-label={t("rules.terms")}>
    <h3>{t("rules.terms")}</h3>
    {#each terms as row (row.id)}
      <div class="edit-row">
        <Field label={t("rules.terms")}>
          {#snippet children(id)}<input {id} type="text" bind:value={row.text} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
        </Field>
        <Button variant="ghost" onclick={() => { terms = terms.filter((item) => item.id !== row.id); changed(); }}>{t("common.remove")}</Button>
      </div>
    {/each}
    <div><Button onclick={() => { terms.push({ id: nextId++, text: "" }); changed(); }}>{t("rules.add_term")}</Button></div>
  </section>

  <section class="stack" aria-label={t("rules.corrections")}>
    <h3>{t("rules.corrections")}</h3>
    {#each corrections as row (row.id)}
      <div class="correction-row stack" role="group" aria-label={row.canonical || t("rules.corrections")}>
        <div class="edit-row">
          <Field label={t("rules.correct")}>
            {#snippet children(id)}<input {id} type="text" bind:value={row.canonical} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
          </Field>
          <Button variant="ghost" aria-label={t("rules.remove_correction")} onclick={() => { corrections = corrections.filter((item) => item.id !== row.id); changed(); }}>{t("common.remove")}</Button>
        </div>
        {#each row.variants as variant, index (variant.id)}
          <div class="edit-row">
            <Field label={t("rules.variant", { n: index + 1 })}>
              {#snippet children(id)}<input {id} type="text" data-variant={variant.id} bind:value={variant.text} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
            </Field>
            <Button variant="ghost" aria-label={t("rules.remove_variant", { n: index + 1 })} onclick={() => void removeVariant(row, index)}>{t("common.remove")}</Button>
          </div>
        {/each}
        <div><Button data-add-variant={row.id} onclick={() => void addVariant(row)}>{t("rules.add_variant")}</Button></div>
      </div>
    {/each}
    <div><Button onclick={() => { corrections.push({ id: nextId++, canonical: "", variants: [{ id: nextId++, text: "" }] }); }}>{t("rules.add_correction")}</Button></div>
  </section>

  <section class="stack" aria-label={t("rules.replacements")}>
    <h3>{t("rules.replacements")}</h3>
    {#each replacements as row, index (row.id)}
      <div class="replacement-row stack">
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
            <Button variant="ghost" onclick={() => { replacements = replacements.filter((item) => item.id !== row.id); changed(); }}>{t("common.remove")}</Button>
          </div>
        </div>
      </div>
    {/each}
    <div><Button onclick={() => { replacements.push({ id: nextId++, from: "", to: "", case_sensitive: false, regex: false }); changed(); }}>{t("rules.add_replacement")}</Button></div>
  </section>

  <section class="stack" aria-label={t("rules.hallucinations")}>
    <h3><InfoTip text={t("rules.hallucinations_hint")}>{t("rules.hallucinations")}</InfoTip></h3>
    {#each hallucinations as row (row.id)}
      <div class="edit-row">
        <Field label={t("rules.hallucinations")}>
          {#snippet children(id)}<input {id} type="text" bind:value={row.text} onchange={changed} onkeydown={commitOnEnter} />{/snippet}
        </Field>
        <Button variant="ghost" onclick={() => { hallucinations = hallucinations.filter((item) => item.id !== row.id); changed(); }}>{t("common.remove")}</Button>
      </div>
    {/each}
    <div><Button onclick={() => { hallucinations.push({ id: nextId++, text: "" }); changed(); }}>{t("rules.add_phrase")}</Button></div>
  </section>
</div>

<style>
  .table-sections { display: flex; flex-direction: column; gap: var(--space-5); }
  section + section { border-top: 1px solid var(--border); padding-top: var(--space-4); }
  h3 { font-size: var(--text-md); }
  .edit-row { display: flex; align-items: flex-end; gap: var(--space-2); flex-wrap: wrap; }
  .edit-row :global(.field) { flex: 1 1 160px; min-width: 0; }
  input[type="text"] { width: 100%; }
  label { display: inline-flex; align-items: center; gap: var(--space-2); }
  input[type="checkbox"] { min-height: 0; margin: 0; accent-color: var(--accent); }
  .correction-row + .correction-row, .replacement-row + .replacement-row { border-top: 1px solid var(--border); padding-top: var(--space-3); }
  .replacement-options { gap: var(--space-3); }
  .order-actions { margin-left: auto; }
</style>
