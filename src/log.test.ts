import { afterEach, describe, expect, it, vi } from "vitest";
import {
  describeError,
  installGlobalErrorHandlers,
  log,
  startHeartbeat,
} from "./log";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("describeError", () => {
  it("flattens an Error into one line", () => {
    const text = describeError(new TypeError("bad\n  thing"));
    expect(text).toContain("TypeError: bad thing");
    expect(text).not.toContain("\n");
  });

  it("keeps non-Error throws readable", () => {
    expect(describeError("plain")).toBe("plain");
    expect(describeError({ code: 42 })).toBe('{"code":42}');
  });

  it("survives a value JSON cannot serialize", () => {
    const circular: Record<string, unknown> = {};
    circular.self = circular;
    expect(() => describeError(circular)).not.toThrow();
  });

  it("truncates long text", () => {
    expect(describeError("x".repeat(5000)).length).toBeLessThanOrEqual(2001);
  });
});

describe("log outside Tauri", () => {
  it("never throws when the plugin is unavailable", () => {
    expect(() => {
      log.debug("d");
      log.info("i");
      log.warn("w");
      log.error("e");
    }).not.toThrow();
  });

  it("starts no heartbeat and its teardown is safe", () => {
    const stop = startHeartbeat();
    expect(() => stop()).not.toThrow();
  });
});

describe("installGlobalErrorHandlers", () => {
  it("records uncaught errors", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    installGlobalErrorHandlers();
    window.dispatchEvent(
      new ErrorEvent("error", { message: "boom", filename: "app.js", lineno: 7 }),
    );
    expect(spy).toHaveBeenCalledWith(
      expect.stringContaining("uncaught error: boom @ app.js:7"),
    );
  });
});
