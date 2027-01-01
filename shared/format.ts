import type { Language } from "./i18n";

const UNITS = ["B", "KB", "MB", "GB", "TB"];

/** Decimal units, like phones and network speeds. */
export function formatSize(bytes: number, language: Language): string {
  let unit = 0;
  let value = bytes;
  while (value >= 999.5 && unit < UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = unit < 2 || value >= 100 ? 0 : 1;
  const number = new Intl.NumberFormat(language, { maximumFractionDigits: digits }).format(value);
  return `${number} ${UNITS[unit]}`;
}

export function formatSpeed(bytesPerSecond: number, language: Language): string {
  const number = new Intl.NumberFormat(language, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(bytesPerSecond / 1_000_000);
  return `${number} MB/s`;
}

/** `42 s`, `3 min`, `1:05 h` (Dutch: `1:05 u`). */
export function formatDuration(seconds: number, language: Language): string {
  if (seconds < 60) return `${Math.max(1, Math.round(seconds))} s`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} min`;
  const hours = Math.floor(seconds / 3600);
  const minutes = String(Math.floor((seconds % 3600) / 60)).padStart(2, "0");
  return `${hours}:${minutes} ${language === "nl" ? "u" : "h"}`;
}

export function percent(done: number, size: number): number {
  if (size === 0) return 100;
  return Math.min(100, Math.floor((done / size) * 100));
}

export function formatTime(ms: number, language: Language): string {
  const date = new Date(ms);
  const today = date.toDateString() === new Date().toDateString();
  return new Intl.DateTimeFormat(
    language,
    today ? { timeStyle: "short" } : { dateStyle: "medium", timeStyle: "short" },
  ).format(date);
}

export type FileKind = "image" | "video" | "audio" | "archive" | "document" | "code" | "file";

const KINDS: [FileKind, string][] = [
  ["image", "jpg jpeg png gif webp heic heif bmp tif tiff svg avif raw dng"],
  ["video", "mp4 mov mkv avi webm m4v 3gp"],
  ["audio", "mp3 m4a wav flac ogg aac opus"],
  ["archive", "zip rar 7z tar gz xz bz2"],
  ["document", "pdf doc docx txt md rtf odt xls xlsx csv ods ppt pptx odp epub pages numbers key"],
  ["code", "js ts tsx jsx rs py html css json xml yml yaml sh c cpp h java go"],
];

export function fileKind(name: string): FileKind {
  const extension = name.split(".").pop()?.toLowerCase() ?? "";
  return KINDS.find(([, list]) => list.split(" ").includes(extension))?.[0] ?? "file";
}
