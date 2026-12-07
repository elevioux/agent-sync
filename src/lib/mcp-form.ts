import type { McpManifest } from "../types";

export function formatKeyValueText(
  map?: Record<string, string> | null,
): string {
  if (!map) return "";
  return Object.entries(map)
    .map(([key, value]) => `${key}=${value}`)
    .join("\n");
}

/** Accepts both `KEY=VALUE` and `Key: Value`, one pair per line. */
export function parseKeyValueLines(
  text: string,
): { map: Record<string, string> } | { bad: string } {
  const map: Record<string, string> = {};
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const colon = trimmed.indexOf(":");
    const equals = trimmed.indexOf("=");
    let key = "";
    let value = "";
    if (colon > 0 && (equals < 0 || colon < equals)) {
      key = trimmed.slice(0, colon).trim();
      value = trimmed.slice(colon + 1).trim();
    } else if (equals > 0) {
      key = trimmed.slice(0, equals).trim();
      value = trimmed.slice(equals + 1).trim();
    } else {
      return { bad: trimmed };
    }
    if (!key) return { bad: trimmed };
    map[key] = value;
  }
  return { map };
}

export function extractBearerToken(
  headers?: Record<string, string> | null,
): string {
  if (!headers) return "";
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() !== "authorization") continue;
    const trimmed = value.trim();
    const match = trimmed.match(/^Bearer\s+(.+)$/i);
    return (match?.[1] ?? trimmed).trim();
  }
  return "";
}

export function headersWithoutAuthorization(
  headers: Record<string, string>,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() === "authorization") continue;
    out[key] = value;
  }
  return out;
}

export function seedTransport(
  initial: McpManifest | null,
): "stdio" | "http" | "sse" {
  const transport = (initial?.transport ?? "").trim().toLowerCase();
  if (transport === "http" || transport === "sse" || transport === "stdio") {
    return transport;
  }
  return initial?.url?.trim() ? "http" : "stdio";
}

export function seedAuthType(
  initial: McpManifest | null,
  transport: "stdio" | "http" | "sse",
): "none" | "bearer" {
  if (transport === "stdio") return "none";
  const auth = (initial?.auth_type ?? "").trim().toLowerCase();
  if (auth === "bearer" || extractBearerToken(initial?.headers)) return "bearer";
  return "none";
}

export function splitArgs(text: string): string[] {
  return text
    .trim()
    .split(/\s+/)
    .map((part) => part.trim())
    .filter(Boolean);
}
