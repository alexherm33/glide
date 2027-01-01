import { useApp } from "../../stores/app";
import type { Settings, Snapshot } from "../../types";

/** The tabs are only shown after the data has loaded. */
export function useSettings(): {
  settings: Settings;
  data: Snapshot;
  save: (change: Partial<Settings>) => Promise<void>;
} {
  const data = useApp((s) => s.data);
  const save = useApp((s) => s.saveSettings);
  if (!data) throw new Error("settings opened before loading");
  return { settings: data.settings, data, save };
}
