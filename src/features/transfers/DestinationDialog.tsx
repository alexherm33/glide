import { formatSize } from "../../../shared/format";
import { Button } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import type { Destination } from "../../types";

export function DestinationDialog({ request }: { request: Destination }) {
  const { t, language } = useText();
  const standard = useApp((s) => s.data?.downloadDir ?? "");
  const answer = useApp((s) => s.answerDestination);
  const { batch, count } = request;
  return (
    <Dialog
      title={t("askTitle", { name: request.deviceName })}
      onClose={() => void answer(batch, null)}
    >
      <div className="px-5 pb-5">
        <p className="text-muted">
          {t("askBody", { count, size: formatSize(request.size, language) })}
        </p>
        <div className="mt-5 flex flex-col gap-2">
          <Button variant="primary" onClick={() => void answer(batch, standard)}>
            <span className="truncate">
              {t("useDefault", { folder: standard.split(/[\\/]/).pop() ?? standard })}
            </span>
          </Button>
          <Button
            onClick={async () => {
              const folder = await desktop.pickFolder();
              if (folder) await answer(batch, folder);
            }}
          >
            {t("chooseFolder")}
          </Button>
          <Button onClick={() => void answer(batch, null)}>{t("deny")}</Button>
        </div>
      </div>
    </Dialog>
  );
}
