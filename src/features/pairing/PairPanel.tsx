import { Copy, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { formatDuration } from "../../../shared/format";
import { Button, IconButton, Select } from "../../components/controls";
import { errorKey, useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { QrCode } from "./QrCode";

/** `compact` leaves room for the transfers below. */
export function PairPanel({ compact }: { compact: boolean }) {
  const { t } = useText();
  const server = useApp((s) => s.data?.server);
  const pairing = useApp((s) => s.data?.pairing);
  const attempt = useApp((s) => s.attempt);
  const toast = useApp((s) => s.toast);
  const open = useApp((s) => s.open);

  if (!server) return null;
  if (server.status === "offline" || server.status === "failed") {
    const offline = server.status === "offline";
    return (
      <section className="flex flex-col items-start justify-center gap-3">
        <h2 className="font-display text-xl font-semibold">
          {t(offline ? "offlineTitle" : "failedTitle")}
        </h2>
        <p className="text-muted">{offline ? t("offlineBody") : t(errorKey(server.error))}</p>
        <Button onClick={() => open("diagnostics")}>{t("diagnostics")}</Button>
        {!offline && <ConnectUnencrypted />}
      </section>
    );
  }

  const copyLink = async () => {
    if (pairing && (await attempt(desktop.copyText(pairing.url)))) toast("linkCopied");
  };

  return (
    <section
      aria-label={t("connectDevice")}
      className="flex flex-col items-center justify-center text-center"
    >
      <div
        className={`relative rounded-lg border border-line ${compact ? "size-[152px]" : "size-[204px]"}`}
      >
        {pairing ? (
          <QrCode qr={pairing.qr} label={t("qrLabel")} />
        ) : (
          <div className="grid size-full place-items-center rounded-lg bg-raised p-4">
            <div className="flex flex-col items-center gap-3">
              <p className="text-sm text-muted">{t("codeExpired")}</p>
              <Button variant="primary" onClick={() => void attempt(desktop.refreshPairing())}>
                {t("refreshCode")}
              </Button>
            </div>
          </div>
        )}
      </div>
      <h2 className={`font-display text-lg font-semibold ${compact ? "mt-2" : "mt-4"}`}>
        {t("scanToConnect")}
      </h2>
      {!compact && <p className="mt-1 max-w-64 text-sm text-muted">{t("scanHelp")}</p>}
      {pairing && (
        <div
          className={`w-full max-w-72 border-t border-line text-left ${compact ? "mt-2 pt-2" : "mt-4 pt-3"}`}
        >
          <p className="text-xs text-muted">{t("noCamera")}</p>
          <div className="mt-1 flex items-center gap-1">
            <div className="min-w-0 flex-1 text-sm">
              <div className="selectable break-all">
                {server.address?.replace(/^http:\/\//, "")}
              </div>
              <div className="selectable font-semibold tracking-wider tabular-nums">
                {pairing.code.slice(0, 4)}-{pairing.code.slice(4)}
              </div>
            </div>
            <IconButton label={t("copyLink")} onClick={() => void copyLink()}>
              <Copy size={16} />
            </IconButton>
            <IconButton
              label={t("refreshCode")}
              onClick={() => void attempt(desktop.refreshPairing())}
            >
              <RefreshCw size={16} />
            </IconButton>
          </div>
          <Expiry expiresAt={pairing.expiresAt} />
        </div>
      )}
      {server.nameFound === false && (
        <div role="status" className="mt-3 w-full max-w-72 border-t border-line pt-3 text-left">
          <p className="mb-2 text-xs text-error">{t("nameMissing")}</p>
          <ConnectUnencrypted />
        </div>
      )}
      <AdapterPicker />
    </section>
  );
}

/** Encryption is never dropped silently, so the user decides. */
function ConnectUnencrypted() {
  const { t } = useText();
  const tls = useApp((s) => s.data?.settings.tls);
  const saveSettings = useApp((s) => s.saveSettings);
  if (!tls?.enabled) return null;
  return (
    <Button onClick={() => void saveSettings({ tls: { ...tls, enabled: false } })}>
      {t("connectUnencrypted")}
    </Button>
  );
}

function Expiry({ expiresAt }: { expiresAt: number }) {
  const { t, language } = useText();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 10_000);
    return () => clearInterval(timer);
  }, []);
  const left = Math.max(1, (expiresAt - now) / 1000);
  return (
    <p className="mt-1 text-xs text-muted">
      {t("codeExpires", { time: formatDuration(left, language) })}
    </p>
  );
}

/** Only when there is a real choice; virtual adapters stay in the settings. */
function AdapterPicker() {
  const { t } = useText();
  const server = useApp((s) => s.data?.server);
  const chosen = useApp((s) => s.data?.settings.adapter);
  const saveSettings = useApp((s) => s.saveSettings);
  const useful = server?.adapters.filter(
    (a) =>
      a.id === server.adapter?.id ||
      ((a.kind === "ethernet" || a.kind === "wifi") && !a.ip.startsWith("169.254.")),
  );
  if (!server || !useful || useful.length < 2) return null;
  return (
    <label className="mt-3 flex w-full max-w-72 items-center justify-between gap-3 text-xs text-muted">
      {t("adapter")}
      <Select
        value={chosen ?? ""}
        onChange={(e) => void saveSettings({ adapter: e.target.value || null })}
      >
        <option value="">{t("adapterAuto")}</option>
        {useful.map((a) => (
          <option key={`${a.id}-${a.ip}`} value={a.id}>
            {a.name} ({a.ip})
          </option>
        ))}
      </Select>
    </label>
  );
}
