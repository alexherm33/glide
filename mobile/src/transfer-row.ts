import { fileKind, formatDuration, formatSize, formatSpeed, percent } from "../../shared/format";
import { type Transfer } from "../../shared/types";
import { h, setText, syncChildren } from "./dom";
import { type Key, errorText, language, t } from "./i18n";
import { type IconName, icon } from "./icons";

export interface RowActions {
  canContinue(id: string): boolean;
  cancel(id: string): void;
  pause(id: string): void;
  resume(id: string): void;
  retry(id: string): void;
  preview(transfer: Transfer): void;
}

const VIEWABLE =
  /\.(jpe?g|png|gif|webp|heic|heif|bmp|avif|mp4|mov|m4v|webm|mp3|m4a|wav|ogg|aac|flac|txt)$/i;
const THUMBNAIL = /\.(jpe?g|png|gif|webp|bmp|heic|heif)$/i;

/** One file. Kept between updates, so buttons stay put while progress moves. */
export class TransferRow {
  readonly element: HTMLElement;
  private readonly status = h("span", { class: "row-status" });
  private readonly bar = h("div", { class: "track-fill" });
  private readonly track = h("div", { class: "track", role: "progressbar" }, this.bar);
  private readonly actions = h("div", { class: "row-actions" });
  private shown = "";
  private transfer: Transfer;

  constructor(
    transfer: Transfer,
    private readonly handlers: RowActions,
  ) {
    this.transfer = transfer;
    const name = h("span", { class: "row-name" }, transfer.name);
    const text = h("div", { class: "row-text" }, name, this.status);
    this.element = h("li", { class: "row" }, this.picture(), text, this.actions, this.track);
    this.track.setAttribute("aria-label", transfer.name);
    this.update(transfer);
  }

  update(transfer: Transfer): void {
    this.transfer = transfer;
    setText(this.status, this.describe());
    this.element.dataset.state = transfer.state;
    const moving = ["active", "paused", "interrupted", "verifying"].includes(transfer.state);
    this.track.hidden = !moving;
    const value = percent(transfer.done, transfer.size);
    this.bar.style.setProperty("--done", String(value / 100));
    this.track.setAttribute("aria-valuenow", String(value));

    // Buttons only change with the state, not with every progress update.
    const shown = `${transfer.state}:${this.handlers.canContinue(transfer.id)}`;
    if (shown !== this.shown) {
      this.shown = shown;
      syncChildren(this.actions, this.buttons());
    }
  }

  private picture(): HTMLElement {
    const { id, name, direction } = this.transfer;
    const symbol = h("div", { class: "row-icon" }, icon(fileKind(name)));
    if (direction === "send" && THUMBNAIL.test(name)) {
      const image = h("img", { alt: "", loading: "lazy", src: `/api/files/${id}/thumbnail` });
      image.addEventListener("load", () => symbol.replaceChildren(image));
      // Not in the page yet, so a lazy image would never start loading.
      image.loading = "eager";
    }
    return symbol;
  }

  private describe(): string {
    const { state, size, done, speed, eta, error, verified, id, direction } = this.transfer;
    const total = formatSize(size, language);
    if (state === "active") {
      const parts = [`${percent(done, size)}%`];
      if (speed > 0) parts.push(formatSpeed(speed, language));
      if (eta !== null) parts.push(t("left", { time: formatDuration(eta, language) }));
      return parts.join(" · ");
    }
    if (state === "failed") return errorText(error);
    if (state === "interrupted") {
      const lost = direction === "receive" && !this.handlers.canContinue(id);
      return lost ? t("reselect") : `${t("state_interrupted")} · ${percent(done, size)}%`;
    }
    if (state === "ready") return total;
    const key = state === "completed" && verified ? "state_verified" : `state_${state}`;
    return `${t(key as Key)} · ${total}`;
  }

  private buttons(): HTMLElement[] {
    const { id, state, direction, name } = this.transfer;
    const button = (label: Key, symbol: IconName, action: () => void) =>
      h(
        "button",
        {
          type: "button",
          class: "icon-button",
          "aria-label": `${t(label)}: ${name}`,
          onClick: action,
        },
        icon(symbol),
      );
    if (direction === "send") {
      if (state === "cancelled") return [];
      const list: HTMLElement[] = [];
      if (VIEWABLE.test(name)) {
        list.push(button("open", "external", () => this.handlers.preview(this.transfer)));
      }
      const again = state === "sent" || state === "failed" || state === "interrupted";
      if (state !== "active") {
        list.push(
          h(
            "a",
            {
              class: again ? "icon-button" : "icon-button primary",
              href: `/api/files/${id}`,
              download: name,
              "aria-label": `${t(again ? "downloadAgain" : "download")}: ${name}`,
            },
            icon("download"),
          ),
        );
      }
      return list;
    }
    const cancel = button("cancel", "close", () => this.handlers.cancel(id));
    const known = this.handlers.canContinue(id);
    switch (state) {
      case "active":
      case "queued":
        return [button("pause", "pause", () => this.handlers.pause(id)), cancel];
      case "paused":
        return known
          ? [button("resume", "resume", () => this.handlers.resume(id)), cancel]
          : [cancel];
      case "interrupted":
      case "failed":
        return known ? [button("retry", "retry", () => this.handlers.retry(id)), cancel] : [cancel];
      case "waiting":
        return [cancel];
      default:
        return [];
    }
  }
}
