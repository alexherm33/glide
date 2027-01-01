import { X } from "lucide-react";
import { useEffect, useRef, type ReactNode } from "react";
import { useText } from "../hooks/useText";
import { IconButton } from "./controls";

/** Native dialog: keeps focus inside and closes with Escape. */
export function Dialog({
  title,
  wide = false,
  onClose,
  children,
}: {
  title: string;
  wide?: boolean;
  onClose: () => void;
  children: ReactNode;
}) {
  const { t } = useText();
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    if (dialog?.open) return;
    dialog?.showModal();
    // Not a button: pressing Enter by accident must not approve or close anything.
    (dialog?.querySelector<HTMLElement>("[data-autofocus]") ?? dialog)?.focus();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-label={title}
      tabIndex={-1}
      onCancel={(event) => {
        event.preventDefault();
        // React also reports this event for a dialog opened from this one.
        if (event.target === event.currentTarget) onClose();
      }}
      className={`m-auto max-h-[calc(100vh-32px)] w-[calc(100vw-32px)] flex-col overflow-hidden rounded-lg border border-line bg-bg text-text outline-none shadow-dialog open:flex ${wide ? "h-[560px] max-w-[760px]" : "max-w-[440px]"}`}
    >
      <div className="flex h-12 shrink-0 items-center justify-between pr-2 pl-5">
        <h2 className="truncate text-base font-semibold">{title}</h2>
        <IconButton label={t("close")} onClick={onClose}>
          <X size={16} />
        </IconButton>
      </div>
      {children}
    </dialog>
  );
}
