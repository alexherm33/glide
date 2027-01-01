import { useEffect, useState } from "react";
import { Button, SettingRow } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { Logo } from "../../components/Logo";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";

export function AboutTab() {
  const { t } = useText();
  const attempt = useApp((s) => s.attempt);
  const [info, setInfo] = useState<{ version: string; repository: string } | null>(null);
  const update = useApp((s) => s.update);
  const setUpdate = useApp((s) => s.setUpdate);
  const [checking, setChecking] = useState(false);
  const [newest, setNewest] = useState(false);
  const check = async () => {
    setChecking(true);
    const done = await attempt(
      desktop.checkUpdate().then((version) => {
        setUpdate(version);
        setNewest(version === null);
      }),
    );
    if (!done) setNewest(false);
    setChecking(false);
  };
  const [licences, setLicences] = useState<string | null>(null);
  const showLicences = async () => setLicences(await (await fetch("/licenses.txt")).text());
  useEffect(() => {
    void desktop.appInfo().then(setInfo);
  }, []);
  return (
    <>
      <div className="flex items-center gap-4 pt-2 pb-5">
        <Logo size={44} />
        <div>
          <div className="font-display text-lg font-semibold">Glide</div>
          <div className="text-muted">{t("tagline")}</div>
        </div>
        {info && (
          <div className="selectable ml-auto text-sm text-muted">
            {t("version", { version: info.version })}
          </div>
        )}
      </div>
      <p className="selectable max-w-[62ch] border-t border-line py-4">{t("privacyText")}</p>
      <div className="border-t border-line">
        <SettingRow title={t("licences")} note={t("licenceText")}>
          <Button onClick={() => void showLicences()}>{t("show")}</Button>
        </SettingRow>
      </div>
      {licences !== null && (
        <Dialog wide title={t("licences")} onClose={() => setLicences(null)}>
          <pre
            tabIndex={0}
            className="selectable min-h-0 flex-1 overflow-auto px-5 pb-5 font-sans text-xs whitespace-pre-wrap"
          >
            {licences}
          </pre>
        </Dialog>
      )}
      {info?.repository && (
        <div className="border-t border-line">
          <SettingRow title={t("repository")} note={info.repository}>
            <Button onClick={() => void attempt(desktop.openRepository(false))}>{t("open")}</Button>
          </SettingRow>
          <SettingRow
            title={t("checkUpdates")}
            note={
              update
                ? t("updateAvailable", { version: update })
                : newest
                  ? t("upToDate")
                  : undefined
            }
          >
            {update ? (
              <Button onClick={() => void attempt(desktop.openRepository(true))}>
                {t("download")}
              </Button>
            ) : (
              <Button disabled={checking} onClick={() => void check()}>
                {t("checkNow")}
              </Button>
            )}
          </SettingRow>
        </div>
      )}
    </>
  );
}
