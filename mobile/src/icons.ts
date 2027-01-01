import {
  ArrowDownToLine,
  Camera,
  Check,
  Copy,
  Ellipsis,
  ExternalLink,
  File as FileIcon,
  FileArchive,
  FileCode,
  FileText,
  Folder,
  Image,
  Images,
  Monitor,
  Music,
  Pause,
  Play,
  RotateCcw,
  Type,
  Unplug,
  Upload,
  Video,
  X,
  createElement,
} from "lucide";
import { type FileKind } from "../../shared/format";

const ICONS = {
  download: ArrowDownToLine,
  camera: Camera,
  check: Check,
  copy: Copy,
  more: Ellipsis,
  external: ExternalLink,
  folder: Folder,
  photos: Images,
  computer: Monitor,
  pause: Pause,
  resume: Play,
  retry: RotateCcw,
  text: Type,
  disconnect: Unplug,
  upload: Upload,
  close: X,
  image: Image,
  video: Video,
  audio: Music,
  archive: FileArchive,
  document: FileText,
  code: FileCode,
  file: FileIcon,
} satisfies Record<FileKind | string, unknown>;

export type IconName = keyof typeof ICONS;

export function icon(name: IconName, size = 20): SVGElement {
  return createElement(ICONS[name], {
    width: size,
    height: size,
    "stroke-width": 1.75,
    "aria-hidden": "true",
  });
}
