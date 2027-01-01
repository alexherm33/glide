/** Small typed translation helper. Works offline and adds no dependency. */

export type Language = "en" | "nl";
type Values = Record<string, string | number>;

export function detectLanguage(): Language {
  return navigator.language.toLowerCase().startsWith("nl") ? "nl" : "en";
}

/**
 * `{name}` is replaced by a value. A key with `_one` is used when `count` is 1.
 * English is the source: its keys define what can be translated.
 */
export function createTranslator<K extends string>(
  catalogs: Record<Language, Record<K, string>>,
  language: Language,
) {
  const catalog = catalogs[language];
  return (key: K, values?: Values): string => {
    const singular = `${key}_one` as K;
    const text =
      values?.count === 1 && singular in catalog ? catalog[singular] : (catalog[key] ?? key);
    if (!values) return text;
    return text.replace(/\{(\w+)\}/g, (match, name: string) => String(values[name] ?? match));
  };
}
