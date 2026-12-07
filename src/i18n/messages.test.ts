import { describe, expect, it } from "vitest";
import { en, zh } from "./messages";
import { translate } from "./index";

function flatten(value: unknown, prefix = ""): string[] {
  if (typeof value !== "object" || value === null) return [prefix];
  return Object.entries(value as Record<string, unknown>).flatMap(([key, child]) =>
    flatten(child, prefix ? `${prefix}.${key}` : key),
  );
}

describe("messages", () => {
  it("keeps both locales in the same shape", () => {
    expect(flatten(en).sort()).toEqual(flatten(zh).sort());
  });

  it("has no empty strings", () => {
    const empties = flatten(zh).filter((key) => {
      const read = (dict: unknown) =>
        key.split(".").reduce<unknown>(
          (node, part) =>
            node && typeof node === "object"
              ? (node as Record<string, unknown>)[part]
              : undefined,
          dict,
        );
      return !String(read(zh)).trim() || !String(read(en)).trim();
    });
    expect(empties).toEqual([]);
  });
});

describe("translate", () => {
  it("interpolates variables", () => {
    expect(translate("zh", "library.summary", { on: 2, total: 3 })).toBe(
      "2/3 项已启用",
    );
    expect(translate("en", "library.summary", { on: 2, total: 3 })).toBe(
      "2 of 3 enabled",
    );
  });

  it("keeps unknown placeholders untouched", () => {
    expect(translate("en", "library.summary", { on: 1 })).toBe(
      "1 of {total} enabled",
    );
  });

  it("falls back to the key when missing", () => {
    // @ts-expect-error - exercising the runtime fallback path
    expect(translate("en", "nope.missing")).toBe("nope.missing");
  });
});
