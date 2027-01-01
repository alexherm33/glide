import { useMemo, useState } from "react";
import { isFinished, type Transfer } from "../../../shared/types";
import { Button } from "../../components/controls";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { TransferRow } from "./TransferRow";

const PAGE = 50;
const rank = (t: Transfer) =>
  ["active", "verifying"].includes(t.state) ? 0 : isFinished(t.state) ? 2 : 1;

/** Absent while there is nothing to show. */
export function TransferList() {
  const { t } = useText();
  const transfers = useApp((s) => s.data?.transfers ?? []);
  const attempt = useApp((s) => s.attempt);
  const [shown, setShown] = useState(PAGE);
  const sorted = useMemo(() => [...transfers].sort((a, b) => rank(a) - rank(b)), [transfers]);
  if (transfers.length === 0) return null;
  return (
    <section
      aria-label={t("transfers")}
      className="flex min-h-0 flex-1 flex-col border-t border-line"
    >
      <div className="flex h-11 shrink-0 items-center justify-between px-6">
        <h2 className="font-semibold">{t("transfers")}</h2>
        {transfers.some((x) => isFinished(x.state)) && (
          <button
            type="button"
            onClick={() => void attempt(desktop.clearFinished())}
            className="h-7 rounded-md px-2 text-sm text-accent hover:bg-raised"
          >
            {t("clearFinished")}
          </button>
        )}
      </div>
      <ul className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-6 pb-3">
        {sorted.slice(0, shown).map((transfer) => (
          <TransferRow key={transfer.id} transfer={transfer} />
        ))}
        {sorted.length > shown && (
          <li className="py-3 text-center">
            <Button onClick={() => setShown(shown + PAGE * 4)}>
              {t("moreFiles", { count: sorted.length - shown })}
            </Button>
          </li>
        )}
      </ul>
    </section>
  );
}
