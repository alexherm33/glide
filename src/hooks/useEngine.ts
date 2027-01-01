import { useEffect } from "react";
import { desktop } from "../services/desktop";
import { useApp } from "../stores/app";

/** Loads the state and keeps it current. */
export function useEngine(): void {
  useEffect(() => {
    const { load, apply, send } = useApp.getState();
    const collect = async () => {
      const files = await desktop.takePendingFiles();
      if (files.length > 0) await send(files);
    };
    const subscriptions = [desktop.onEvent(apply), desktop.onPendingFiles(() => void collect())];
    void Promise.all(subscriptions)
      // Load after subscribing, so nothing can slip in between.
      .then(load)
      .then(collect)
      .finally(() => void desktop.windowReady());
    return () => subscriptions.forEach((s) => void s.then((off) => off()));
  }, []);
}
