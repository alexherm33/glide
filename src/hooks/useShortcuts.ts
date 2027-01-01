import { useEffect } from "react";
import { desktop } from "../services/desktop";
import { useApp } from "../stores/app";
import { actionFor, type ShortcutAction } from "../utils/shortcuts";

async function run(action: ShortcutAction): Promise<void> {
  const { send, open, attempt, toast, data, compose } = useApp.getState();
  switch (action) {
    case "chooseFiles":
      return send(await desktop.pickFiles());
    case "chooseFolder": {
      const folder = await desktop.pickFolder();
      return folder ? send([folder]) : undefined;
    }
    case "paste": {
      const pasted = await desktop.paste();
      if (pasted.kind === "files") await send(pasted.value);
      // The user sees the text, and who gets it, before it is sent.
      if (pasted.kind === "text" && data?.devices[0]) compose(data.devices[0].id, pasted.value);
      return;
    }
    case "refresh":
      await attempt(desktop.refreshPairing());
      return;
    case "copyLink":
      if (data?.pairing && (await attempt(desktop.copyText(data.pairing.url)))) toast("linkCopied");
      return;
    case "settings":
    case "history":
      open(action);
  }
}

/** Only while this window is active; nothing is registered system-wide. */
export function useShortcuts(): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const { data } = useApp.getState();
      if (!data) return;
      const action = actionFor(event, data.settings.shortcuts);
      // Keeps the built-in reload and print commands away.
      if (event.key === "F5" || (event.ctrlKey && "rp".includes(event.key.toLowerCase())))
        event.preventDefault();
      if (!action) return;
      const typing = event.target instanceof HTMLElement && event.target.closest("input, textarea");
      if (typing && action === "paste") return;
      if (document.querySelector("dialog[open]")) return;
      event.preventDefault();
      if (!event.repeat) void run(action);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}
