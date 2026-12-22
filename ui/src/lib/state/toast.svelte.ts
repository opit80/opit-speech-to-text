// Short-lived confirmations ("Saved", "Copied") and non-blocking errors.
export interface ToastAction {
  label: string;
  run: () => void;
}

export interface Toast {
  id: number;
  text: string;
  tone: "info" | "error";
  action?: ToastAction;
}

export const toasts = $state<Toast[]>([]);
let next = 1;

/** Returns a function that takes the message away early, e.g. when its action no longer applies. */
export function toast(text: string, tone: Toast["tone"] = "info", action?: ToastAction): () => void {
  const id = next++;
  const dismiss = () => {
    clearTimeout(timer);
    const index = toasts.findIndex((t) => t.id === id);
    if (index >= 0) toasts.splice(index, 1);
  };
  toasts.push({ id, text, tone, action: action && { label: action.label, run: () => { dismiss(); action.run(); } } });
  const timer = setTimeout(dismiss, action ? 8000 : tone === "error" ? 6000 : 2500);
  return dismiss;
}
