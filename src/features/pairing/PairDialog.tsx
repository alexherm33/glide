import { useState } from "react";
import { Button } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import type { PairRequest } from "../../types";

export function PairDialog({ request }: { request: PairRequest }) {
  const { t } = useText();
  const staged = useApp((s) => s.staged.length);
  const attempt = useApp((s) => s.attempt);
  const [remember, setRemember] = useState(false);
  const decide = (approve: boolean) => void attempt(desktop.decide(request.id, approve, remember));
  return (
    <Dialog title={t("pairTitle", { name: request.name })} onClose={() => decide(false)}>
      <div className="px-5 pb-5">
        <p
          className="my-4 text-center font-display text-[56px] leading-none font-semibold tracking-[0.14em] tabular-nums indent-[0.14em]"
          aria-label={request.code.split("").join(" ")}
        >
          {request.code}
        </p>
        <p className="text-center text-muted">{t("pairBody")}</p>
        {staged > 0 && (
          <p className="mt-2 text-center text-accent">{t("pairStaged", { count: staged })}</p>
        )}
        <label className="mt-5 flex items-center gap-2.5">
          <input
            type="checkbox"
            checked={remember}
            onChange={(e) => setRemember(e.target.checked)}
            className="size-4"
          />
          {t("remember")}
        </label>
        <div className="mt-5 grid grid-cols-2 gap-2">
          <Button onClick={() => decide(false)}>{t("deny")}</Button>
          <Button variant="primary" onClick={() => decide(true)}>
            {t("allow")}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
