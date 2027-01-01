import { useState, type FormEvent } from "react";
import { Button, Input, Select, SettingRow } from "../../components/controls";
import { errorKey, useText, type Key } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";
import { CommitInput } from "./CommitInput";
import { useSettings } from "./useSettings";

type Mode = "off" | "automatic" | "own";

export function EncryptionSection() {
  const { t } = useText();
  const { settings, data, save } = useSettings();
  const { tls } = settings;
  const active: Mode = !tls.enabled ? "off" : tls.automatic ? "automatic" : "own";
  /** Chosen, but something still has to be filled in before it can start. */
  const [preparing, setPreparing] = useState<Mode | null>(null);
  const busy = useApp((s) => s.certificateStep !== null);
  const mode = busy ? "automatic" : (preparing ?? active);

  const choose = (next: Mode) => {
    const ready = {
      off: true,
      automatic: data.certificate !== null,
      own: isComplete(tls),
    }[next];
    setPreparing(ready || next === active ? null : next);
    if (ready && next !== active)
      void save({ tls: { ...tls, enabled: next !== "off", automatic: next === "automatic" } });
  };

  return (
    <>
      <SettingRow title={t("encryption")} note={t("encryptionNote")}>
        <Select
          aria-label={t("encryption")}
          value={mode}
          disabled={busy}
          onChange={(e) => choose(e.target.value as Mode)}
        >
          <option value="off">{t("encryptionOff")}</option>
          <option value="automatic">{t("encryptionAutomatic")}</option>
          <option value="own">{t("encryptionOwn")}</option>
        </Select>
      </SettingRow>
      {mode === "automatic" &&
        (data.certificate && !busy ? <Certificate /> : <Setup onDone={() => setPreparing(null)} />)}
      {mode === "own" && <OwnCertificate onComplete={() => setPreparing(null)} />}
      <Status />
    </>
  );
}

function Status() {
  const { t } = useText();
  const { server } = useSettings().data;
  return (
    <p className={`pt-3 text-sm ${server.error ? "text-error" : "text-muted"}`}>
      {server.error
        ? t(errorKey(server.error))
        : t(server.encrypted ? "isEncrypted" : "notEncrypted")}
    </p>
  );
}

function Certificate() {
  const { t, language } = useText();
  const { certificate } = useSettings().data;
  const attempt = useApp((s) => s.attempt);
  const [working, setWorking] = useState(false);
  if (!certificate) return null;
  const run = async (action: Promise<void>) => {
    setWorking(true);
    await attempt(action);
    setWorking(false);
  };
  const date = new Date(certificate.expiresAt).toLocaleDateString(language, { dateStyle: "long" });
  return (
    <SettingRow
      title={certificate.name}
      note={
        certificate.problem ? (
          <span className="text-error">
            {t("certificateProblem", { date })} {t(errorKey(certificate.problem))}
          </span>
        ) : (
          t("certificateValid", { date })
        )
      }
    >
      {certificate.problem && (
        <Button disabled={working} onClick={() => void run(desktop.renewCertificate())}>
          {t("certificateRenew")}
        </Button>
      )}
      <Button
        variant="danger"
        disabled={working}
        onClick={() => void run(desktop.removeCertificate())}
      >
        {t("remove")}
      </Button>
    </SettingRow>
  );
}

const STEPS: Record<string, Key> = {
  name: "certificateStepName",
  proof: "certificateStepProof",
  issue: "certificateStepIssue",
};

function Setup({ onDone }: { onDone: () => void }) {
  const { t } = useText();
  const step = useApp((s) => s.certificateStep);
  const error = useApp((s) => s.certificateError);
  const setup = useApp((s) => s.setupCertificate);
  const [name, setName] = useState("");
  const [token, setToken] = useState("");
  const [agreed, setAgreed] = useState(false);
  const ready = name.trim() !== "" && token.trim() !== "" && agreed;
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (ready && !step && (await setup(name, token))) onDone();
  };
  const link = (url: string, label: Key) => (
    <button
      type="button"
      className="text-accent underline underline-offset-2"
      onClick={() => void desktop.openLink(url)}
    >
      {t(label)}
    </button>
  );
  return (
    <form onSubmit={(e) => void submit(e)} className="border-b border-line py-3" aria-busy={!!step}>
      <p className="text-sm">{t("certificateIntro")}</p>
      <ol className="mt-2 list-decimal space-y-1 pl-5 text-sm">
        <li>
          {t("certificateHowName")} {link("https://www.duckdns.org", "certificateOpenSite")}
        </li>
        <li>{t("certificateHowToken")}</li>
      </ol>
      <div className="mt-3 grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2 text-sm">
        <label htmlFor="certificate-name">{t("certificateName")}</label>
        <span className="flex min-w-0 items-center gap-1.5">
          <Input
            id="certificate-name"
            className="w-40"
            value={name}
            maxLength={80}
            autoCapitalize="off"
            spellCheck={false}
            disabled={!!step}
            onChange={(e) => setName(e.target.value)}
          />
          <span className="text-muted">.duckdns.org</span>
        </span>
        <label htmlFor="certificate-token">{t("certificateToken")}</label>
        <Input
          id="certificate-token"
          type="password"
          autoComplete="off"
          value={token}
          maxLength={80}
          disabled={!!step}
          onChange={(e) => setToken(e.target.value)}
        />
      </div>
      <label className="mt-3 flex items-start gap-2 text-sm">
        <input
          type="checkbox"
          className="mt-0.5 size-4 shrink-0 accent-accent"
          checked={agreed}
          disabled={!!step}
          onChange={(e) => setAgreed(e.target.checked)}
        />
        <span>{t("certificateAgree")}</span>
      </label>
      <p className="mt-1 pl-6 text-xs">
        {link("https://letsencrypt.org/repository/", "certificateTerms")}
      </p>
      <p className="mt-3 text-xs leading-4 text-muted">{t("certificatePublic")}</p>
      <div className="mt-3 flex items-center gap-3">
        <Button type="submit" variant="primary" disabled={!ready || !!step}>
          {t("certificateSetup")}
        </Button>
        <p role="status" className={`text-sm ${error ? "text-error" : "text-muted"}`}>
          {step ? t(STEPS[step] ?? "certificateStepName") : error && t(errorKey(error))}
        </p>
      </div>
    </form>
  );
}

type Tls = ReturnType<typeof useSettings>["settings"]["tls"];

const isComplete = (tls: Tls) => !!(tls.hostname && tls.certificate && tls.privateKey);

function OwnCertificate({ onComplete }: { onComplete: () => void }) {
  const { t } = useText();
  const { settings, save } = useSettings();
  const { tls } = settings;
  const change = async (part: Partial<Tls>) => {
    const next = { ...tls, ...part };
    const complete = isComplete(next);
    // Starts as soon as the last part is filled in.
    const active = tls.enabled && !tls.automatic;
    await save({ tls: complete || active ? { ...next, enabled: true, automatic: false } : next });
    if (complete) onComplete();
  };
  const pick = async (field: "certificate" | "privateKey") => {
    const file = await desktop.pickCertificate();
    if (file) await change({ [field]: file });
  };
  const fileName = (path: string) => path.split(/[\\/]/).pop() || t("notChosen");
  const files: ["certificate" | "privateKey", Key][] = [
    ["certificate", "tlsCert"],
    ["privateKey", "tlsKey"],
  ];
  return (
    <>
      <SettingRow title={t("tlsHost")} note={t("tlsNote")}>
        <CommitInput
          label={t("tlsHost")}
          value={tls.hostname}
          placeholder="glide.example.com"
          onCommit={(hostname) => change({ hostname })}
        />
      </SettingRow>
      {files.map(([field, label]) => (
        <SettingRow key={field} title={t(label)} note={fileName(tls[field])}>
          <Button onClick={() => void pick(field)}>{t("choose")}</Button>
        </SettingRow>
      ))}
    </>
  );
}
