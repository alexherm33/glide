import { useState } from "react";
import { formatTime } from "../../../shared/format";
import { Button, Select, SettingRow } from "../../components/controls";
import { useText, type Key } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { useSettings } from "./useSettings";

const STEPS: Key[] = [
  "photosStepFind",
  "photosStepRepeat",
  "photosStepSend",
  "photosStepFinish",
  "photosStepNotify",
  "photosStepAllow",
  "photosStepHome",
];

/** New photos from an iPhone, through a shortcut that the user builds once. */
export function PhotosSection() {
  const { t, language } = useText();
  const { data } = useSettings();
  const attempt = useApp((s) => s.attempt);
  const [open, setOpen] = useState(false);
  const { encrypted } = data.server;
  return (
    <>
      <SettingRow title={t("photos")} note={t(encrypted ? "photosNote" : "photosNeedEncryption")}>
        <Button disabled={!encrypted} aria-expanded={open} onClick={() => setOpen(!open)}>
          {t(open ? "photosHide" : "photosShow")}
        </Button>
      </SettingRow>
      {data.photoKeys.map((key) => (
        <div key={key.id} className="flex items-center gap-3 border-b border-line py-2 pl-3">
          <div className="min-w-0 flex-1">
            <div className="truncate">{key.name}</div>
            <div className="text-xs text-muted">
              {t("photosLastUsed", { time: formatTime(key.lastUsed, language) })}
            </div>
          </div>
          <Button variant="danger" onClick={() => void attempt(desktop.removePhotoKey(key.id))}>
            {t("remove")}
          </Button>
        </div>
      ))}
      {open && encrypted && <Guide />}
    </>
  );
}

function Guide() {
  const { t } = useText();
  const { devices } = useSettings().data;
  const attempt = useApp((s) => s.attempt);
  const toast = useApp((s) => s.toast);
  const [chosen, setChosen] = useState("");
  const device = devices.find((d) => d.id === chosen) ?? devices[0];
  const send = async () => {
    if (device && (await attempt(desktop.createPhotoKey(device.id, t("photosFolder")))))
      toast("photosSent", { name: device.name });
  };
  return (
    <div className="border-b border-line py-3 text-sm">
      <ol className="list-decimal space-y-2 pl-5">
        <li>
          {t("photosStepAddress")}
          <div className="mt-1.5 flex flex-wrap items-center gap-2">
            {devices.length > 1 && (
              <Select
                aria-label={t("photosDevice")}
                value={device?.id}
                onChange={(e) => setChosen(e.target.value)}
              >
                {devices.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
              </Select>
            )}
            <Button variant="primary" disabled={!device} onClick={() => void send()}>
              {device ? t("photosSend", { name: device.name }) : t("photosConnectFirst")}
            </Button>
          </div>
        </li>
        {STEPS.map((step) => (
          <li key={step}>{t(step)}</li>
        ))}
      </ol>
      <p className="mt-3 text-xs leading-4 text-muted">{t("photosSecret")}</p>
    </div>
  );
}
