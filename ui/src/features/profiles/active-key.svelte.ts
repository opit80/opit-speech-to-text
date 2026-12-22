import { api } from "../../lib/bridge/api";
import { app, errorText } from "../../lib/state/app.svelte";

/** Whether the active speech service lacks its API key. Call while a component initialises. */
export function activeKey() {
  let missing = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  // A string, so unrelated config saves do not repeat the lookup.
  const ref = $derived(app.config?.profiles.find((p) => p.id === app.config?.active_profile_id)?.api_key_ref ?? null);

  $effect(() => {
    const keyRef = ref;
    let stale = false;
    missing = false;
    error = null;
    busy = !!keyRef;
    if (!keyRef) return;
    api.hasApiKey(keyRef)
      .then((stored) => { if (!stale) missing = !stored; })
      .catch((e: unknown) => { if (!stale) error = errorText(e); })
      .finally(() => { if (!stale) busy = false; });
    return () => { stale = true; };
  });

  return {
    get missing() { return missing; },
    get busy() { return busy; },
    get error() { return error; },
  };
}
