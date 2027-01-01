import { createTranslator, detectLanguage } from "../../shared/i18n";
import en from "./locales/en.json";
import nl from "./locales/nl.json";

export type Key = keyof typeof en;

export const language = detectLanguage();
export const t = createTranslator<Key>({ en, nl }, language);

export function errorText(code: string | null): string {
  const key = `error_${code ?? "other"}` as Key;
  return key in en ? t(key) : t("error_other");
}
