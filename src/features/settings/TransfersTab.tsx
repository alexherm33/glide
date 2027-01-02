import { Button, Select, SettingRow, Switch } from "../../components/controls";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import type { Settings } from "../../types";
import { PhotosSection } from "./PhotosSection";
import { useSettings } from "./useSettings";

export function TransfersTab() {
  const { t } = useText();
  const { settings, data, save } = useSettings();
  const attempt = useApp((s) => s.attempt);
  const change = async () => {
    const folder = await desktop.pickFolder();
    if (folder) await save({ downloadDir: folder });
  };
  return (
    <>
      <SettingRow
        title={t("downloadDir")}
        note={<span className="selectable break-all">{data.downloadDir}</span>}
      >
        <Button onClick={() => void attempt(desktop.openDownloadDir())}>{t("openFolder")}</Button>
        <Button onClick={() => void change()}>{t("change")}</Button>
      </SettingRow>
      <SettingRow title={t("askDestination")}>
        <Switch
          label={t("askDestination")}
          checked={settings.askDestination}
          onChange={(askDestination) => void save({ askDestination })}
        />
      </SettingRow>
      <SettingRow title={t("maxConcurrent")}>
        <Select
          aria-label={t("maxConcurrent")}
          value={settings.maxConcurrent}
          onChange={(e) => void save({ maxConcurrent: Number(e.target.value) })}
        >
          {[1, 2, 3, 4, 6, 8, 12, 16].map((n) => (
            <option key={n}>{n}</option>
          ))}
        </Select>
      </SettingRow>
      <SettingRow title={t("duplicates")}>
        <Select
          aria-label={t("duplicates")}
          value={settings.duplicates}
          onChange={(e) => void save({ duplicates: e.target.value as Settings["duplicates"] })}
        >
          <option value="rename">{t("dupRename")}</option>
          <option value="skip">{t("dupSkip")}</option>
          <option value="replace">{t("dupReplace")}</option>
        </Select>
      </SettingRow>
      <SettingRow title={t("organise")}>
        <Select
          aria-label={t("organise")}
          value={settings.organise}
          onChange={(e) => void save({ organise: e.target.value as Settings["organise"] })}
        >
          <option value="none">{t("orgNone")}</option>
          <option value="device">{t("orgDevice")}</option>
          <option value="type">{t("orgType")}</option>
          <option value="date">{t("orgDate")}</option>
        </Select>
      </SettingRow>
      <SettingRow
        title={t("convertHeic")}
        note={t(data.heicSupported ? "convertHeicNote" : "heicMissing")}
      >
        <Switch
          label={t("convertHeic")}
          disabled={!data.heicSupported}
          checked={settings.convertHeic}
          onChange={(convertHeic) => void save({ convertHeic })}
        />
      </SettingRow>
      <PhotosSection />
    </>
  );
}
