import en from "../locales/en.json";

type Strings = Record<string, string>;

const files = import.meta.glob<Strings>("../locales/*.json", { eager: true, import: "default" });
const dictionaries = Object.fromEntries(
  Object.entries(files).map(([path, strings]) => [path.slice(path.lastIndexOf("/") + 1, -".json".length), strings]),
);

/** Interface languages, by their own names. */
export const LOCALES: Record<string, string> = {
  en: "English",
  ru: "Русский",
  uk: "Українська",
  de: "Deutsch",
  fr: "Français",
  es: "Español",
  it: "Italiano",
  pt: "Português (Brasil)",
  pl: "Polski",
  cs: "Čeština",
  hu: "Magyar",
  tr: "Türkçe",
  ja: "日本語",
  zh: "简体中文",
};

function preferred(): string {
  const saved = localStorage.getItem("locale");
  const wanted = [saved, ...navigator.languages.map((language) => language.slice(0, 2))];
  return wanted.find((code) => code && code in LOCALES) ?? "en";
}

let current = $state(preferred());

export const locale = {
  get code() {
    return current;
  },
  set code(code: string) {
    current = code;
    localStorage.setItem("locale", code);
    document.documentElement.lang = code;
  },
};

document.documentElement.lang = current;

/** The text for `key` in the interface language; `{name}` is replaced by `params.name`. */
export function t(key: string, params: Record<string, string | number> = {}): string {
  const text = dictionaries[current]?.[key] ?? (en as Strings)[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (match, name: string) => {
    const value = params[name];
    return value === undefined ? match : typeof value === "number" ? formatNumber(value) : value;
  });
}

export function formatNumber(value: number): string {
  return value.toLocaleString(current);
}

export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = unit === 0 || value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toLocaleString(current, { maximumFractionDigits: digits })} ${units[unit]}`;
}
