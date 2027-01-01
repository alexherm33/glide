import { useState } from "react";
import { Button, Input, Select, SettingRow, Switch } from "../../components/controls";
import { errorKey, useText, type Key } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { useSettings } from "./useSettings";

export function NetworkTab() {
  const { t } = useText();
  const { settings, data, save } = useSettings();
  const open = useApp((s) => s.open);
  const { server } = data;
  const fileName = (path: string) => path.split(/[\\/]/).pop() || t("notChosen");
  const saveTls = (change: Partial<typeof settings.tls>) =>
    save({ tls: { ...settings.tls, ...change } });
  const pick = async (field: "certificate" | "privateKey") => {
    const file = await desktop.pickCertificate();
    if (file) await saveTls({ [field]: file });
  };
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
      <SettingRow title={t("tls")} note={t("tlsNote")}>
        <Switch
          label={t("tls")}
          checked={settings.tls.enabled}
          onChange={(enabled) => void saveTls({ enabled })}
        />
      </SettingRow>
      <SettingRow title={t("tlsHost")}>
        <CommitInput
          label={t("tlsHost")}
          value={settings.tls.hostname}
          placeholder="glide.example.com"
          onCommit={(hostname) => saveTls({ hostname })}
        />
      </SettingRow>
      {(
        [
          ["certificate", "tlsCert"],
          ["privateKey", "tlsKey"],
        ] as ["certificate" | "privateKey", Key][]
      ).map(([field, label]) => (
        <SettingRow key={field} title={t(label)} note={fileName(settings.tls[field])}>
          <Button onClick={() => void pick(field)}>{t("choose")}</Button>
        </SettingRow>
      ))}
      <p className={`pt-3 text-sm ${server.error ? "text-error" : "text-muted"}`}>
        {server.error
          ? t(errorKey(server.error))
          : t(server.encrypted ? "isEncrypted" : "notEncrypted")}
      </p>
    </>
  );
}

/** Saves when the user is done typing, not on every key. */
function CommitInput({
  label,
  value,
  placeholder,
  numeric,
  onCommit,
}: {
  label: string;
  value: string;
  placeholder: string;
  numeric?: boolean;
  onCommit: (value: string) => Promise<void>;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const commit = async () => {
    if (draft !== null && draft !== value) await onCommit(draft);
    setDraft(null);
  };
  return (
    <Input
      aria-label={label}
      className="w-44"
      inputMode={numeric ? "numeric" : undefined}
      maxLength={numeric ? 5 : 100}
      value={draft ?? value}
      placeholder={placeholder}
      onChange={(e) => setDraft(numeric ? e.target.value.replace(/\D/g, "") : e.target.value)}
      onBlur={() => void commit()}
      onKeyDown={(e) => {
        if (e.key === "Enter") void commit();
      }}
    />
  );
}
