import { Copy, ExternalLink, X } from "lucide-react";
import { useState } from "react";
import { asLink, type TextMessage } from "../../../shared/types";
import { Button, IconButton } from "../../components/controls";
import { Dialog } from "../../components/Dialog";
import { useText } from "../../hooks/useText";
import { desktop } from "../../services/desktop";
import { useApp } from "../../stores/app";

/** Text that devices sent to this computer. */
export function ReceivedTexts() {
  const texts = useApp((s) => s.data?.texts ?? []);
  const received = texts
    .filter((x) => !x.fromDesktop)
    .slice(-3)
    .reverse();
  if (received.length === 0) return null;
  return (
    <ul className="flex shrink-0 flex-col gap-1.5 border-t border-line px-6 py-3">
      {received.map((message) => (
        <ReceivedText key={message.id} message={message} />
      ))}
    </ul>
  );
}

function ReceivedText({ message }: { message: TextMessage }) {
  const { t } = useText();
  const attempt = useApp((s) => s.attempt);
  const toast = useApp((s) => s.toast);
  const load = useApp((s) => s.load);
  const link = asLink(message.text);
  return (
    <li className="arrive flex items-center gap-2 text-sm">
      <span className="shrink-0 text-muted">{t("textFrom", { name: message.deviceName })}</span>
      <span className="selectable min-w-0 flex-1 truncate" title={message.text.slice(0, 1000)}>
        {message.text}
      </span>
      {link && (
        <IconButton label={t("openLink")} onClick={() => void attempt(desktop.openLink(link))}>
          <ExternalLink size={15} />
        </IconButton>
      )}
      <IconButton
        label={t("copy")}
        onClick={async () => {
          if (await attempt(desktop.copyText(message.text))) toast("copied");
        }}
      >
        <Copy size={15} />
      </IconButton>
      <IconButton
        label={t("dismiss")}
        onClick={async () => {
          await attempt(desktop.removeText(message.id));
          await load();
        }}
      >
        <X size={15} />
      </IconButton>
    </li>
  );
}

export function ComposeDialog() {
  const { t } = useText();
  const devices = useApp((s) => s.data?.devices ?? []);
  const deviceId = useApp((s) => s.composing);
  const draft = useApp((s) => s.draft);
  const compose = useApp((s) => s.compose);
  const attempt = useApp((s) => s.attempt);
  const toast = useApp((s) => s.toast);
  const [text, setText] = useState(draft);
  const device = devices.find((d) => d.id === deviceId);
  if (!device) return null;
  const submit = async () => {
    if (!text.trim() || !(await attempt(desktop.sendText(device.id, text)))) return;
    compose(null);
    toast("textSent", { name: device.name });
  };
  return (
    <Dialog title={t("sendTextTo", { name: device.name })} onClose={() => compose(null)}>
      <form
        className="flex flex-col gap-3 px-5 pb-5"
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <textarea
          data-autofocus
          rows={6}
          value={text}
          aria-label={t("text")}
          placeholder={t("textPlaceholder")}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && e.ctrlKey) void submit();
          }}
          className="selectable resize-none rounded-md border border-line bg-surface p-3"
        />
        <div className="flex justify-end gap-2">
          <Button onClick={() => compose(null)}>{t("cancel")}</Button>
          <Button type="submit" variant="primary" disabled={!text.trim()}>
            {t("send")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
