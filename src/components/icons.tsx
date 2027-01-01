import {
  File,
  FileArchive,
  FileCode,
  FileText,
  Image,
  Laptop,
  Music,
  Smartphone,
  Tablet,
  Video,
  type LucideIcon,
} from "lucide-react";
import { fileKind, type FileKind } from "../../shared/format";
import type { DeviceIcon } from "../../shared/types";

const DEVICES: Record<DeviceIcon, LucideIcon> = {
  phone: Smartphone,
  tablet: Tablet,
  computer: Laptop,
};

const FILES: Record<FileKind, LucideIcon> = {
  image: Image,
  video: Video,
  audio: Music,
  archive: FileArchive,
  document: FileText,
  code: FileCode,
  file: File,
};

export function DeviceSymbol({ icon, size = 18 }: { icon: DeviceIcon; size?: number }) {
  const Symbol = DEVICES[icon];
  return <Symbol size={size} strokeWidth={1.75} aria-hidden="true" />;
}

export function FileSymbol({ name, size = 18 }: { name: string; size?: number }) {
  const Symbol = FILES[fileKind(name)];
  return <Symbol size={size} strokeWidth={1.75} aria-hidden="true" />;
}
