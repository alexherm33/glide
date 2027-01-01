import { Button, Select, SettingRow } from "../../components/controls";
import { useText } from "../../hooks/useText";
import { useApp } from "../../stores/app";
import { CommitInput } from "./CommitInput";
import { EncryptionSection } from "./EncryptionSection";
import { useSettings } from "./useSettings";

export function NetworkTab() {
  const { t } = useText();
  const { settings, data, save } = useSettings();
  const open = useApp((s) => s.open);
  const { server } = data;
  return (
    <>
      <SettingRow title={t("computerNameLabel")}>
        <CommitInput
          label={t("computerNameLabel")}
          value={settings.deviceName ?? ""}
          placeholder={data.computerName}
          onCommit={(value) => save({ deviceName: value.trim() || null })}
        />
      </SettingRow>
      <SettingRow title={t("adapter")} note={server.adapter?.ip}>
        <Select
          aria-label={t("adapter")}
          value={settings.adapter ?? ""}
          onChange={(e) => void save({ adapter: e.target.value || null })}
        >
          <option value="">{t("adapterAuto")}</option>
          {server.adapters.map((a) => (
            <option key={`${a.id}-${a.ip}`} value={a.id}>
              {a.name} ({a.ip})
            </option>
          ))}
        </Select>
      </SettingRow>
      <SettingRow title={t("port")} note={t("portNote")}>
        <CommitInput
          label={t("port")}
          numeric
          value={settings.port?.toString() ?? ""}
          placeholder={t("automatic")}
          onCommit={(value) => {
            const port = Number(value);
            return save({ port: port >= 1024 && port <= 65535 ? port : null });
          }}
        />
      </SettingRow>
      <SettingRow title={t("diagnostics")}>
        <Button onClick={() => open("diagnostics")}>{t("diagnostics")}</Button>
      </SettingRow>
      <EncryptionSection />
    </>
  );
}
