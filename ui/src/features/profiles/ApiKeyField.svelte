<script lang="ts">
  import { tick } from "svelte";
  import { errorText, t } from "../../lib/state/app.svelte";
  import { toast } from "../../lib/state/toast.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Field from "../../lib/components/Field.svelte";
  import Icon from "../../lib/components/Icon.svelte";

  interface Props {
    /** The typed key; the parent clears it as soon as it is stored. */
    value: string;
    stored: boolean;
    /** Where the user gets a key; shown while none is stored. */
    url?: string;
    /** The address is the service's documentation, not its key page. */
    docs?: boolean;
    error?: string | null;
    onremove?: () => void;
  }
  let { value = $bindable(), stored, url = "", docs = false, error = null, onremove }: Props = $props();
  let replacing = $state(false);
  let root = $state<HTMLElement>();
  const locked = $derived(stored && !replacing && !value);

  async function replace(on: boolean) {
    replacing = on;
    value = "";
    await tick();
    root?.querySelector<HTMLElement>(on ? "input" : "button")?.focus();
  }

  async function copyUrl() {
    try {
      await navigator.clipboard.writeText(url);
      toast(t("common.copied"));
    } catch (e) {
      toast(errorText(e), "error");
    }
  }
</script>

<div bind:this={root}>
  <Field label={t("profiles.key")} {error}>
    {#snippet children(id, describedBy)}
      <div class="line">
        {#if locked}
          <span class="stored"><Icon name="check" size={14} /><input {id} type="text" readonly value={t("services.key_saved")} aria-describedby={describedBy} /></span>
          <Button onclick={() => void replace(true)}>{t("services.key_change")}</Button>
          {#if onremove}<Button variant="ghost" aria-label={t("profiles.remove_key")} title={t("profiles.remove_key")} onclick={onremove}><Icon name="trash" /></Button>{/if}
        {:else}
          <input {id} type="password" autocomplete="off" spellcheck="false" bind:value placeholder={t("profiles.key_paste")}
            aria-invalid={!!error} aria-describedby={describedBy} />
          {#if stored}<Button variant="ghost" onclick={() => void replace(false)}>{t("common.cancel")}</Button>{/if}
        {/if}
      </div>
    {/snippet}
  </Field>
  {#if url && !locked}
    <div class="get-key">
      <p class="muted">{t(docs ? "services.docs" : "setup.provider.get_key", { url })}</p>
      <Button variant="ghost" aria-label={t("common.copy")} title={t("common.copy")} onclick={() => void copyUrl()}><Icon name="copy" size={14} /></Button>
    </div>
  {/if}
</div>

<style>
  .line { display: flex; align-items: center; gap: var(--space-2); }
  .line > input { flex: 1; min-width: 0; }
  .stored { position: relative; display: flex; flex: 1; align-items: center; min-width: 0; color: var(--success); }
  .stored > :global(svg) { position: absolute; left: var(--space-3); }
  .stored input { width: 100%; padding-left: 34px; border-color: var(--border); background: var(--surface-2); color: var(--text-muted); }
  .get-key { display: flex; align-items: center; gap: var(--space-1); font-size: var(--text-sm); }
  .get-key p { user-select: text; overflow-wrap: anywhere; }
</style>
