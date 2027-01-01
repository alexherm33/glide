import {
  Copy,
  History,
  LockKeyhole,
  LockKeyholeOpen,
  Minus,
  PictureInPicture2,
  Settings,
  Square,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useText } from "../hooks/useText";
import { desktop } from "../services/desktop";
import { useApp } from "../stores/app";
import { IconButton } from "./controls";
import { Logo } from "./Logo";

export function TitleBar() {
  const { t } = useText();
  const server = useApp((s) => s.data?.server);
  const compact = useApp((s) => s.data?.settings.compact ?? false);
  const open = useApp((s) => s.open);
  const saveSettings = useApp((s) => s.saveSettings);

  const running = server?.status === "running";
  const network = running
    ? (server.adapter?.name ?? "")
    : t(
        server?.status === "offline"
          ? "netOffline"
          : server?.status === "failed"
            ? "netFailed"
            : "netStarting",
      );
  const Lock = server?.encrypted ? LockKeyhole : LockKeyholeOpen;

  return (
    <header
      data-tauri-drag-region
      className="flex h-11 shrink-0 items-center border-b border-line pl-3.5"
    >
      <Logo />
      <span data-tauri-drag-region className="ml-2 font-semibold">
        Glide
      </span>
      <button
        type="button"
        onClick={() => open("diagnostics")}
        title={t("diagnostics")}
        className="ml-4 flex h-7 min-w-0 items-center gap-2 rounded-md px-2 text-xs text-muted hover:bg-raised hover:text-text"
      >
        <span className={`size-2 shrink-0 rounded-full ${running ? "bg-success" : "bg-error"}`} />
        <span className="truncate">{network}</span>
      </button>
      {running && (
        <span
          title={t(server.encrypted ? "isEncrypted" : "notEncrypted")}
          className="ml-1 flex items-center gap-1.5 text-xs whitespace-nowrap text-muted max-[520px]:hidden"
        >
          <Lock size={13} aria-hidden="true" />
          {t(server.encrypted ? "encryptedShort" : "notEncryptedShort")}
        </span>
      )}
      <div data-tauri-drag-region className="h-full flex-1" />
      <IconButton
        label={t(compact ? "compactOff" : "compactOn")}
        onClick={() => {
          void saveSettings({ compact: !compact });
          void desktop.setCompact(!compact);
        }}
      >
        <PictureInPicture2 size={16} />
      </IconButton>
      <IconButton label={t("history")} onClick={() => open("history")}>
        <History size={16} />
      </IconButton>
      <IconButton label={t("settings")} onClick={() => open("settings")}>
        <Settings size={16} />
      </IconButton>
      <WindowControls />
    </header>
  );
}

function WindowControls() {
  const { t } = useText();
  const [maximised, setMaximised] = useState(false);
  useEffect(() => {
    const update = () => void desktop.isMaximised().then(setMaximised);
    update();
    const stop = desktop.onResized(update);
    return () => void stop.then((off) => off());
  }, []);
  const style = "grid h-full w-11 place-items-center hover:bg-raised";
  return (
    <div className="ml-2 flex h-full">
      <button
        type="button"
        aria-label={t("minimise")}
        className={style}
        onClick={() => void desktop.minimise()}
      >
        <Minus size={15} strokeWidth={1.5} />
      </button>
      <button
        type="button"
        aria-label={t(maximised ? "restore" : "maximise")}
        className={style}
        onClick={() => void desktop.toggleMaximise()}
      >
        {maximised ? (
          <Copy size={13} strokeWidth={1.5} className="-scale-x-100" />
        ) : (
          <Square size={12} strokeWidth={1.5} />
        )}
      </button>
      <button
        type="button"
        aria-label={t("close")}
        className={`${style} hover:bg-close hover:text-white`}
        onClick={() => void desktop.close()}
      >
        <X size={16} strokeWidth={1.5} />
      </button>
    </div>
  );
}
