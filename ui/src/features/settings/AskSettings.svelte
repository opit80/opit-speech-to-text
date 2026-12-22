<script lang="ts">
  import { onMount, untrack } from "svelte";
  import ApiKeyField from "../profiles/ApiKeyField.svelte";
  import { keyPage } from "../profiles/service-list";
  import { trackUnsaved } from "../../lib/navigation/unsaved";
  import Dialog from "../../lib/components/Dialog.svelte";
  import { api } from "../../lib/bridge/api";
  import { app, errorText, saveConfig, t } from "../../lib/state/app.svelte";
  import { chatEndpointIssue } from "./cleanup";
  import { toast } from "../../lib/state/toast.svelte";
  import type { AskConfig, AgentStatus, AskAgent } from "../../lib/bridge/types";
  import { rise } from "../../lib/utils/motion";
  import Banner from "../../lib/components/Banner.svelte";
  import Button from "../../lib/components/Button.svelte";
  import Field from "../../lib/components/Field.svelte";
  import Select from "../../lib/components/Select.svelte";
  import Switch from "../../lib/components/Switch.svelte";

  let draft = $state<AskConfig>(untrack(() => structuredClone($state.snapshot(app.config!.ask))));
  let statuses = $state<AgentStatus[]>([]);
  let loaded = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let result = $state<string | null>(null);
  let keyInput = $state("");
  let storedKey = $state(false);
  // Bumped after a key is stored or removed, so the key field shows the stored state again.
  let keyVersion = $state(0);
  let removeOpen = $state(false);
  let removeBusy = $state(false);
  let removeError = $state<string | null>(null);
  let disposed = false;
  const edited = $derived(!!keyInput.trim() || JSON.stringify(draft) !== JSON.stringify(app.config?.ask));
  $effect(() => trackUnsaved(() => edited && !busy));

  $effect(() => {
    void keyVersion;
    const ref = draft.api_key_ref;
    let stale = false;
    storedKey = false;
    if (!ref) return;
    api.hasApiKey(ref)
      .then((stored) => { if (!stale) storedKey = stored; })
      .catch((e: unknown) => { if (!stale) error = errorText(e); });
    return () => { stale = true; };
  });

  async function removeKey() {
    const ref = draft.api_key_ref;
    if (!ref || removeBusy) return;
    removeBusy = true;
    removeError = null;
    try {
      await api.deleteApiKey(ref, { kind: "ask" });
      if (disposed) return;
      removeOpen = false;
      result = null;
      keyVersion++;
    } catch (e) { if (!disposed) removeError = errorText(e); }
    finally { if (!disposed) removeBusy = false; }
  }
  const agents = $derived((["chat", "claude", "codex"] as AskAgent[]).map((agent) => ({
    value: agent, label: t(`ask.agent_${agent}`),
  })));
  const permissions = $derived([
    { value: "restricted", label: t("ask.restricted") },
    { value: "workspace", label: t("ask.workspace") },
  ]);
  const outputs = $derived([
    { value: "paste", label: t("ask.paste") }, { value: "copy", label: t("ask.copy") },
  ]);
  const insecureEndpoint = $derived(draft.agent === "chat" && chatEndpointIssue(draft.base_url) === "insecure");
  const installed = $derived(draft.agent === "chat" || statuses.some((s) => s.agent === draft.agent && s.installed));

  onMount(() => {
    void load();
    return () => { disposed = true; keyInput = ""; };
  });
  async function load() {
    try { const data = await api.askStatus(); if (!disposed) { statuses = data; loaded = true; } }
    catch (e) { if (!disposed) error = errorText(e); }
  }
  async function storeKey() {
    if (draft.agent === "chat" && draft.api_key_ref && keyInput.trim()) {
      const key = keyInput; keyInput = "";
      await api.setApiKey(draft.api_key_ref, key, { kind: "ask" });
      if (!disposed) keyVersion++;
    }
  }
  async function save() {
    if (insecureEndpoint) return;
    busy = true; error = null; result = null;
    try {
      await storeKey();
      const config = $state.snapshot(draft);
      await saveConfig((c) => { c.ask = config; });
      if (!disposed) toast(t("common.saved"));
    } catch (e) { if (!disposed) error = errorText(e); }
    finally { if (!disposed) busy = false; }
  }
  async function test() {
    if (insecureEndpoint) return;
    busy = true; error = null; result = null;
    try {
      await storeKey();
      const answer = await api.testAsk($state.snapshot(draft));
      if (!disposed) result = answer;
    } catch (e) { if (!disposed) error = errorText(e); }
    finally { if (!disposed) busy = false; }
  }
</script>

<form class="stack" onsubmit={(event) => { event.preventDefault(); void save(); }}>
  <fieldset class="stack" disabled={busy}>
    <Select label={t("ask.agent")} info={t("ask.privacy")} value={draft.agent} options={agents} onchange={(value) => { draft.agent = value as AskAgent; result = null; }} />
    {#if !loaded}<p class="muted" role="status">{t("common.loading")}</p>
    {:else if !installed}<Banner tone="warning">{t("ask.missing")}</Banner>{/if}
    {#if draft.agent === "chat"}
      <Field label={t("profiles.base_url")}>
        {#snippet children(id)}<input {id} type="url" bind:value={draft.base_url} required autocomplete="off" spellcheck="false" />{/snippet}
      </Field>
      <Field label={t("profiles.model")}>
        {#snippet children(id)}<input {id} bind:value={draft.chat_model} required autocomplete="off" spellcheck="false" />{/snippet}
      </Field>
      <Switch label={t("profiles.needs_key")} checked={draft.api_key_ref !== null} onchange={(on) => { draft.api_key_ref = on ? "ask" : null; keyInput = ""; }} />
      {#if draft.api_key_ref}
        {#key keyVersion}
          <ApiKeyField bind:value={keyInput} stored={storedKey} url={keyPage({ provider: "openai_compatible", base_url: draft.base_url })}
            onremove={() => { removeError = null; removeOpen = true; }} />
        {/key}
      {/if}
    {:else if draft.agent === "claude"}
      <Field label={t("ask.claude_model")}>
        {#snippet children(id)}<input {id} bind:value={draft.claude_model} required autocomplete="off" spellcheck="false" />{/snippet}
      </Field>
    {:else}
      <Field label={t("ask.codex_model")}>
        {#snippet children(id)}<input {id} placeholder={t("ask.codex_model_hint")} bind:value={draft.codex_model} autocomplete="off" spellcheck="false" />{/snippet}
      </Field>
    {/if}
    {#if draft.agent !== "chat"}
      <Select label={t("ask.permission")} info={t("ask.restricted_hint")} value={draft.permission} options={permissions} onchange={(value) => draft.permission = value as AskConfig["permission"]} />
      {#if draft.permission === "workspace"}<Banner tone="warning">{t("ask.permission_warning")}</Banner>{/if}
    {/if}
    <Field label={t("ask.directory")} info={t("ask.directory_hint")}>
      {#snippet children(id, describedBy)}<input {id} aria-describedby={describedBy} bind:value={draft.working_dir} autocomplete="off" spellcheck="false" />{/snippet}
    </Field>
    <Select label={t("ask.output")} value={draft.output} options={outputs} onchange={(value) => draft.output = value as AskConfig["output"]} />
  </fieldset>
  {#if insecureEndpoint}<Banner tone="warning">{t("error.kind.insecure_endpoint")}</Banner>{/if}
  {#if error}<Banner tone="error">{error}</Banner>{/if}
  {#if result}<p class="answer" role="status" in:rise>{result}</p>{/if}
  <div class="row">
    <Button busy={busy} disabled={!loaded || !installed || insecureEndpoint} onclick={() => void test()}>{t("ask.test")}</Button>
    <Button type="submit" variant="primary" disabled={busy || insecureEndpoint}>{t("common.save")}</Button>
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
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  input { width: 100%; }
  .answer { user-select: text; white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
