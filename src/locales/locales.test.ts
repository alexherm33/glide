import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import mobileEn from "../../mobile/src/locales/en.json";
import mobileNl from "../../mobile/src/locales/nl.json";
import en from "./en.json";
import nl from "./nl.json";

const placeholders = (text: string) => [...text.matchAll(/\{\w+\}/g)].map(String).sort();

describe.each([
  ["desktop", en, nl],
  ["mobile", mobileEn, mobileNl],
])("%s translations", (_, source: Record<string, string>, dutch: Record<string, string>) => {
  it("has the same keys and values in both languages", () => {
    expect(Object.keys(dutch).sort()).toEqual(Object.keys(source).sort());
    for (const key of Object.keys(source)) {
      expect(placeholders(dutch[key] ?? ""), key).toEqual(placeholders(source[key] ?? ""));
    }
  });
});

it("explains every result of the connection check", () => {
  const source =
    readFileSync("core/src/network/diagnostics.rs", "utf8").split("#[cfg(test)]")[0] ?? "";
  const results = [...source.matchAll(/check\(\s*"([a-z]+)",\s*"([a-z-]+)"/g)];
  expect(results.length).toBeGreaterThan(12);
  for (const [, id, result] of results) expect(en).toHaveProperty([`diag_${id}_${result}`]);
});

it("keeps the old name out of the product", () => {
  const files = ["src", "mobile/src", "core/src", "src-tauri/src"].flatMap((dir) =>
    readdirSync(dir, { recursive: true, encoding: "utf8" })
      .filter((f) => /\.(ts|tsx|rs|json)$/.test(f) && !f.includes("locales.test"))
      .map((f) => join(dir, f)),
  );
  // What may remain: Rust's `Drop` trait and "Drop files here".
  const old = files.filter((f) => /\bDrop\b(?! (for|files)\b)/.test(readFileSync(f, "utf8")));
  expect(old).toEqual([]);
});
