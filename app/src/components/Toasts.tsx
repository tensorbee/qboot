import { CircleCheck, CircleX, Diamond, Info, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { useUi, type Toast } from "../store/ui";

const ICONS = { info: Info, good: CircleCheck, warning: Diamond, critical: CircleX } as const;
export const TOAST_LIFETIME_MS = 4000;
export const TOAST_FADE_MS = 150;

function ToastItem({ toast }: { toast: Toast }) {
  const dismiss = useUi((s) => s.dismissToast);
  const [hovered, setHovered] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const remaining = useRef(TOAST_LIFETIME_MS);
  const Icon = ICONS[toast.level];
  const sticky = toast.level === "critical";

  // Auto-dismiss after 4 s, paused while hovered; errors stay (spec/09 §6.2).
  useEffect(() => {
    if (sticky || hovered) return;
    const started = performance.now();
    const t = setTimeout(() => setLeaving(true), remaining.current);
    return () => {
      clearTimeout(t);
      remaining.current -= performance.now() - started;
    };
  }, [sticky, hovered]);

  // Fade out over 150 ms, then remove.
  useEffect(() => {
    if (!leaving) return;
    const t = setTimeout(() => dismiss(toast.id), TOAST_FADE_MS);
    return () => clearTimeout(t);
  }, [leaving, dismiss, toast.id]);

  return (
    <div
      className={`toast toast-${toast.level}${leaving ? " toast-leaving" : ""}`}
      role={toast.level === "critical" ? "alert" : "status"}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      <Icon className={`tone-${toast.level}`} size={16} aria-hidden />
      <span className="toast-text">{toast.text}</span>
      <button className="icon-button" aria-label="Dismiss" onClick={() => dismiss(toast.id)}>
        <X size={14} />
      </button>
    </div>
  );
}

export function Toasts() {
  const toasts = useUi((s) => s.toasts);
  return (
    <div className="toasts" aria-live="polite">
      {toasts.map((t) => (
        <ToastItem key={t.id} toast={t} />
      ))}
    </div>
  );
}
