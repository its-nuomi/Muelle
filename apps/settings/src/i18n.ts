import type { Language } from "./config";
import en from "./i18n/en.json";
import es from "./i18n/es.json";
import fr from "./i18n/fr.json";
import de from "./i18n/de.json";
import zh from "./i18n/zh.json";
import zhTw from "./i18n/zh-TW.json";
import hi from "./i18n/hi.json";
import ar from "./i18n/ar.json";
import bn from "./i18n/bn.json";
import pt from "./i18n/pt.json";
import ru from "./i18n/ru.json";
import ko from "./i18n/ko.json";
import fa from "./i18n/fa.json";
import tr from "./i18n/tr.json";

export type Texts = typeof en;
export type ResolvedLanguage = Exclude<Language, "auto">;
const TEXTS: Record<ResolvedLanguage, Texts> = {
  en,
  es,
  fr,
  de,
  zh,
  "zh-TW": zhTw,
  hi,
  ar,
  bn,
  pt,
  ru,
  ko,
  fa,
  tr,
};

/** Autonyms keep the language picker usable after an accidental selection. */
export const LANGUAGE_OPTIONS: readonly {
  value: ResolvedLanguage;
  label: string;
}[] = [
  { value: "en", label: "English" },
  { value: "es", label: "Español" },
  { value: "fr", label: "Français" },
  { value: "de", label: "Deutsch" },
  { value: "zh", label: "简体中文" },
  { value: "zh-TW", label: "繁體中文" },
  { value: "hi", label: "हिन्दी" },
  { value: "ar", label: "العربية" },
  { value: "bn", label: "বাংলা" },
  { value: "pt", label: "Português" },
  { value: "ru", label: "Русский" },
  { value: "ko", label: "한국어" },
  { value: "fa", label: "فارسی" },
  { value: "tr", label: "Türkçe" },
];

export function resolveLanguage(
  language: Language,
  systemLanguage: string,
): ResolvedLanguage {
  if (language !== "auto") return language;
  const normalized = systemLanguage.toLowerCase().replace("_", "-");
  if (normalized.startsWith("zh-tw") || normalized.startsWith("zh-hant") || normalized.startsWith("zh-hk") || normalized.startsWith("zh-mo")) {
    return "zh-TW";
  }
  const primary = normalized.split("-")[0];
  return Object.hasOwn(TEXTS, primary) ? primary as ResolvedLanguage : "en";
}

export function textsFor(language: ResolvedLanguage): Texts {
  return TEXTS[language];
}
