import { describe, expect, it } from "vitest";
import {
  extractBearerToken,
  formatKeyValueText,
  headersWithoutAuthorization,
  parseKeyValueLines,
  seedAuthType,
  seedTransport,
  splitArgs,
} from "./mcp-form";

describe("parseKeyValueLines", () => {
  it("accepts colon and equals separators", () => {
    expect(parseKeyValueLines("A: 1\nB=2")).toEqual({
      map: { A: "1", B: "2" },
    });
  });

  it("uses the first separator when both appear", () => {
    expect(parseKeyValueLines("URL=https://x.test?a:b")).toEqual({
      map: { URL: "https://x.test?a:b" },
    });
  });

  it("reports the offending line", () => {
    expect(parseKeyValueLines("GOOD=1\nnot a pair")).toEqual({
      bad: "not a pair",
    });
  });

  it("ignores blank lines", () => {
    expect(parseKeyValueLines("\n\nA=1\n\n")).toEqual({ map: { A: "1" } });
  });
});

describe("headers", () => {
  it("reads a bearer token in any casing", () => {
    expect(extractBearerToken({ authorization: "bearer abc" })).toBe("abc");
    expect(extractBearerToken({ Authorization: "abc" })).toBe("abc");
    expect(extractBearerToken({})).toBe("");
  });

  it("strips authorization for the extra-header editor", () => {
    expect(
      headersWithoutAuthorization({
        Authorization: "Bearer abc",
        "X-Api-Key": "k",
      }),
    ).toEqual({ "X-Api-Key": "k" });
  });
});

describe("seeds", () => {
  it("prefers the stored transport", () => {
    expect(seedTransport({ name: "a", transport: "sse" })).toBe("sse");
  });

  it("infers http from a url", () => {
    expect(seedTransport({ name: "a", url: "https://x.test" })).toBe("http");
    expect(seedTransport(null)).toBe("stdio");
  });

  it("detects bearer auth from headers", () => {
    expect(
      seedAuthType(
        { name: "a", headers: { Authorization: "Bearer t" } },
        "http",
      ),
    ).toBe("bearer");
    expect(seedAuthType({ name: "a", auth_type: "bearer" }, "http")).toBe(
      "bearer",
    );
    expect(seedAuthType({ name: "a" }, "stdio")).toBe("none");
  });
});

describe("formatting", () => {
  it("round-trips key value text", () => {
    const map = { A: "1", B: "2" };
    expect(formatKeyValueText(map)).toBe("A=1\nB=2");
    expect(parseKeyValueLines(formatKeyValueText(map))).toEqual({ map });
    expect(formatKeyValueText(null)).toBe("");
  });

  it("splits args on whitespace", () => {
    expect(splitArgs("  -y   pkg  ")).toEqual(["-y", "pkg"]);
    expect(splitArgs("")).toEqual([]);
  });
});
