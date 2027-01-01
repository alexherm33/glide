import { useState } from "react";
import { Button, SettingRow } from "../../components/controls";
import { useText, type Key } from "../../hooks/useText";
import { useApp } from "../../stores/app";
import {
  SHORTCUT_ACTIONS,
  describeKeys,
  isUsable,
  shortcutFor,
  type ShortcutAction,
} from "../../utils/shortcuts";
import { useSettings } from "./useSettings";

export function KeyboardTab() {
  const { t } = useText();
  const { settings, save } = useSettings();
  const toast = useApp((s) => s.toast);
  const [recording, setRecording] = useState<ShortcutAction | null>(null);
  const name = (action: ShortcutAction) => t(`shortcut_${action}` as Key);

  const record = (action: ShortcutAction) => (event: React.KeyboardEvent) => {
    if (recording !== action || event.key === "Tab") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") return setRecording(null);
    const keys = describeKeys(event);
    if (!keys || !isUsable(event.nativeEvent)) return;
    const other = SHORTCUT_ACTIONS.find(
      (a) => a !== action && shortcutFor(a, settings.shortcuts) === keys,
    );
    setRecording(null);
    if (other) toast("shortcutTaken", { action: name(other) });
    else void save({ shortcuts: { ...settings.shortcuts, [action]: keys } });
  };

  return (
    <>
      <p className="pb-2 text-sm text-muted">{t("shortcutsNote")}</p>
      {SHORTCUT_ACTIONS.map((action) => (
        <SettingRow key={action} title={name(action)}>
          <Button
            aria-label={`${name(action)}: ${shortcutFor(action, settings.shortcuts)}`}
            className="min-w-32"
            onClick={() => setRecording(action)}
            onBlur={() => setRecording(null)}
            onKeyDown={record(action)}
          >
            {recording === action ? t("pressKeys") : shortcutFor(action, settings.shortcuts)}
          </Button>
        </SettingRow>
      ))}
      <div className="pt-3">
        <Button onClick={() => void save({ shortcuts: {} })}>{t("resetShortcuts")}</Button>
      </div>
    </>
  );
}
