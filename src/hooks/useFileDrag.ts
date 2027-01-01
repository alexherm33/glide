import { useEffect, useState } from "react";
import { desktop } from "../services/desktop";
import { useApp } from "../stores/app";

const IDLE = { dragging: false, target: null as string | null };

/** Files dragged from Windows, and the device they are held over. */
export function useFileDrag(): typeof IDLE {
  const [drag, setDrag] = useState(IDLE);
  useEffect(() => {
    const deviceAt = (position: { x: number; y: number }) => {
      // Tauri reports physical pixels.
      const element = document.elementFromPoint(
        position.x / devicePixelRatio,
        position.y / devicePixelRatio,
      );
      return element?.closest<HTMLElement>("[data-device]")?.dataset.device ?? null;
    };
    const stop = desktop.onFileDrag(({ payload }) => {
      if (payload.type === "leave") return setDrag(IDLE);
      const target = deviceAt(payload.position);
      if (payload.type !== "drop") return setDrag({ dragging: true, target });
      setDrag(IDLE);
      void useApp.getState().send(payload.paths, target ?? undefined);
    });
    return () => void stop.then((off) => off());
  }, []);
  return drag;
}
