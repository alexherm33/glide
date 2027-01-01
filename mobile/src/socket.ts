import type { Progress, TextMessage, Transfer } from "../../shared/types";

export type ServerEvent =
  | { type: "transfers"; transfers: Transfer[] }
  | { type: "transfersRemoved"; ids: string[] }
  | { type: "progress"; items: Progress[] }
  | { type: "control"; id: string; action: "pause" | "resume" | "retry" }
  | { type: "text"; message: TextMessage }
  | { type: "config" }
  | { type: "resync" };

interface Handlers {
  onEvent(event: ServerEvent): void;
  onOnline(online: boolean): void;
  onEnded(): void;
}

const ENDED = 4001;

/** Live connection that restores itself after Wi-Fi loss or a locked screen. */
export class LiveSocket {
  private socket: WebSocket | null = null;
  private timer: number | undefined;
  private attempts = 0;
  private stopped = false;

  constructor(private readonly handlers: Handlers) {
    document.addEventListener("visibilitychange", this.wake);
    window.addEventListener("online", this.wake);
    window.addEventListener("pageshow", this.wake);
    this.connect();
  }

  stop(): void {
    this.stopped = true;
    clearTimeout(this.timer);
    document.removeEventListener("visibilitychange", this.wake);
    window.removeEventListener("online", this.wake);
    window.removeEventListener("pageshow", this.wake);
    this.socket?.close();
  }

  private readonly wake = () => {
    if (document.visibilityState === "visible" && !this.socket && !this.stopped) {
      this.attempts = 0;
      this.connect();
    }
  };

  private connect(): void {
    clearTimeout(this.timer);
    const socket = new WebSocket(`${location.origin.replace(/^http/, "ws")}/api/ws`);
    this.socket = socket;
    socket.onopen = () => {
      this.attempts = 0;
      this.handlers.onOnline(true);
    };
    socket.onmessage = (message: MessageEvent<string>) => {
      this.handlers.onEvent(JSON.parse(message.data) as ServerEvent);
    };
    socket.onclose = (event) => {
      if (this.socket === socket) this.socket = null;
      if (this.stopped) return;
      if (event.code === ENDED) {
        this.stop();
        this.handlers.onEnded();
        return;
      }
      this.handlers.onOnline(false);
      const delay = Math.min(8000, 500 * 2 ** this.attempts++);
      this.timer = window.setTimeout(() => this.connect(), delay);
    };
  }
}
