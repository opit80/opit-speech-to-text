// Forms that lose what was typed when their page closes register here; the router asks before leaving.
const checks = new Set<() => boolean>();

/** Registers a form's "has unsaved input" check. Returns the unregister function, for an `$effect`. */
export function trackUnsaved(check: () => boolean): () => void {
  checks.add(check);
  return () => { checks.delete(check); };
}

export function hasUnsaved(): boolean {
  return [...checks].some((check) => check());
}
