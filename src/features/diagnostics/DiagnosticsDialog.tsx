import { CircleAlert, CircleCheck, CircleHelp, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Button } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { useText, type Key } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import type { Check } from "../../types";

const SYMBOLS = {
  ok: [CircleCheck, "text-success"],
  warning: [TriangleAlert, "text-accent"],
  problem: [CircleAlert, "text-error"],
  unknown: [CircleHelp, "text-muted"],
} as const;

const ORDER = ["problem", "warning", "unknown", "ok"];

export function DiagnosticsDialog() {
  const { t } = useText();
  const open = useApp((s) => s.open);
  const [checks, setChecks] = useState<Check[] | null>(null);
  const run = useCallback(() => {
    setChecks(null);
    void desktop.diagnose().then(setChecks);
  }, []);
  useEffect(() => {
    void desktop.diagnose().then(setChecks);
  }, []);
  const sorted = checks?.toSorted((a, b) => ORDER.indexOf(a.status) - ORDER.indexOf(b.status));
  return (
    <Dialog title={t("diagTitle")} onClose={() => open(null)}>
      <div className="min-h-48 overflow-y-auto px-5" aria-live="polite" aria-busy={!checks}>
        {!sorted && <p className="py-6 text-muted">{t("diagRunning")}</p>}
        <ul>
          {sorted?.map((check) => {
            const [Symbol, colour] = SYMBOLS[check.status];
            return (
              <li key={check.id} className="flex gap-3 border-b border-line py-3 last:border-0">
                <Symbol size={18} className={`mt-px shrink-0 ${colour}`} aria-hidden="true" />
                <span className="selectable min-w-0">
                  {t(`diag_${check.id}_${check.result}` as Key, { detail: check.detail ?? "" })}
                </span>
              </li>
            );
          })}
        </ul>
      </div>
      <div className="flex justify-end border-t border-line px-5 py-3">
        <Button onClick={run} disabled={!checks}>
          {t("diagAgain")}
        </Button>
      </div>
    </Dialog>
  );
}
