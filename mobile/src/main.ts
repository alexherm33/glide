import { applyProgress, mergeTransfers } from "../../shared/types";
import { ApiError, api, type Session } from "./api";
import { byId, setText } from "./dom";
import { Home, type HomeState } from "./home";
import { type Key, errorText, language, t } from "./i18n";
import { approvalScreen, codeForm, messageScreen, previewDialog } from "./screens";
import { LiveSocket, type ServerEvent } from "./socket";
import { Uploader } from "./uploader";

const app = byId("app");
const announce = (text: string) => setText(byId("announcer"), text);
const show = (element: HTMLElement) => app.replaceChildren(element);

function showMessage(title: Key, body?: Key): void {
  const screen = messageScreen(title, body);
  if (title !== "connecting" && title !== "tooMany") {
    screen.append(codeForm((code) => void connectWithCode(code)));
  }
  show(screen);
  announce(t(title));
}

async function start(): Promise<void> {
  document.documentElement.lang = language;
  showMessage("connecting");
  const token = location.hash.slice(1);
  // Keeps the single-use token out of the history and out of shared links.
  if (token) history.replaceState(null, "", "/");

  const session = (await openSession()) ?? (token ? await pair(token) : null);
  if (session) run(session);
  else if (!token) showMessage("scanTitle", "scanBody");
}

async function connectWithCode(code: string): Promise<void> {
  const session = await pair(code, true);
  if (session) run(session);
}

/** Continues after a refresh, or as a remembered device. */
async function openSession(): Promise<Session | null> {
  try {
    return await api.session();
  } catch {
    try {
      await api.resume();
      return await api.session();
    } catch {
      return null;
    }
  }
}

/** Returns null after showing why it did not work. */
async function pair(token: string, typed = false): Promise<Session | null> {
  try {
    const request = await api.pair(token);
    show(approvalScreen(request.computer, request.code));
    announce(t("approveTitle", { computer: request.computer }));
    while (Date.now() < request.expiresAt + 60_000) {
      try {
        const state = await api.pollPairing(request.id, request.secret);
        if (state === "approved") return await api.session();
        if (state === "denied") {
          showMessage("denied", "deniedBody");
          return null;
        }
      } catch (error) {
        if (error instanceof ApiError) break;
        // Wi-Fi hiccup, or the phone was locked for a moment.
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }
    }
    showMessage("linkUsed", "linkUsedBody");
  } catch (error) {
    if (error instanceof ApiError && error.code === "rate-limited") {
      showMessage("tooMany", "tooManyBody");
    } else if (typed) {
      notify(t("codeWrong"));
    } else {
      showMessage("linkUsed", "linkUsedBody");
    }
  }
  return null;
}

function run(session: Session): void {
  const state: HomeState & { failed: Map<string, string> } = {
    computer: session.computer,
    online: true,
    encrypted: session.encrypted,
    transfers: session.transfers,
    texts: session.texts,
    failed: new Map(),
  };

  const uploader = new Uploader({
    onUnreadable(id) {
      state.failed.set(id, "read");
      void api.act(id, "cancel").catch(() => undefined);
      render();
    },
    onError: (code) => notify(errorText(code)),
    onSessionEnded: () => void refresh(),
  });
  uploader.maxConcurrent = session.maxConcurrent;

  const act = (id: string, action: "cancel" | "pause" | "resume" | "retry") =>
    api.act(id, action).catch(() => notify(errorText("interrupted")));

  const home = new Home({
    canContinue: (id) => uploader.has(id),
    cancel(id) {
      uploader.forget(id);
      void act(id, "cancel");
    },
    pause: (id) => void act(id, "pause"),
    resume: (id) => void act(id, "resume"),
    retry: (id) => void act(id, "retry"),
    preview: (transfer) => {
      const url = `/api/files/${transfer.id}/view`;
      if (/\.txt$/i.test(transfer.name)) window.open(url, "_blank", "noopener");
      else previewDialog(transfer.name, url);
    },
    sendFiles: (files) => void uploader.add(files),
    async sendText(text) {
      try {
        await api.text(text);
        announce(t("state_sent"));
        return true;
      } catch {
        notify(errorText("interrupted"));
        return false;
      }
    },
    async downloadAll(ids) {
      try {
        location.assign(await api.bundle(ids));
      } catch {
        notify(errorText("interrupted"));
      }
    },
    clearFinished: () => void api.clearFinished().catch(() => undefined),
    async disconnect() {
      await api.leave().catch(() => undefined);
      end();
    },
  });

  let frame = 0;
  function render(): void {
    // Several events in one frame cause one update.
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      const transfers = state.transfers.map((x) => {
        const error = state.failed.get(x.id);
        return error ? { ...x, state: "failed" as const, error } : x;
      });
      home.update({ ...state, transfers });
    });
  }

  async function refresh(): Promise<void> {
    try {
      const next = await openSession();
      if (!next) {
        // Without a network there is no answer at all; only a refusal ends it.
        if (await refused()) end();
        return;
      }
      Object.assign(state, {
        computer: next.computer,
        transfers: next.transfers,
        texts: next.texts,
        encrypted: next.encrypted,
      });
      uploader.maxConcurrent = next.maxConcurrent;
      for (const transfer of next.transfers) {
        if (["queued", "interrupted", "active"].includes(transfer.state))
          uploader.enqueue(transfer.id);
      }
      render();
    } catch {
      // The socket tries again.
    }
  }

  function onEvent(event: ServerEvent): void {
    switch (event.type) {
      case "transfers": {
        for (const transfer of event.transfers) {
          // For example after the computer chose a folder.
          if (transfer.state === "queued") uploader.enqueue(transfer.id);
          if (transfer.state === "cancelled") uploader.forget(transfer.id);
          if (transfer.state === "completed") announce(`${transfer.name}: ${t("state_completed")}`);
          if (transfer.state === "ready") {
            announce(`${t("fromComputer", { computer: state.computer })}: ${transfer.name}`);
          }
        }
        state.transfers = mergeTransfers(state.transfers, event.transfers);
        break;
      }
      case "transfersRemoved":
        state.transfers = state.transfers.filter((x) => !event.ids.includes(x.id));
        break;
      case "progress":
        state.transfers = applyProgress(state.transfers, event.items);
        break;
      case "control":
        if (event.action === "pause") uploader.pause(event.id);
        else uploader.enqueue(event.id);
        break;
      case "text":
        state.texts = [...state.texts, event.message];
        if (event.message.fromDesktop) announce(event.message.text.slice(0, 200));
        break;
      default:
        void refresh();
    }
    render();
  }

  const socket = new LiveSocket({
    onEvent,
    onOnline(online) {
      state.online = online;
      render();
    },
    onEnded: () => end(),
  });

  function end(): void {
    socket.stop();
    window.removeEventListener("beforeunload", warn);
    showMessage("ended", "endedBody");
  }

  function warn(event: BeforeUnloadEvent): void {
    if (uploader.active) event.preventDefault();
  }
  window.addEventListener("beforeunload", warn);

  show(home.element);
  home.update(state);
}

async function refused(): Promise<boolean> {
  try {
    await api.session();
    return false;
  } catch (error) {
    return error instanceof ApiError && error.status === 401;
  }
}

let toastTimer: number | undefined;
function notify(text: string): void {
  document.querySelector(".toast")?.remove();
  const toast = document.createElement("div");
  toast.className = "toast";
  toast.textContent = text;
  document.body.append(toast);
  announce(text);
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.remove(), 5000);
}

// Scanning a new code while the page is open only changes the fragment.
window.addEventListener("hashchange", () => location.reload());

void start();
