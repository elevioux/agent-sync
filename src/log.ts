import { isTauri } from "@tauri-apps/api/core";
import {
  debug as tauriDebug,
  error as tauriError,
  info as tauriInfo,
  warn as tauriWarn,
} from "@tauri-apps/plugin-log";

/**
 * Frontend half of the diagnostics trail.
 *
 * In a Tauri build every line goes to the same log file as the Rust side, so one
 * file explains a user report end to end. Outside Tauri (Vitest, browser preview)
 * the plugin is unavailable: `isTauri()` guards it and nothing is sent.
 *
 * Keep messages single-line and free of asset content — paths, ids and durations
 * only. `%LOCALAPPDATA%\<bundle id>\logs\agent-sync.log` is a file users may share.
 */

/** Longest single field we forward; stacks can be huge and the log rotates. */
const MAX_FIELD = 2000;

function clip(value: string): string {
  const oneLine = value.replace(/\s+/g, " ").trim();
  return oneLine.length > MAX_FIELD ? `${oneLine.slice(0, MAX_FIELD)}…` : oneLine;
}

function forward(send: (message: string) => Promise<void>, message: string): void {
  if (!isTauri()) return;
  // Logging must never be the reason an operation fails.
  void send(clip(message)).catch(() => {});
}

export const log = {
  debug(message: string): void {
    console.debug(message);
    forward(tauriDebug, message);
  },
  info(message: string): void {
    console.info(message);
    forward(tauriInfo, message);
  },
  warn(message: string): void {
    console.warn(message);
    forward(tauriWarn, message);
  },
  error(message: string): void {
    console.error(message);
    forward(tauriError, message);
  },
};

/** Turns anything thrown into one log-safe line. */
export function describeError(error: unknown): string {
  if (error instanceof Error) {
    return clip(`${error.name}: ${error.message}${error.stack ? ` | ${error.stack}` : ""}`);
  }
  if (typeof error === "string") return clip(error);
  try {
    return clip(JSON.stringify(error));
  } catch {
    return String(error);
  }
}

/** Uncaught errors and rejections: a crashed render leaves the last paint on
 *  screen and swallows every click, which looks exactly like a frozen app. */
export function installGlobalErrorHandlers(): void {
  window.addEventListener("error", (event) => {
    log.error(
      `uncaught error: ${event.message} @ ${event.filename}:${event.lineno}:${event.colno}`,
    );
  });
  window.addEventListener("unhandledrejection", (event) => {
    log.error(`unhandled rejection: ${describeError(event.reason)}`);
  });
}

/**
 * Renderer heartbeat. A WebView stuck on a long task misses its own interval;
 * the gap is evidence that the freeze is here and not on the desktop.
 */
export function startHeartbeat(intervalMs = 1000, blockedMs = 2500): () => void {
  if (!isTauri()) return () => {};
  let last = Date.now();
  const timer = setInterval(() => {
    const now = Date.now();
    const gap = now - last;
    last = now;
    if (gap >= blockedMs) log.warn(`ui thread blocked ${gap}ms`);
  }, intervalMs);
  return () => clearInterval(timer);
}
