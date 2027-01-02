/** Mirrors the serialised types in `core`. */

export type Direction = "receive" | "send";

export type TransferState =
  | "ready"
  | "waiting"
  | "queued"
  | "active"
  | "paused"
  | "verifying"
  | "completed"
  | "sent"
  | "skipped"
  | "interrupted"
  | "failed"
  | "cancelled";

export interface Transfer {
  id: string;
  /** Seen from the computer: `receive` means device to computer. */
  direction: Direction;
  deviceId: string;
  deviceName: string;
  name: string;
  folder: string;
  size: number;
  done: number;
  state: TransferState;
  speed: number;
  eta: number | null;
  error: string | null;
  verified: boolean;
  /** Part of a larger run that is announced once, at its end. */
  quiet: boolean;
  createdAt: number;
  finishedAt: number | null;
}

export interface Progress {
  id: string;
  done: number;
  speed: number;
  eta: number | null;
}

export type DeviceIcon = "phone" | "tablet" | "computer";

export interface Device {
  id: string;
  name: string;
  platform: string;
  icon: DeviceIcon;
  online: boolean;
  connectedAt: number;
  lastSeen: number;
  remembered: boolean;
}

export interface TextMessage {
  id: string;
  deviceId: string;
  deviceName: string;
  fromDesktop: boolean;
  text: string;
  at: number;
}

const FINISHED: TransferState[] = ["completed", "sent", "skipped", "failed", "cancelled"];

export const isFinished = (state: TransferState): boolean => FINISHED.includes(state);

/** Newest first, and files of one batch in the order they were added. */
export function mergeTransfers(list: Transfer[], changed: Transfer[]): Transfer[] {
  const updates = new Map(changed.map((t) => [t.id, t]));
  const merged = list.map((t) => {
    const update = updates.get(t.id);
    updates.delete(t.id);
    return update ?? t;
  });
  return [...updates.values(), ...merged];
}

export function applyProgress(list: Transfer[], items: Progress[]): Transfer[] {
  const updates = new Map(items.map((p) => [p.id, p]));
  return list.map((t) => {
    const update = updates.get(t.id);
    return update && t.state === "active" ? { ...t, ...update } : t;
  });
}

/** Returns the address when the whole text is one web link. */
export function asLink(text: string): string | null {
  const trimmed = text.trim();
  if (/\s/.test(trimmed) || !/^https?:\/\//i.test(trimmed)) return null;
  try {
    return new URL(trimmed).href;
  } catch {
    return null;
  }
}
