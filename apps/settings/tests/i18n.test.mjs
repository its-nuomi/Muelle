import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import test from "node:test";
import { transformWithEsbuild } from "vite";

const filename = fileURLToPath(new URL("../src/i18n.ts", import.meta.url));
const { code } = await transformWithEsbuild(readFileSync(filename, "utf8"), filename, { format: "cjs" });
const module = { exports: {} };
new Function("require", "module", "exports", code)(createRequire(filename), module, module.exports);
const { resolveLanguage, textsFor } = module.exports;

test("automatic language resolves supported Windows regional locales and falls back safely", () => {
  for (const [tag, expected] of [
    ["es-PE", "es"], ["en-GB", "en"], ["fr-CA", "fr"], ["zh-Hans-CN", "zh"],
    ["hi-IN", "hi"], ["ar-SA", "ar"], ["ar-EG", "ar"], ["bn-BD", "bn"], ["fa-IR", "fa"], ["tr-TR", "tr"],
    ["bn-IN", "bn"], ["pt-BR", "pt"], ["pt-PT", "pt"], ["PT_br", "pt"],
    ["de-DE", "de"], ["de-AT", "de"], ["de-CH", "de"], ["DE_de", "de"], ["ja-JP", "en"], ["ru-RU", "ru"], ["ko-KR", "ko"], ["constructor", "en"], ["", "en"],
  ]) assert.equal(resolveLanguage("auto", tag), expected, tag);
});

test("an explicit language always wins over Windows without losing the choice", () => {
  for (const language of ["en", "es", "fr", "de", "zh", "hi", "ar", "bn", "pt", "ru", "ko", "fa", "tr"]) {
    assert.equal(resolveLanguage(language, "de-DE"), language);
    assert.ok(textsFor(language).language);
  }
});

test("every language offered in Settings is understood by the shared config and the Dock", () => {
  // A language missing from the Rust enum is read back as "auto" (serde
  // fallback), so the choice would silently not stick.
  const { LANGUAGE_OPTIONS } = module.exports;
  const root = fileURLToPath(new URL("../../../", import.meta.url));
  const config = readFileSync(`${root}crates/muelle-config/src/config.rs`, "utf8");
  const variants = config.match(/pub enum Language \{([\s\S]*?)\n\}/)?.[1] ?? "";
  for (const { value } of LANGUAGE_OPTIONS) {
    if (value === "auto") continue;
    const variant = value.split("-").map((part) => part[0] + part.slice(1).toLowerCase()).join("").replace(/^./, (first) => first.toUpperCase());
    assert.match(variants, new RegExp(String.raw`^\s*${variant},`, "m"), `muelle-config Language::${variant}`);
    assert.ok(
      readFileSync(`${root}apps/dock/src/strings.rs`, "utf8").includes(`mod ${value.replace("-", "_").toLowerCase()};`),
      `apps/dock/src/strings/${value}.rs`,
    );
  }
});
