import { asLink, isFinished, type TextMessage, type Transfer } from "../../shared/types";
import { copyText } from "./clipboard";
import { h, setText, syncChildren } from "./dom";
import { language, t } from "./i18n";
import { type IconName, icon } from "./icons";
import { TransferRow, type RowActions } from "./transfer-row";

export interface HomeActions extends RowActions {
  sendFiles(files: File[]): void;
  sendText(text: string): Promise<boolean>;
  downloadAll(ids: string[]): void;
  clearFinished(): void;
  disconnect(): void;
}

export interface HomeState {
  computer: string;
  online: boolean;
  encrypted: boolean;
  transfers: Transfer[];
  texts: TextMessage[];
}

/** The page for a connected device. Built once and then updated in place. */
export class Home {
  readonly element: HTMLElement;
  private readonly computer = h("h1", { class: "computer" });
  private readonly status = h("p", { class: "status" });
  private readonly incomingTitle = h("h2");
  private readonly outgoingTitle = h("h2");
  private readonly incoming = h("ul", { class: "list" });
  private readonly outgoing = h("ul", { class: "list" });
  private readonly messages = h("ul", { class: "messages" });
  private readonly empty = h("p", { class: "empty" });
  private readonly zip = h("button", { type: "button", class: "button wide", hidden: true });
  private readonly photoHint = h("p", { class: "hint", hidden: true }, t("savePhotoHint"));
  private readonly clear: HTMLElement;
  private readonly outgoingSection: HTMLElement;
  private readonly security = h("p", { class: "security" });
  private readonly composer: HTMLFormElement;
  private readonly rows = new Map<string, TransferRow>();
  private readonly bubbles = new Map<string, HTMLElement>();
  private ready: string[] = [];

  constructor(private readonly actions: HomeActions) {
    this.composer = this.buildComposer();
    this.clear = h(
      "button",
      { type: "button", class: "link", onClick: () => actions.clearFinished() },
      t("clear"),
    );
    this.zip.addEventListener("click", () => actions.downloadAll(this.ready));
    this.outgoingSection = h(
      "section",
      { hidden: true },
      h("div", { class: "section-head" }, this.outgoingTitle, this.clear),
      this.outgoing,
    );
    this.element = h(
      "main",
      { class: "home" },
      h(
        "header",
        { class: "top" },
        h("img", { class: "logo", src: "/icon.svg", alt: "Glide", width: 36, height: 36 }),
        h("div", { class: "top-text" }, this.computer, this.status),
        h(
          "button",
          {
            type: "button",
            class: "icon-button",
            "aria-label": t("disconnect"),
            title: t("disconnect"),
            onClick: () => actions.disconnect(),
          },
          icon("disconnect"),
        ),
      ),
      h("section", { class: "send" }, this.buildPicker(), this.composer),
      this.outgoingSection,
      h(
        "section",
        {},
        h("div", { class: "section-head" }, this.incomingTitle),
        this.empty,
        this.messages,
        this.incoming,
        this.zip,
        this.photoHint,
      ),
      this.security,
    );
  }

  update(state: HomeState): void {
    setText(this.computer, state.computer);
    setText(this.status, t(state.online ? "connected" : "reconnecting"));
    this.status.dataset.online = String(state.online);
    setText(this.incomingTitle, t("fromComputer", { computer: state.computer }));
    setText(this.outgoingTitle, t("toComputer", { computer: state.computer }));
    setText(this.security, t(state.encrypted ? "encrypted" : "notEncrypted"));
    setText(this.empty, t("nothingFromComputer"));

    const outgoing = state.transfers.filter((x) => x.direction === "receive");
    const incoming = state.transfers.filter(
      (x) => x.direction === "send" && x.state !== "cancelled",
    );
    const known = new Set(state.transfers.map((x) => x.id));
    for (const id of this.rows.keys()) if (!known.has(id)) this.rows.delete(id);
    syncChildren(
      this.outgoing,
      outgoing.map((x) => this.row(x)),
    );
    syncChildren(
      this.incoming,
      incoming.map((x) => this.row(x)),
    );
    const received = state.texts.filter((x) => x.fromDesktop).reverse();
    syncChildren(
      this.messages,
      received.map((x) => this.bubble(x)),
    );

    this.outgoingSection.hidden = outgoing.length === 0;
    this.clear.hidden = !outgoing.some((x) => isFinished(x.state));
    this.empty.hidden = incoming.length + received.length > 0;
    this.ready = incoming.filter((x) => x.state === "ready").map((x) => x.id);
    this.zip.hidden = this.ready.length < 2;
    setText(this.zip, t("downloadAll", { count: this.ready.length }));
    const ios = /iPhone|iPad|Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1;
    this.photoHint.hidden = !ios || !incoming.some((x) => /\.(jpe?g|png|heic|webp)$/i.test(x.name));
  }

  private row(transfer: Transfer): HTMLElement {
    let row = this.rows.get(transfer.id);
    if (row) {
      row.update(transfer);
    } else {
      row = new TransferRow(transfer, this.actions);
      this.rows.set(transfer.id, row);
    }
    return row.element;
  }

  private bubble(message: TextMessage): HTMLElement {
    const existing = this.bubbles.get(message.id);
    if (existing) return existing;
    const link = asLink(message.text);
    const label = h("span", {}, t("copy"));
    const text = h("p", { class: "message-text" }, message.text);
    const copy = h(
      "button",
      {
        type: "button",
        class: "button",
        onClick: async () => {
          setText(label, t((await copyText(message.text)) ? "copied" : "copyFailed"));
          setTimeout(() => setText(label, t("copy")), 2000);
        },
      },
      icon("copy", 18),
      label,
    );
    const open =
      link &&
      h(
        "a",
        { class: "button", href: link, target: "_blank", rel: "noopener noreferrer" },
        icon("external", 18),
        t("openLink"),
      );
    const element = h(
      "li",
      { class: "message", lang: language },
      text,
      h("div", { class: "message-actions" }, copy, open),
    );
    this.bubbles.set(message.id, element);
    return element;
  }

  private buildPicker(): HTMLElement {
    const pick = (props: Record<string, unknown>) => {
      const input = h("input", { type: "file", class: "visually-hidden", tabindex: -1, ...props });
      input.addEventListener("change", () => {
        const files = [...(input.files ?? [])];
        input.value = "";
        if (files.length > 0) this.actions.sendFiles(files);
      });
      return input;
    };
    const any = pick({ multiple: true, "aria-label": t("sendFiles"), id: "pick-files" });
    const photos = pick({ multiple: true, accept: "image/*,video/*", "aria-label": t("photos") });
    const camera = pick({ accept: "image/*", capture: "environment", "aria-label": t("camera") });
    const folder = pick({ webkitdirectory: true, "aria-label": t("folder") });
    const small = (name: IconName, label: string, onClick: () => void) =>
      h(
        "button",
        { type: "button", class: "choice", onClick },
        icon(name, 22),
        h("span", {}, label),
      );

    const touch = navigator.maxTouchPoints > 0;
    return h(
      "div",
      {},
      h(
        "button",
        { type: "button", class: "send-button", onClick: () => any.click() },
        icon("upload", 26),
        h("span", { class: "send-label" }, t("sendFiles")),
        h("span", { class: "send-hint" }, t("sendFilesHint")),
      ),
      h(
        "div",
        { class: "choices" },
        small("photos", t("photos"), () => photos.click()),
        touch && small("camera", t("camera"), () => camera.click()),
        "webkitdirectory" in folder && small("folder", t("folder"), () => folder.click()),
        small("text", t("sendText"), () => {
          this.composer.hidden = !this.composer.hidden;
          if (!this.composer.hidden) this.composer.querySelector("textarea")?.focus();
        }),
      ),
      any,
      photos,
      camera,
      folder,
    );
  }

  private buildComposer(): HTMLFormElement {
    const field = h("textarea", {
      rows: 3,
      placeholder: t("textPlaceholder"),
      "aria-label": t("textPlaceholder"),
    });
    const send = h("button", { type: "submit", class: "button primary" }, t("send"));
    const form = h("form", { class: "composer", hidden: true }, field, send);
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      if (!field.value.trim()) return;
      send.disabled = true;
      if (await this.actions.sendText(field.value)) {
        field.value = "";
        form.hidden = true;
      }
      send.disabled = false;
    });
    return form;
  }
}
