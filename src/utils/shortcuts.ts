export const DEFAULT_SHORTCUTS = {
  chooseFiles: "Ctrl+O",
  chooseFolder: "Ctrl+Shift+O",
  paste: "Ctrl+V",
  refresh: "Ctrl+R",
  settings: "Ctrl+,",
  history: "Ctrl+H",
  copyLink: "Ctrl+L",
} as const;

export type ShortcutAction = keyof typeof DEFAULT_SHORTCUTS;

export const SHORTCUT_ACTIONS = Object.keys(DEFAULT_SHORTCUTS) as ShortcutAction[];

type KeyPress = Pick<KeyboardEvent, "key" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey">;

/** `Ctrl+Shift+O`, or null when only modifier keys are down. */
export function describeKeys(event: KeyPress): string | null {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "Dead"].includes(event.key)) return null;
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  const parts = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key];
  return parts.filter(Boolean).join("+");
}

export function shortcutFor(action: ShortcutAction, custom: Record<string, string>): string {
  return custom[action] ?? DEFAULT_SHORTCUTS[action];
}

export function actionFor(event: KeyPress, custom: Record<string, string>): ShortcutAction | null {
  const keys = describeKeys(event);
  return SHORTCUT_ACTIONS.find((action) => shortcutFor(action, custom) === keys) ?? null;
}

/** Needs Ctrl or Alt, or a function key, so typing never triggers it. */
export function isUsable(event: KeyPress): boolean {
  return event.ctrlKey || event.altKey || /^F\d{1,2}$/.test(event.key);
}
