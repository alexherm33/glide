import { X } from "lucide-react";
import { useText } from "../hooks/useText";
import { desktop } from "../services/desktop";
import { useApp } from "../stores/app";
import { Button, IconButton } from "./controls";

/** Only there when a newer version exists. */
export function UpdateBar() {
  const { t } = useText();
  const version = useApp((s) => s.update);
  const setUpdate = useApp((s) => s.setUpdate);
  const attempt = useApp((s) => s.attempt);
  if (!version) return null;
  return (
    <div
      role="status"
      className="flex shrink-0 items-center gap-2 border-b border-line bg-accent-soft py-1.5 pr-2 pl-6 text-sm"
    >
      <span className="min-w-0 flex-1">{t("updateAvailable", { version })}</span>
      <Button onClick={() => void attempt(desktop.openRepository(true))}>{t("download")}</Button>
      <IconButton label={t("close")} onClick={() => setUpdate(null)}>
        <X size={16} />
      </IconButton>
    </div>
  );
}
