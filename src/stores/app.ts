import { create } from "zustand";
import { applyProgress, mergeTransfers } from "../../shared/types";
import { desktop } from "../services/desktop";
import { playSound } from "../services/sounds";
import type { CertificateStep, Destination, EngineEvent, Settings, Snapshot } from "../types";

export type Panel = "settings" | "history" | "diagnostics" | null;

export interface Toast {
  id: number;
  /** Translation key. */
  key: string;
  values?: Record<string, string | number>;
  error?: boolean;
}

interface AppState {
  data: Snapshot | null;
  panel: Panel;
  destinations: Destination[];
  /** Files chosen before a device was there, or before one was picked. */
  staged: string[];
  /** Several devices are connected and the user still has to pick one. */
  choosing: boolean;
  /** Device to write a text to. */
  composing: string | null;
  draft: string;
  toasts: Toast[];
  /** A newer version that can be downloaded. */
  update: string | null;
  /** What a running request for a certificate is doing. */
  certificateStep: CertificateStep | null;
  certificateError: string | null;

  load(): Promise<void>;
  apply(event: EngineEvent): void;
  open(panel: Panel): void;
  send(paths: string[], deviceId?: string): Promise<void>;
  compose(deviceId: string | null, draft?: string): void;
  clearStaged(): void;
  answerDestination(batch: string, folder: string | null): Promise<void>;
  saveSettings(change: Partial<Settings>): Promise<void>;
  setupCertificate(name: string, token: string): Promise<boolean>;
  toast(key: string, values?: Toast["values"], error?: boolean): void;
  dismissToast(id: number): void;
  setUpdate(version: string | null): void;
  /** Runs a command and shows its error, if any. */
  attempt(action: Promise<unknown>): Promise<boolean>;
}

let nextToast = 1;

export const useApp = create<AppState>((set, get) => {
  const patch = (change: Partial<Snapshot>) =>
    set((state) => (state.data ? { data: { ...state.data, ...change } } : {}));

  return {
    data: null,
    panel: null,
    destinations: [],
    staged: [],
    choosing: false,
    composing: null,
    draft: "",
    toasts: [],
    update: null,
    certificateStep: null,
    certificateError: null,

    async load() {
      set({ data: await desktop.snapshot() });
    },

    apply(event) {
      const { data } = get();
      if (!data) return;
      switch (event.type) {
        case "server":
          patch({ server: event.server });
          break;
        case "pairing":
          patch({ pairing: event.pairing });
          break;
        case "pairRequest":
          patch({ requests: [...data.requests, event.request] });
          if (data.settings.sounds) playSound("request");
          break;
        case "pairRequestClosed":
          patch({ requests: data.requests.filter((r) => r.id !== event.id) });
          break;
        case "devices":
          patch({ devices: event.devices });
          if (!event.devices.some((d) => d.id === get().composing)) set({ composing: null });
          break;
        case "deviceConnected": {
          if (data.settings.sounds) playSound("connect");
          const { staged } = get();
          // The approval dialog announced these files.
          if (staged.length > 0) void get().send(staged, event.device.id);
          break;
        }
        case "transfers": {
          patch({ transfers: mergeTransfers(data.transfers, event.transfers) });
          const received = event.transfers.some((t) => t.state === "completed" && !t.quiet);
          const busy = get().data?.transfers.some((t) =>
            ["queued", "active", "verifying"].includes(t.state),
          );
          if (received && !busy && data.settings.sounds) playSound("done");
          break;
        }
        case "transfersRemoved": {
          const removed = new Set(event.ids);
          patch({ transfers: data.transfers.filter((t) => !removed.has(t.id)) });
          break;
        }
        case "progress":
          patch({ transfers: applyProgress(data.transfers, event.items) });
          break;
        case "photosReceived":
          get().toast("photosReceived", { name: event.deviceName, count: event.count });
          if (data.settings.sounds) playSound("done");
          break;
        case "text":
          patch({ texts: [...data.texts, event.message] });
          break;
        case "askDestination":
          set({ destinations: [...get().destinations, event] });
          break;
        case "history":
          patch({ history: event.entries });
          break;
        case "certificate":
          if (get().certificateStep) set({ certificateStep: event.step });
          break;
        case "config":
        case "resync":
          void get().load();
      }
    },

    open: (panel) => set({ panel }),

    async send(paths, deviceId) {
      if (paths.length === 0) return;
      const devices = get().data?.devices ?? [];
      const target = deviceId ?? (devices.length === 1 ? devices[0]?.id : undefined);
      if (!target) {
        const staged = [...new Set([...get().staged, ...paths])];
        set({ staged, choosing: devices.length > 1 });
        return;
      }
      set({ staged: [], choosing: false });
      await get().attempt(desktop.share(target, paths));
    },

    compose: (composing, draft = "") => set({ composing, draft }),
    clearStaged: () => set({ staged: [], choosing: false }),

    async answerDestination(batch, folder) {
      set({ destinations: get().destinations.filter((d) => d.batch !== batch) });
      await get().attempt(desktop.chooseDestination(batch, folder));
    },

    async saveSettings(change) {
      const { data } = get();
      if (!data) return;
      const settings = { ...data.settings, ...change };
      patch({ settings });
      if (!(await get().attempt(desktop.updateSettings(settings))))
        patch({ settings: data.settings });
    },

    async setupCertificate(name, token) {
      set({ certificateStep: "name", certificateError: null });
      try {
        await desktop.setupCertificate(name, token);
        await get().load();
        return true;
      } catch (error) {
        set({ certificateError: String(error) });
        return false;
      } finally {
        set({ certificateStep: null });
      }
    },

    toast(key, values, error = false) {
      const id = nextToast++;
      set({ toasts: [...get().toasts.slice(-2), { id, key, values, error }] });
      setTimeout(() => get().dismissToast(id), error ? 7000 : 3000);
    },
    dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),

    setUpdate: (update) => set({ update }),

    async attempt(action) {
      try {
        await action;
        return true;
      } catch (error) {
        get().toast(`error_${String(error)}`, undefined, true);
        return false;
      }
    },
  };
});
