import { Select, SettingRow, Switch } from "../../components/controls";
import { useText } from "../../hooks/useText";
import type { Settings } from "../../types";
import { useSettings } from "./useSettings";

export function GeneralTab() {
  const { t } = useText();
  const { settings, save } = useSettings();
  return (
    <>
      <SettingRow title={t("language")}>
        <Select
          aria-label={t("language")}
          value={settings.language}
          onChange={(e) => void save({ language: e.target.value as Settings["language"] })}
        >
          <option value="system">{t("systemDefault")}</option>
          <option value="en">English</option>
          <option value="nl">Nederlands</option>
        </Select>
      </SettingRow>
      <SettingRow title={t("theme")}>
        <Select
          aria-label={t("theme")}
          value={settings.theme}
          onChange={(e) => void save({ theme: e.target.value as Settings["theme"] })}
        >
          <option value="system">{t("systemDefault")}</option>
          <option value="light">{t("light")}</option>
          <option value="dark">{t("dark")}</option>
        </Select>
      </SettingRow>
      <SettingRow title={t("launchAtStartup")} note={t("launchAtStartupNote")}>
        <Switch
          label={t("launchAtStartup")}
          checked={settings.launchAtStartup}
          onChange={(launchAtStartup) => void save({ launchAtStartup })}
        />
      </SettingRow>
      <SettingRow title={t("minimiseToTray")} note={t("minimiseToTrayNote")}>
        <Switch
          label={t("minimiseToTray")}
          checked={settings.minimiseToTray}
          onChange={(minimiseToTray) => void save({ minimiseToTray })}
        />
      </SettingRow>
      <SettingRow title={t("explorerMenu")} note={t("explorerMenuNote")}>
        <Switch
          label={t("explorerMenu")}
          checked={settings.explorerMenu}
          onChange={(explorerMenu) => void save({ explorerMenu })}
        />
      </SettingRow>
      <SettingRow title={t("autoUpdates")} note={t("autoUpdatesNote")}>
        <Switch
          label={t("autoUpdates")}
          checked={settings.checkUpdates}
          onChange={(checkUpdates) => void save({ checkUpdates })}
        />
      </SettingRow>
      <SettingRow title={t("notifications")}>
        <Switch
          label={t("notifications")}
          checked={settings.notifications}
          onChange={(notifications) => void save({ notifications })}
        />
      </SettingRow>
      <SettingRow title={t("sounds")}>
        <Switch
          label={t("sounds")}
          checked={settings.sounds}
          onChange={(sounds) => void save({ sounds })}
        />
      </SettingRow>
    </>
  );
}
