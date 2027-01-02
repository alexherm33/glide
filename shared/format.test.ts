import { describe, expect, it } from "vitest";
import { fileKind, formatDuration, formatSize, formatSpeed, percent } from "./format";
import { createTranslator } from "./i18n";
import { applyProgress, asLink, mergeTransfers, type Transfer } from "./types";

const transfer = (id: string, change: Partial<Transfer> = {}): Transfer => ({
  id,
  direction: "receive",
  deviceId: "d",
  deviceName: "iPhone",
  name: "a.jpg",
  folder: "",
  size: 100,
  done: 0,
  state: "active",
  speed: 0,
  eta: null,
  error: null,
  verified: false,
  quiet: false,
  createdAt: 0,
  finishedAt: null,
  ...change,
});

describe("format", () => {
  it("writes sizes the way each language does", () => {
    expect(formatSize(0, "en")).toBe("0 B");
    expect(formatSize(999_600, "en")).toBe("1 MB");
    expect(formatSize(1_550_000, "nl")).toBe("1,6 MB");
    expect(formatSize(5_300_000_000, "en")).toBe("5.3 GB");
    expect(formatSpeed(48_250_000, "nl")).toBe("48,3 MB/s");
  });
  it("writes durations", () => {
    expect(formatDuration(0.2, "en")).toBe("1 s");
    expect(formatDuration(150, "en")).toBe("3 min");
    expect(formatDuration(3900, "nl")).toBe("1:05 u");
  });
  it("only says 100% when everything is there", () => {
    expect(percent(999, 1000)).toBe(99);
    expect(percent(0, 0)).toBe(100);
  });
  it("recognises kinds", () => {
    expect(fileKind("IMG_1.HEIC")).toBe("image");
    expect(fileKind("Makefile")).toBe("file");
  });
});

describe("transfers", () => {
  it("replaces known items in place and puts new ones first", () => {
    const list = mergeTransfers(
      [transfer("a"), transfer("b")],
      [transfer("c"), transfer("b", { done: 9 })],
    );
    expect(list.map((t) => `${t.id}${t.done}`)).toEqual(["c0", "a0", "b9"]);
  });
  it("ignores late progress for finished items", () => {
    const list = applyProgress(
      [transfer("a", { state: "completed", done: 100 })],
      [{ id: "a", done: 50, speed: 1, eta: 1 }],
    );
    expect(list[0]?.done).toBe(100);
  });
});

describe("links", () => {
  it("accepts only one complete web address", () => {
    expect(asLink(" https://example.com/a?b=1 ")).toBe("https://example.com/a?b=1");
    for (const text of [
      "javascript:alert(1)",
      "see https://example.com",
      "file:///c:/x",
      "https://",
      "x",
    ]) {
      expect(asLink(text)).toBeNull();
    }
  });
});

describe("translations", () => {
  const catalogs = {
    en: { files: "{count} files", files_one: "1 file" },
    nl: { files: "{count} bestanden", files_one: "1 bestand" },
  };
  it("fills in values and uses the singular", () => {
    const t = createTranslator(catalogs, "nl");
    expect(t("files", { count: 1 })).toBe("1 bestand");
    expect(t("files", { count: 4 })).toBe("4 bestanden");
  });
});
