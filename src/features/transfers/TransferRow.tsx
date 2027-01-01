import { FolderOpen, Pause, Play, RotateCcw, SquareArrowOutUpRight, X } from "lucide-react";
import { memo, type CSSProperties } from "react";
import { formatDuration, formatSize, formatSpeed, percent } from "../../../shared/format";
import { isFinished, type Transfer } from "../../../shared/types";
import { IconButton } from "../../components/controls";
import { errorKey, useText, type Key } from "../../hooks/useText";
import { desktop, type TransferAction } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { Thumbnail } from "./Thumbnail";

export const TransferRow = memo(function TransferRow({ transfer }: { transfer: Transfer }) {
  const { t, language } = useText();
  const attempt = useApp((s) => s.attempt);
  const { id, name, state, direction, deviceName, size, done, speed, eta } = transfer;
  const receiving = direction === "receive";
  const moving = ["active", "paused", "interrupted", "verifying"].includes(state);
  const act = (action: TransferAction) => () => void attempt(desktop.transfer(id, action));

  const status = () => {
    if (state === "failed") return t(errorKey(transfer.error));
    if (state === "active") {
      const left = eta === null ? "" : t("left", { time: formatDuration(eta, language) });
      return [`${percent(done, size)}%`, speed > 0 && formatSpeed(speed, language), left]
        .filter(Boolean)
        .join(", ");
    }
    const key = state === "completed" && transfer.verified ? "state_verified" : `state_${state}`;
    return t(key as Key, { name: deviceName });
  };
  const colour =
    state === "failed" ? "text-error" : state === "completed" ? "text-success" : "text-muted";

  return (
    <li className="group flex min-h-14 items-center gap-3 border-b border-line py-2 last:border-0">
      <Thumbnail id={id} name={name} available={!receiving || state === "completed"} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-x-3 max-[560px]:flex-wrap">
          <span
            className="min-w-0 truncate max-[560px]:flex-1"
            title={transfer.folder ? `${transfer.folder}/${name}` : name}
          >
            {name}
          </span>
          <span className="shrink-0 text-xs text-muted tabular-nums">
            {formatSize(size, language)}
          </span>
          <span
            className={`ml-auto truncate text-right text-xs tabular-nums max-[560px]:w-full max-[560px]:text-left ${colour}`}
          >
            {status()}
          </span>
        </div>
        <div className="mt-1 flex items-center gap-3 text-xs text-muted">
          <span className="max-w-36 truncate max-[560px]:hidden">
            {receiving ? deviceName : t("thisComputer")}
          </span>
          <div
            className="route flex-1"
            role="progressbar"
            aria-label={name}
            aria-valuenow={percent(done, size)}
            data-still={state === "active" ? undefined : ""}
          >
            {moving && <span style={{ "--done": size ? done / size : 1 } as CSSProperties} />}
          </div>
          <span className="max-w-36 truncate max-[560px]:hidden">
            {receiving ? t("thisComputer") : deviceName}
          </span>
        </div>
      </div>
      <div className="flex w-16 justify-end">
        {receiving && (state === "active" || state === "queued") && (
          <IconButton label={`${t("pause")}: ${name}`} onClick={act("pause")}>
            <Pause size={15} />
          </IconButton>
        )}
        {state === "paused" && (
          <IconButton label={`${t("resume")}: ${name}`} onClick={act("resume")}>
            <Play size={15} />
          </IconButton>
        )}
        {(state === "failed" || (state === "interrupted" && receiving)) && (
          <IconButton label={`${t("retry")}: ${name}`} onClick={act("retry")}>
            <RotateCcw size={15} />
          </IconButton>
        )}
        {!receiving && (state === "sent" || state === "cancelled") && (
          <IconButton label={`${t("offerAgain")}: ${name}`} onClick={act("retry")}>
            <RotateCcw size={15} />
          </IconButton>
        )}
        {receiving && state === "completed" && (
          <>
            <IconButton
              label={`${t("open")}: ${name}`}
              onClick={() => void attempt(desktop.openReceived(id))}
            >
              <SquareArrowOutUpRight size={15} />
            </IconButton>
            <IconButton
              label={`${t("showInFolder")}: ${name}`}
              onClick={() => void attempt(desktop.revealReceived(id))}
            >
              <FolderOpen size={15} />
            </IconButton>
          </>
        )}
        {!isFinished(state) && state !== "verifying" && (
          <IconButton label={`${t("cancel")}: ${name}`} onClick={act("cancel")}>
            <X size={15} />
          </IconButton>
        )}
      </div>
    </li>
  );
});
