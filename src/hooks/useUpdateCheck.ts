import { useEffect } from "react";
import { desktop } from "../services/desktop";
import { useApp } from "../stores/app";

const DAY = 24 * 60 * 60 * 1000;

/** At the start and once a day, unless the user turned it off. */
export function useUpdateCheck(): void {
  const enabled = useApp((s) => s.data?.settings.checkUpdates ?? false);
  const setUpdate = useApp((s) => s.setUpdate);
  useEffect(() => {
    if (!enabled) return;
    // Without internet there is nothing to report: Glide works offline.
    const check = () => void desktop.checkUpdate().then(setUpdate, () => undefined);
    check();
    const timer = setInterval(check, DAY);
    return () => clearInterval(timer);
  }, [enabled, setUpdate]);
}
