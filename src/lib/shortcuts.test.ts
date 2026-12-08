// 007 T033 — the shortcut registry (research.md R11, data-model.md "Shortcut").
import { describe, expect, it } from "vitest";
import { NAV_ITEMS } from "../components/NavSidebar";
import {
  NAV_PAGE_NAMES,
  SHORTCUTS,
  displayKeys,
  globalAction,
  isTextField,
  type KeyLike,
} from "./shortcuts";

const press = (key: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  key,
  code: /^[0-9]$/.test(key) ? `Digit${key}` : `Key${key.toUpperCase()}`,
  ctrlKey: false,
  altKey: false,
  metaKey: false,
  shiftKey: false,
  ...mods,
});

/** Every key a user could plausibly press, with and without Ctrl. */
function everyKey(): KeyLike[] {
  const printable = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i));
  const named = [
    ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`),
    "Escape",
    "Enter",
    "Tab",
    "Home",
    "End",
    "ArrowUp",
    "ArrowDown",
  ];
  const keys = [...printable, ...named];
  return keys.flatMap((key) => [press(key), press(key, { ctrlKey: true })]);
}

const listed = (keys: string[]) =>
  SHORTCUTS.some((s) => s.area === "Anywhere" && s.keys.join("+") === keys.join("+"));

describe("shortcut registry", () => {
  it("lists every key the global handler acts on", () => {
    let handled = 0;
    for (const e of everyKey()) {
      for (const inText of [false, true]) {
        if (globalAction(e, inText) === null) continue;
        handled += 1;
        expect(listed(displayKeys(e)), `${displayKeys(e).join("+")} is not listed`).toBe(true);
      }
    }
    // In and out of text fields: Ctrl+1…9, Ctrl+F (as "f" and "F") and F1; ? outside only.
    expect(handled).toBe(9 * 2 + 2 * 2 + 2 + 1);
  });

  it("keeps single-character keys out of text fields", () => {
    for (const s of SHORTCUTS) {
      if (s.keys.length === 1 && s.keys[0].length === 1) {
        expect(s.inTextFields, s.keys.join("+")).toBe(false);
      }
    }
    expect(globalAction(press("?"), true)).toBeNull();
    expect(globalAction(press("?"), false)).toEqual({ kind: "shortcuts" });
    expect(globalAction(press("F1"), true)).toEqual({ kind: "shortcuts" });
    expect(globalAction(press("f", { ctrlKey: true }), true)).toEqual({ kind: "search" });
  });

  it("never gives two entries the same keys in one area", () => {
    const seen = new Set<string>();
    for (const s of SHORTCUTS) {
      const id = `${s.area}:${s.keys.join("+")}`;
      expect(seen.has(id), id).toBe(false);
      seen.add(id);
    }
  });

  it("opens the sidebar pages in order", () => {
    expect(NAV_PAGE_NAMES).toEqual(NAV_ITEMS.map((item) => item.label));
    for (let n = 1; n <= 9; n++) {
      expect(globalAction(press(String(n), { ctrlKey: true }), false)).toEqual({
        kind: "navigate",
        index: n - 1,
      });
    }
    // Ctrl+0, Alt and Shift combinations are left to the system.
    expect(globalAction(press("0", { ctrlKey: true }), false)).toBeNull();
    expect(globalAction(press("1", { ctrlKey: true, shiftKey: true }), false)).toBeNull();
    expect(globalAction(press("1", { ctrlKey: true, altKey: true }), false)).toBeNull();
  });

  it("tells text fields from other controls", () => {
    const make = (html: string) => {
      const div = document.createElement("div");
      div.innerHTML = html;
      return div.firstElementChild;
    };
    expect(isTextField(make('<input type="search">'))).toBe(true);
    expect(isTextField(make("<input>"))).toBe(true);
    expect(isTextField(make("<textarea></textarea>"))).toBe(true);
    expect(isTextField(make('<div role="combobox"></div>'))).toBe(true);
    expect(isTextField(make('<input type="checkbox">'))).toBe(false);
    expect(isTextField(make('<input type="range">'))).toBe(false);
    expect(isTextField(make("<button></button>"))).toBe(false);
    expect(isTextField(null)).toBe(false);
  });
});
