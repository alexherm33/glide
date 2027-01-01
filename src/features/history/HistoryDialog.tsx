import { ArrowDownLeft, ArrowUpRight, FolderOpen, SquareArrowOutUpRight, X } from "lucide-react";
import { useState } from "react";
import { formatSize, formatTime } from "../../../shared/format";
import { Button, IconButton, Input } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { useText, type Key } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";

export function HistoryDialog() {
  const { t, language } = useText();
  const entries = useApp((s) => s.data?.history ?? []);
  const privateMode = useApp((s) => s.data?.settings.privateMode);
  const open = useApp((s) => s.open);
  const attempt = useApp((s) => s.attempt);
  const [query, setQuery] = useState("");
  const wanted = query.trim().toLowerCase();
  const found = entries.filter((e) => `${e.name} ${e.deviceName}`.toLowerCase().includes(wanted));

  return (
    <Dialog wide title={t("history")} onClose={() => open(null)}>
      {privateMode && <p className="px-5 pb-3 text-sm text-muted">{t("historyPrivate")}</p>}
      {entries.length === 0 ? (
        <p className="m-auto max-w-72 pb-12 text-center text-muted">{t("historyEmpty")}</p>
      ) : (
        <>
          <div className="px-5 pb-3">
            <Input
              type="search"
              className="w-full"
              value={query}
              aria-label={t("historySearch")}
              placeholder={t("historySearch")}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
          <ul className="min-h-0 flex-1 overflow-y-auto border-t border-line px-5">
            {found.length === 0 && (
              <li className="py-8 text-center text-muted">{t("historyNoMatch")}</li>
            )}
            {found.map((entry) => {
              const received = entry.direction === "receive";
              const Arrow = received ? ArrowDownLeft : ArrowUpRight;
              const ok = entry.state === "completed" || entry.state === "sent";
              return (
                <li
                  key={entry.id}
                  className="flex h-13 items-center gap-3 border-b border-line last:border-0"
                >
                  <Arrow
                    size={16}
                    className={ok ? "text-accent" : "text-muted"}
                    aria-hidden="true"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="truncate" title={entry.path ?? entry.name}>
                      {entry.name}
                    </div>
                    <div className="truncate text-xs text-muted">
                      {t(received ? "fromDevice" : "toDevice", { name: entry.deviceName })},{" "}
                      {formatSize(entry.size, language)}, {formatTime(entry.finishedAt, language)}
                      {!ok && `, ${t(`state_${entry.state}` as Key).toLowerCase()}`}
                    </div>
                  </div>
                  {entry.path && entry.state === "completed" && (
                    <>
                      <IconButton
                        label={`${t("open")}: ${entry.name}`}
                        onClick={() => void attempt(desktop.openReceived(entry.id))}
                      >
                        <SquareArrowOutUpRight size={15} />
                      </IconButton>
                      <IconButton
                        label={`${t("showInFolder")}: ${entry.name}`}
                        onClick={() => void attempt(desktop.revealReceived(entry.id))}
                      >
                        <FolderOpen size={15} />
                      </IconButton>
                    </>
                  )}
                  <IconButton
                    label={`${t("removeEntry")}: ${entry.name}`}
                    onClick={() => void attempt(desktop.clearHistory(entry.id))}
                  >
                    <X size={15} />
                  </IconButton>
                </li>
              );
            })}
          </ul>
          <div className="flex h-14 shrink-0 items-center justify-between border-t border-line px-5">
            <span className="text-sm text-muted">{t("clearHistoryNote")}</span>
            <Button variant="danger" onClick={() => void attempt(desktop.clearHistory(null))}>
              {t("clearHistory")}
            </Button>
          </div>
        </>
      )}
    </Dialog>
  );
}
