import { formatSize, formatTime } from "../../../shared/format";
import { Button, Select, SettingRow, Switch } from "../../components/controls";
import { DeviceSymbol } from "../../components/icons";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { useSettings } from "./useSettings";

export function PrivacyTab() {
  const { t, language } = useText();
  const { settings, data, save } = useSettings();
  const attempt = useApp((s) => s.attempt);
  const toast = useApp((s) => s.toast);
  const load = useApp((s) => s.load);
  const forget = async (id: string | null) => {
    await attempt(desktop.forgetDevice(id));
    await load();
  };
  const clearTemp = () =>
    attempt(
      desktop.clearTemp().then((freed) => toast("freed", { size: formatSize(freed, language) })),
    );
  return (
    <>
      <SettingRow title={t("pairingMinutes")}>
        <Select
          aria-label={t("pairingMinutes")}
          value={settings.pairingMinutes}
          onChange={(e) => void save({ pairingMinutes: Number(e.target.value) })}
        >
          {[1, 2, 5, 10, 30, 60].map((count) => (
            <option key={count} value={count}>
              {t("minutes", { count })}
            </option>
          ))}
        </Select>
      </SettingRow>
      <SettingRow title={t("disconnectAll")} note={data.devices.map((d) => d.name).join(", ")}>
        <Button
          variant="danger"
          disabled={data.devices.length === 0}
          onClick={() => void attempt(desktop.disconnectAll())}
        >
          {t("disconnect")}
        </Button>
      </SettingRow>
      <SettingRow
        title={t("rememberedDevices")}
        note={data.remembered.length === 0 ? t("noRemembered") : undefined}
      >
        {data.remembered.length > 1 && (
          <Button onClick={() => void forget(null)}>{t("forgetAll")}</Button>
        )}
      </SettingRow>
      {data.remembered.map((device) => (
        <div key={device.id} className="flex items-center gap-3 border-b border-line py-2 pl-3">
          <DeviceSymbol icon={device.icon} />
          <div className="min-w-0 flex-1">
            <div className="truncate">{device.name}</div>
            <div className="text-xs text-muted">
              {t("lastSeen", { time: formatTime(device.lastConnected, language) })}
            </div>
          </div>
          <Button onClick={() => void forget(device.id)}>{t("forget")}</Button>
        </div>
      ))}
      <SettingRow title={t("historyDays")}>
        <Select
          aria-label={t("historyDays")}
          disabled={settings.privateMode}
          value={settings.historyDays}
          onChange={(e) => void save({ historyDays: Number(e.target.value) })}
        >
          {[1, 7, 30, 90, 365].map((count) => (
            <option key={count} value={count}>
              {t("days", { count })}
            </option>
          ))}
          <option value={0}>{t("untilCleared")}</option>
        </Select>
      </SettingRow>
      <SettingRow title={t("privateMode")} note={t("privateModeNote")}>
        <Switch
          label={t("privateMode")}
          checked={settings.privateMode}
          onChange={(privateMode) => void save({ privateMode })}
        />
      </SettingRow>
      <SettingRow title={t("clearTemp")} note={t("clearTempNote")}>
        <Button onClick={() => void clearTemp()}>{t("remove")}</Button>
      </SettingRow>
    </>
  );
}
