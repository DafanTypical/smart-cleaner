import { invoke } from "@tauri-apps/api/core";
import en from "./locales/en.json";
import ru from "./locales/ru.json";

type Key = keyof typeof en;
const dictionaries = { en, ru } satisfies Record<string, Record<Key, string>>;
export let language: keyof typeof dictionaries = "en";
export function chooseLanguage(value: string) {
  language = value === "ru" ? "ru" : "en";
  document.documentElement.lang = language;
  localStorage.setItem("language", language);
}
export async function initializeLanguage() {
  const chosen = localStorage.getItem("language");
  if (chosen === "ru" || chosen === "en") {
    chooseLanguage(chosen);
    return;
  }
  const system = await invoke<string>("task", {
    op: "language",
    args: {},
  }).catch(() => "en");
  chooseLanguage(system);
}
export function t(key: Key) {
  return dictionaries[language][key];
}
export function errorText(value: unknown) {
  const raw = String(value);
  if (Object.hasOwn(en, raw)) return t(raw as Key);
  const old = (Object.keys(ru) as Key[]).find((k) => ru[k] === raw);
  if (old) return t(old);
  const code = raw.match(/(?:os error |0x8007)([a-f0-9]+)/i);
  if (code) {
    const n = parseInt(code[1], code[0].startsWith("0x") ? 16 : 10);
    return (
      t(
        (
          {
            2: "notFound",
            3: "notFound",
            5: "accessDenied",
            32: "locked",
            33: "locked",
            112: "diskFull",
          } as Record<number, Key>
        )[n] || "failed",
      ) +
      " (" +
      n +
      ")"
    );
  }
  return t("failed");
}
export function historyDetail(text: string) {
  if (!text) return "";
  const count = text.match(/^(?:skipped=|[^0-9]+:\s*)(\d+)$/);
  return count ? t("skipped") + " · " + count[1] : errorText(text);
}
