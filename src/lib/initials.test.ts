import { describe, expect, it } from "vitest";
import { TILE_SHADES, initials, nameHash, tileShade } from "./initials";

describe("initials", () => {
  it("takes the first letter of up to two words", () => {
    expect(initials("Euronews")).toBe("E");
    expect(initials("France 24")).toBe("F2");
    expect(initials("TVE Internacional HD")).toBe("TI");
    expect(initials("  ñandú   kids ")).toBe("ÑK");
  });

  it("skips punctuation and handles other scripts", () => {
    expect(initials("(Telefé)")).toBe("T");
    expect(initials("Россия 24")).toBe("Р2");
    expect(initials("الجزيرة")).toBe("ا");
    expect(initials("ES: TVE")).toBe("ET");
  });

  it("falls back to TV", () => {
    expect(initials("")).toBe("TV");
    expect(initials("  -- ")).toBe("TV");
  });
});

describe("tileShade", () => {
  it("is stable for a name and always one of the palette", () => {
    expect(tileShade("Euronews")).toBe(tileShade("Euronews"));
    for (const name of ["a", "b", "France 24", "Россия 24", ""]) {
      expect(TILE_SHADES).toContain(tileShade(name));
    }
  });

  it("spreads names over the palette", () => {
    const used = new Set(Array.from({ length: 60 }, (_, i) => tileShade(`Channel ${i}`)));
    expect(used.size).toBeGreaterThan(3);
    expect(nameHash("x")).not.toBe(nameHash("y"));
  });
});
