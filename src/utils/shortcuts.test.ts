import { describe, expect, it } from "vitest";
import { actionFor, describeKeys, isUsable } from "./shortcuts";

const press = (key: string, ...held: ("ctrlKey" | "shiftKey" | "altKey")[]) => ({
  key,
  ctrlKey: held.includes("ctrlKey"),
  shiftKey: held.includes("shiftKey"),
  altKey: held.includes("altKey"),
  metaKey: false,
});

describe("shortcuts", () => {
  it("matches the defaults exactly", () => {
    expect(actionFor(press("o", "ctrlKey"), {})).toBe("chooseFiles");
    expect(actionFor(press("O", "ctrlKey", "shiftKey"), {})).toBe("chooseFolder");
    expect(actionFor(press(",", "ctrlKey"), {})).toBe("settings");
    expect(actionFor(press("o"), {})).toBeNull();
  });
  it("uses the user's own choice in place of the default", () => {
    const custom = { history: "Alt+H" };
    expect(actionFor(press("h", "altKey"), custom)).toBe("history");
    expect(actionFor(press("h", "ctrlKey"), custom)).toBeNull();
  });
  it("refuses keys that are needed for typing", () => {
    expect(describeKeys(press("Shift", "shiftKey"))).toBeNull();
    expect(isUsable(press("a", "shiftKey"))).toBe(false);
    expect(isUsable(press("F2"))).toBe(true);
  });
});
