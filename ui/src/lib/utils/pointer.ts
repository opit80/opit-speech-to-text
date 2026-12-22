/**
 * Marks the document while the last input came from a pointer. Browsers draw the keyboard focus ring
 * on a clicked `<select>` too, and CSS alone cannot tell the two apart.
 */
export function watchPointer(root: HTMLElement = document.documentElement): () => void {
  const pointer = () => { root.dataset.pointer = ""; };
  const key = () => { delete root.dataset.pointer; };
  window.addEventListener("pointerdown", pointer, true);
  window.addEventListener("keydown", key, true);
  return () => {
    window.removeEventListener("pointerdown", pointer, true);
    window.removeEventListener("keydown", key, true);
    key();
  };
}
