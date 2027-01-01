import { X } from "lucide-react";
import { errorKey, useText, type Key } from "../hooks/useText";
import { useApp } from "../stores/app";

export function Toasts() {
  const { t } = useText();
  const toasts = useApp((s) => s.toasts);
  const dismiss = useApp((s) => s.dismissToast);
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-4 bottom-4 z-10 flex flex-col items-center gap-2"
    >
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className="pointer-events-auto flex max-w-md items-center gap-3 rounded-lg border border-line bg-raised py-1.5 pr-1.5 pl-4 text-sm shadow-dialog"
        >
          <span className={toast.error ? "text-error" : undefined}>
            {toast.error
              ? t(errorKey(toast.key.replace("error_", "")))
              : t(toast.key as Key, toast.values)}
          </span>
          <button
            type="button"
            aria-label={t("dismiss")}
            onClick={() => dismiss(toast.id)}
            className="grid size-7 place-items-center rounded-md text-muted hover:text-text"
          >
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
