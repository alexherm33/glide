import { useMemo } from "react";
import { createTranslator, detectLanguage, type Language } from "../../shared/i18n";
import en from "../locales/en.json";
import nl from "../locales/nl.json";
import { useApp } from "../stores/app";

export type Key = keyof typeof en;
export type Translate = (key: Key, values?: Record<string, string | number>) => string;

export function useText(): { t: Translate; language: Language } {
  const setting = useApp((s) => s.data?.settings.language ?? "system");
  const language = setting === "system" ? detectLanguage() : setting;
  const t = useMemo(() => createTranslator<Key>({ en, nl }, language), [language]);
  return { t, language };
}

export function errorKey(code: string | null): Key {
  const key = `error_${code ?? "other"}`;
  return key in en ? (key as Key) : "error_other";
}
