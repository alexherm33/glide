import { FolderUp, Upload } from "lucide-react";
import { Button } from "../../components/controls";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { DeviceRow } from "./DeviceRow";

/** Files can be dropped anywhere; `target` is the device under the pointer. */
export function SendPanel({ dragging, target }: { dragging: boolean; target: string | null }) {
  const { t } = useText();
  const devices = useApp((s) => s.data?.devices ?? []);
  const staged = useApp((s) => s.staged.length);
  const choosing = useApp((s) => s.choosing);
  const send = useApp((s) => s.send);
  const clearStaged = useApp((s) => s.clearStaged);

  return (
    <section aria-label={t("send")} className="flex min-h-0 min-w-0 flex-col gap-3">
      <div
        className={`flex min-h-44 flex-1 flex-col items-center justify-center rounded-lg border px-6 py-5 text-center transition-colors duration-150 ${
          dragging && !target ? "border-accent bg-accent-soft" : "border-line bg-surface"
        }`}
      >
        <Upload
          size={30}
          strokeWidth={1.5}
          aria-hidden="true"
          className={`text-accent transition-transform duration-150 ${dragging ? "-translate-y-1" : ""}`}
        />
        <p className="mt-3 font-display text-lg font-semibold">
          {t(dragging ? "dropNow" : "dropHere")}
        </p>
        <p className="text-sm text-muted">{t("orChoose")}</p>
        <div className="mt-4 flex flex-wrap justify-center gap-2">
          <Button
            variant="primary"
            onClick={() => void desktop.pickFiles().then((files) => send(files))}
          >
            {t("selectFiles")}
          </Button>
          <Button
            onClick={() => void desktop.pickFolder().then((folder) => send(folder ? [folder] : []))}
          >
            <FolderUp size={15} aria-hidden="true" />
            {t("selectFolder")}
          </Button>
        </div>
      </div>

      {staged > 0 && (
        <div
          role="status"
          className="flex items-center gap-3 rounded-lg bg-accent-soft py-2 pr-2 pl-4 text-sm"
        >
          <span className="min-w-0 flex-1">
            <strong className="font-semibold">{t("staged", { count: staged })}.</strong>{" "}
            {t(choosing && devices.length > 1 ? "chooseDevice" : "stagedHelp")}
          </span>
          <Button onClick={clearStaged}>{t("clear")}</Button>
        </div>
      )}

      {devices.length > 0 && (
        <ul aria-label={t("devices")} className="max-h-44 shrink-0 overflow-y-auto">
          {devices.map((device) => (
            <DeviceRow
              key={device.id}
              device={device}
              highlighted={target === device.id}
              choosing={choosing && staged > 0}
            />
          ))}
        </ul>
      )}
    </section>
  );
}
