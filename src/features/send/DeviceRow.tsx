import { MessageSquareText, Pencil, Send, Unplug } from "lucide-react";
import { useState } from "react";
import { formatTime } from "../../../shared/format";
import type { Device, DeviceIcon } from "../../../shared/types";
import { Button, IconButton, Input, Select } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { DeviceSymbol } from "../../components/icons";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";

export function DeviceRow({
  device,
  highlighted,
  choosing,
}: {
  device: Device;
  highlighted: boolean;
  choosing: boolean;
}) {
  const { t, language } = useText();
  const send = useApp((s) => s.send);
  const staged = useApp((s) => s.staged);
  const compose = useApp((s) => s.compose);
  const attempt = useApp((s) => s.attempt);
  const [editing, setEditing] = useState(false);
  const { id, name } = device;

  return (
    <li
      data-device={id}
      className={`arrive flex h-14 items-center gap-3 rounded-lg border px-3 ${
        highlighted ? "border-accent bg-accent-soft" : "border-transparent hover:bg-surface"
      }`}
    >
      <span className={device.online ? "text-accent" : "text-muted"}>
        <DeviceSymbol icon={device.icon} size={22} />
      </span>
      <div className="min-w-0 flex-1">
        <div className="truncate font-semibold">{name}</div>
        <div className="truncate text-xs text-muted">
          {device.online
            ? t("online")
            : `${t("away")}. ${t("lastSeen", { time: formatTime(device.lastSeen, language) })}`}
        </div>
      </div>
      {highlighted ? (
        <span className="text-sm text-accent">{t("dropTo", { name })}</span>
      ) : choosing ? (
        <Button variant="primary" onClick={() => void send(staged, id)}>
          {t("dropTo", { name })}
        </Button>
      ) : (
        <div className="flex">
          <IconButton
            label={t("sendFilesTo", { name })}
            onClick={() => void desktop.pickFiles().then((files) => send(files, id))}
          >
            <Send size={16} />
          </IconButton>
          <IconButton label={t("sendTextTo", { name })} onClick={() => compose(id)}>
            <MessageSquareText size={16} />
          </IconButton>
          <IconButton label={t("renameDevice")} onClick={() => setEditing(true)}>
            <Pencil size={15} />
          </IconButton>
          <IconButton
            label={`${t("disconnect")}: ${name}`}
            onClick={() => void attempt(desktop.disconnect(id))}
          >
            <Unplug size={16} />
          </IconButton>
        </div>
      )}
      {editing && <EditDevice device={device} onClose={() => setEditing(false)} />}
    </li>
  );
}

function EditDevice({ device, onClose }: { device: Device; onClose: () => void }) {
  const { t } = useText();
  const attempt = useApp((s) => s.attempt);
  const [name, setName] = useState(device.name);
  const [icon, setIcon] = useState<DeviceIcon>(device.icon);
  return (
    <Dialog title={t("renameDevice")} onClose={onClose}>
      <form
        className="flex flex-col gap-4 px-5 pb-5"
        onSubmit={async (event) => {
          event.preventDefault();
          if (await attempt(desktop.updateDevice(device.id, name, icon))) onClose();
        }}
      >
        <label className="flex flex-col gap-1.5 text-sm">
          {t("deviceName")}
          <Input
            data-autofocus
            maxLength={40}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1.5 text-sm">
          {t("deviceIcon")}
          <Select
            className="max-w-none"
            value={icon}
            onChange={(e) => setIcon(e.target.value as DeviceIcon)}
          >
            <option value="phone">{t("phone")}</option>
            <option value="tablet">{t("tablet")}</option>
            <option value="computer">{t("computer")}</option>
          </Select>
        </label>
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t("cancel")}</Button>
          <Button type="submit" variant="primary" disabled={!name.trim()}>
            {t("save")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
