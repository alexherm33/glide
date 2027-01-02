/** What the desktop shell returns. Mirrors `core` and `src-tauri`. */
import type {
  Device,
  DeviceIcon,
  Direction,
  Progress,
  TextMessage,
  Transfer,
  TransferState,
} from "../shared/types";

export type AdapterKind = "ethernet" | "wifi" | "vpn" | "virtual" | "other";

export interface Adapter {
  id: string;
  name: string;
  description: string;
  kind: AdapterKind;
  ip: string;
}

export interface ServerInfo {
  status: "starting" | "running" | "offline" | "failed";
  adapter: Adapter | null;
  adapters: Adapter[];
  port: number;
  address: string | null;
  encrypted: boolean;
  /** Whether the name in the address can be looked up. Null while unknown. */
  nameFound: boolean | null;
  error: string | null;
}

export interface PairingInfo {
  url: string;
  code: string;
  expiresAt: number;
  qr: { size: number; modules: string };
}

export interface PairRequest {
  id: string;
  code: string;
  name: string;
  platform: string;
  icon: DeviceIcon;
  expiresAt: number;
}

export interface Remembered {
  id: string;
  name: string;
  platform: string;
  icon: DeviceIcon;
  lastConnected: number;
}

/** Lets a shortcut on this device add photos. */
export interface PhotoKey {
  id: string;
  name: string;
  lastUsed: number;
}

export interface HistoryEntry {
  id: string;
  direction: Direction;
  deviceName: string;
  name: string;
  size: number;
  state: TransferState;
  finishedAt: number;
  path: string | null;
}

export interface Settings {
  language: "system" | "en" | "nl";
  theme: "system" | "light" | "dark";
  launchAtStartup: boolean;
  minimiseToTray: boolean;
  notifications: boolean;
  sounds: boolean;
  compact: boolean;
  explorerMenu: boolean;
  checkUpdates: boolean;
  shortcuts: Record<string, string>;
  downloadDir: string | null;
  askDestination: boolean;
  maxConcurrent: number;
  duplicates: "rename" | "skip" | "replace";
  organise: "none" | "device" | "type" | "date";
  convertHeic: boolean;
  adapter: string | null;
  port: number | null;
  deviceName: string | null;
  tls: {
    enabled: boolean;
    automatic: boolean;
    hostname: string;
    certificate: string;
    privateKey: string;
  };
  pairingMinutes: number;
  historyDays: number;
  privateMode: boolean;
}

export interface CertificateInfo {
  name: string;
  expiresAt: number;
  /** Why the last renewal failed. */
  problem: string | null;
}

export type CertificateStep = "name" | "proof" | "issue";

export interface Snapshot {
  computerName: string;
  server: ServerInfo;
  pairing: PairingInfo | null;
  requests: PairRequest[];
  devices: Device[];
  remembered: Remembered[];
  photoKeys: PhotoKey[];
  transfers: Transfer[];
  texts: TextMessage[];
  history: HistoryEntry[];
  settings: Settings;
  certificate: CertificateInfo | null;
  downloadDir: string;
  heicSupported: boolean;
}

export interface Destination {
  batch: string;
  deviceName: string;
  count: number;
  size: number;
}

export interface Check {
  id: string;
  result: string;
  status: "ok" | "warning" | "problem" | "unknown";
  detail: string | null;
}

export type EngineEvent =
  | { type: "server"; server: ServerInfo }
  | { type: "pairing"; pairing: PairingInfo | null }
  | { type: "pairRequest"; request: PairRequest }
  | { type: "pairRequestClosed"; id: string }
  | { type: "devices"; devices: Device[] }
  | { type: "deviceConnected"; device: Device }
  | { type: "transfers"; transfers: Transfer[] }
  | { type: "transfersRemoved"; ids: string[] }
  | { type: "progress"; items: Progress[] }
  | { type: "text"; message: TextMessage }
  | ({ type: "askDestination" } & Destination)
  | { type: "history"; entries: HistoryEntry[] }
  | { type: "certificate"; step: CertificateStep }
  | { type: "photosReceived"; deviceName: string; count: number }
  | { type: "config" }
  | { type: "resync" };
