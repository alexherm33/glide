import { useMemo } from "react";
import type { PairingInfo } from "../../types";

/** Always dark on white: many cameras cannot read an inverted code. */
export function QrCode({
  qr,
  label,
  dimmed,
}: {
  qr: PairingInfo["qr"];
  label: string;
  dimmed?: boolean;
}) {
  const path = useMemo(() => {
    let d = "";
    for (let y = 0; y < qr.size; y++) {
      for (let x = 0; x < qr.size; x++) {
        if (qr.modules[y * qr.size + x] !== "1") continue;
        let width = 1;
        while (x + width < qr.size && qr.modules[y * qr.size + x + width] === "1") width++;
        d += `M${x} ${y}h${width}v1h-${width}z`;
        x += width;
      }
    }
    return d;
  }, [qr]);
  // Four modules of white around the code are part of the standard.
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`-4 -4 ${qr.size + 8} ${qr.size + 8}`}
      shapeRendering="crispEdges"
      className={`size-full rounded-lg bg-white ${dimmed ? "opacity-20" : ""}`}
    >
      <path d={path} fill="#101113" />
    </svg>
  );
}
