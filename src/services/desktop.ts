/** The only place that talks to the desktop shell. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { DeviceIcon } from "../../shared/types";
import type { Check, EngineEvent, Settings, Snapshot } from "../types";

export type Pasted =
  { kind: "files"; value: string[] } | { kind: "text"; value: string } | { kind: "nothing" };

export type TransferAction = "cancel" | "pause" | "resume" | "retry";

export const desktop = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  refreshPairing: () => invoke<void>("refresh_pairing"),
  decide: (id: string, approve: boolean, remember: boolean) =>
    invoke<void>("decide", { id, approve, remember }),
  disconnect: (id: string) => invoke<void>("disconnect", { id }),
  disconnectAll: () => invoke<void>("disconnect_all"),
  updateDevice: (id: string, name: string, icon: DeviceIcon) =>
    invoke<void>("update_device", { id, name, icon }),
  forgetDevice: (id: string | null) => invoke<void>("forget_device", { id }),
  pickFiles: () => invoke<string[]>("pick_files"),
  pickFolder: () => invoke<string | null>("pick_folder"),
  share: (device: string, paths: string[]) => invoke<number>("share", { device, paths }),
  takePendingFiles: () => invoke<string[]>("take_pending_files"),
  paste: () => invoke<Pasted>("paste"),
  sendText: (device: string, text: string) => invoke<void>("send_text", { device, text }),
  removeText: (id: string) => invoke<void>("remove_text", { id }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  openLink: (url: string) => invoke<void>("open_link", { url }),
  transfer: (id: string, action: TransferAction) => invoke<void>("transfer_action", { id, action }),
  clearFinished: () => invoke<void>("clear_finished"),
  chooseDestination: (batch: string, folder: string | null) =>
    invoke<void>("choose_destination", { batch, folder }),
  openReceived: (id: string) => invoke<void>("open_received", { id }),
  revealReceived: (id: string) => invoke<void>("reveal_received", { id }),
  openDownloadDir: () => invoke<void>("open_download_dir"),
  thumbnail: (id: string) => invoke<string>("thumbnail", { id }),
  clearHistory: (id: string | null) => invoke<void>("clear_history", { id }),
  updateSettings: (settings: Settings) => invoke<void>("update_settings", { settings }),
  pickCertificate: () => invoke<string | null>("pick_certificate"),
  setupCertificate: (name: string, token: string) =>
    invoke<void>("setup_certificate", { name, token }),
  renewCertificate: () => invoke<void>("renew_certificate"),
  removeCertificate: () => invoke<void>("remove_certificate"),
  createPhotoKey: (device: string, folder: string) =>
    invoke<void>("create_photo_key", { device, folder }),
  removePhotoKey: (id: string) => invoke<void>("remove_photo_key", { id }),
  clearTemp: () => invoke<number>("clear_temp"),
  diagnose: () => invoke<Check[]>("diagnose"),
  setCompact: (compact: boolean) => invoke<void>("set_compact", { compact }),
  appInfo: () => invoke<{ version: string; repository: string }>("app_info"),
  openRepository: (releases: boolean) => invoke<void>("open_repository", { releases }),
  /** The newer version, or `null` if this is the newest. */
  checkUpdate: () => invoke<string | null>("check_update"),
  windowReady: () => invoke<void>("window_ready"),

  onEvent: (handler: (event: EngineEvent) => void) =>
    listen<EngineEvent>("engine", (event) => handler(event.payload)),
  onPendingFiles: (handler: () => void) => listen("pending-files", handler),
  onFileDrag: (handler: Parameters<ReturnType<typeof getCurrentWebview>["onDragDropEvent"]>[0]) =>
    getCurrentWebview().onDragDropEvent(handler),

  minimise: () => getCurrentWindow().minimize(),
  toggleMaximise: () => getCurrentWindow().toggleMaximize(),
  isMaximised: () => getCurrentWindow().isMaximized(),
  onResized: (handler: () => void) => getCurrentWindow().onResized(handler),
  close: () => getCurrentWindow().close(),
};
