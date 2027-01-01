import { h } from "./dom";
import { type Key, t } from "./i18n";

const logo = () =>
  h("img", { class: "screen-logo", src: "/icon.svg", alt: "Glide", width: 56, height: 56 });

export function messageScreen(title: Key, body?: Key): HTMLElement {
  return h("main", { class: "screen" }, logo(), h("h1", {}, t(title)), body && h("p", {}, t(body)));
}

/** For computers and phones that cannot scan. */
export function codeForm(connect: (code: string) => void): HTMLElement {
  const input = h("input", {
    id: "code",
    type: "text",
    autocomplete: "off",
    autocapitalize: "characters",
    spellcheck: "false",
    maxlength: 12,
    placeholder: "XXXX-XXXX",
  });
  const form = h(
    "form",
    { class: "code-form" },
    h("label", { for: "code" }, t("codeLabel")),
    h(
      "div",
      { class: "code-entry" },
      input,
      h("button", { type: "submit", class: "button primary" }, t("codeButton")),
    ),
  );
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (input.value.trim()) connect(input.value.trim());
  });
  return form;
}

export function approvalScreen(computer: string, code: string): HTMLElement {
  return h(
    "main",
    { class: "screen" },
    logo(),
    h("h1", {}, t("approveTitle", { computer })),
    h("p", { class: "code", "aria-label": code.split("").join(" ") }, code),
    h("p", {}, t("approveBody")),
  );
}

/** Shows a file inside the page, without leaving it. */
export function previewDialog(name: string, url: string): void {
  const kind = /\.(mp4|mov|m4v|webm)$/i.test(name)
    ? h("video", { src: url, controls: true, playsinline: true, autoplay: true })
    : /\.(mp3|m4a|wav|ogg|aac|flac)$/i.test(name)
      ? h("audio", { src: url, controls: true })
      : h("img", { src: url, alt: name });
  const dialog = h("dialog", { class: "preview", "aria-label": name });
  dialog.append(
    h(
      "div",
      { class: "preview-bar" },
      h("span", {}, name),
      h("button", { type: "button", class: "button", onClick: () => dialog.close() }, t("close")),
    ),
    kind,
  );
  dialog.addEventListener("close", () => dialog.remove());
  document.body.append(dialog);
  dialog.showModal();
}
