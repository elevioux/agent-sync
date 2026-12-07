import { useState } from "react";
import { confirm } from "@tauri-apps/plugin-dialog";
import { useI18n } from "../i18n";
import { api } from "../api";
import {
  extractBearerToken,
  formatKeyValueText,
  headersWithoutAuthorization,
  parseKeyValueLines,
  seedAuthType,
  seedTransport,
  splitArgs,
} from "../lib/mcp-form";
import type { AppState, AssetInfo, McpManifest } from "../types";
import { Button } from "../ui/button";
import { Modal } from "../ui/dialog";
import { Field, Input, Textarea } from "../ui/fields";
import { Segmented } from "../ui/segmented";

export function McpDialog({
  mode,
  assetId,
  initial,
  busy,
  onClose,
  onSaved,
  onError,
  setBusy,
}: {
  mode: "add" | "edit";
  assetId: string | null;
  initial: McpManifest | null;
  busy: boolean;
  onClose: () => void;
  onSaved: (mutation: { assets: AssetInfo[]; state: AppState }) => void;
  onError: (message: string | null) => void;
  setBusy: (value: boolean) => void;
}) {
  const { t } = useI18n();
  const editing = mode === "edit";
  const [transport, setTransport] = useState<"stdio" | "http" | "sse">(() =>
    seedTransport(initial),
  );
  const [name, setName] = useState(initial?.name ?? "");
  const [command, setCommand] = useState(initial?.command ?? "npx");
  const [argsText, setArgsText] = useState((initial?.args ?? []).join(" "));
  const [url, setUrl] = useState(initial?.url ?? "");
  const [authType, setAuthType] = useState<"none" | "bearer">(() =>
    seedAuthType(initial, seedTransport(initial)),
  );
  const [bearerToken, setBearerToken] = useState(
    extractBearerToken(initial?.headers),
  );
  const [headersText, setHeadersText] = useState(
    formatKeyValueText(
      seedAuthType(initial, seedTransport(initial)) === "bearer"
        ? headersWithoutAuthorization(initial?.headers ?? {})
        : initial?.headers,
    ),
  );
  const [envText, setEnvText] = useState(formatKeyValueText(initial?.env));
  const [error, setError] = useState<string | null>(null);

  async function submit(replace: boolean) {
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError(t("errors.missingName"));
      return;
    }

    const remote = transport === "http" || transport === "sse";
    if (remote) {
      const trimmedUrl = url.trim();
      if (!trimmedUrl) {
        setError(t("errors.missingUrl"));
        return;
      }
      if (!/^https?:\/\//.test(trimmedUrl)) {
        setError(t("errors.invalidUrl"));
        return;
      }
      const parsed = parseKeyValueLines(headersText);
      if ("bad" in parsed) {
        setError(t("errors.badKeyValue", { line: parsed.bad }));
        return;
      }
      let headers = parsed.map;
      let resolvedAuth: string = authType;
      if (authType === "bearer") {
        const token = bearerToken.trim().replace(/^Bearer\s+/i, "");
        if (!token) {
          setError(t("errors.missingToken"));
          return;
        }
        headers = {
          ...headersWithoutAuthorization(headers),
          Authorization: `Bearer ${token}`,
        };
        resolvedAuth = "bearer";
      }
      try {
        setBusy(true);
        setError(null);
        onError(null);
        onSaved(
          await api.saveMcp(
            {
              name: trimmedName,
              transport,
              url: trimmedUrl,
              headers,
              auth_type: resolvedAuth,
            },
            editing ? false : replace,
            editing ? assetId : null,
          ),
        );
      } catch (e) {
        const message = String(e);
        if (!editing && !replace && message.includes("already exists")) {
          const ok = await confirm(t("errors.replaceMcp", { message }));
          if (ok) {
            await submit(true);
            return;
          }
        }
        setError(message);
      } finally {
        setBusy(false);
      }
      return;
    }

    const trimmedCommand = command.trim();
    if (!trimmedCommand) {
      setError(t("errors.missingCommand"));
      return;
    }
    const env = parseKeyValueLines(envText);
    if ("bad" in env) {
      setError(t("errors.badKeyValue", { line: env.bad }));
      return;
    }
    try {
      setBusy(true);
      setError(null);
      onError(null);
      onSaved(
        await api.saveMcp(
          {
            name: trimmedName,
            transport: "stdio",
            command: trimmedCommand,
            args: splitArgs(argsText),
            env: env.map,
            auth_type: "none",
          },
          editing ? false : replace,
          editing ? assetId : null,
        ),
      );
    } catch (e) {
      const message = String(e);
      if (!editing && !replace && message.includes("already exists")) {
        const ok = await confirm(t("errors.replaceMcp", { message }));
        if (ok) {
          await submit(true);
          return;
        }
      }
      setError(message);
    } finally {
      setBusy(false);
    }
  }

  const remote = transport !== "stdio";

  return (
    <Modal
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={editing ? t("dialog.editMcpTitle") : t("dialog.addMcpTitle")}
      footer={
        <>
          <Button onClick={onClose}>{t("actions.cancel")}</Button>
          <Button
            variant="primary"
            disabled={busy}
            onClick={() => void submit(editing)}
          >
            {editing ? t("actions.save") : t("actions.add")}
          </Button>
        </>
      }
    >
      <form
        className="grid gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          void submit(editing);
        }}
      >
        {error && (
          <p className="rounded-sm bg-danger-soft px-2 py-1.5 text-xs text-danger">
            {error}
          </p>
        )}
        <Field label={t("dialog.name")} htmlFor="mcp-name">
          <Input
            id="mcp-name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="context7"
            autoFocus
          />
        </Field>
        <Field label={t("dialog.transport")}>
          <Segmented
            variant="radio"
            ariaLabel={t("dialog.transport")}
            value={transport}
            onChange={(next) => {
              setTransport(next);
              if (next === "stdio") setAuthType("none");
            }}
            options={[
              { value: "stdio", label: t("dialog.transportStdio") },
              { value: "http", label: t("dialog.transportHttp") },
              { value: "sse", label: t("dialog.transportSse") },
            ]}
            className="w-fit"
          />
        </Field>

        {remote ? (
          <>
            <Field label={t("dialog.url")} htmlFor="mcp-url">
              <Input
                id="mcp-url"
                value={url}
                onChange={(event) => setUrl(event.target.value)}
                placeholder="https://mcp.example.com/mcp"
                spellCheck={false}
              />
            </Field>
            <Field label={t("dialog.authType")}>
              <Segmented
                variant="radio"
                ariaLabel={t("dialog.authType")}
                value={authType}
                onChange={setAuthType}
                options={[
                  { value: "none", label: t("dialog.authNone") },
                  { value: "bearer", label: t("dialog.authBearer") },
                ]}
                className="w-fit"
              />
            </Field>
            {authType === "bearer" ? (
              <>
                <Field label={t("dialog.bearerToken")} htmlFor="mcp-token">
                  <Input
                    id="mcp-token"
                    type="password"
                    value={bearerToken}
                    onChange={(event) => setBearerToken(event.target.value)}
                    autoComplete="off"
                  />
                </Field>
                <Field
                  label={t("dialog.extraHeaders")}
                  hint={t("dialog.headersHint")}
                  htmlFor="mcp-headers"
                >
                  <Textarea
                    id="mcp-headers"
                    rows={2}
                    value={headersText}
                    onChange={(event) => setHeadersText(event.target.value)}
                    placeholder="X-Api-Key: …"
                    spellCheck={false}
                  />
                </Field>
              </>
            ) : (
              <Field
                label={t("dialog.headers")}
                hint={t("dialog.headersHint")}
                htmlFor="mcp-headers"
              >
                <Textarea
                  id="mcp-headers"
                  rows={3}
                  value={headersText}
                  onChange={(event) => setHeadersText(event.target.value)}
                  placeholder={"Authorization: Bearer …\nX-Api-Key=…"}
                  spellCheck={false}
                />
              </Field>
            )}
          </>
        ) : (
          <>
            <Field label={t("dialog.command")} htmlFor="mcp-command">
              <Input
                id="mcp-command"
                value={command}
                onChange={(event) => setCommand(event.target.value)}
                placeholder="npx"
                spellCheck={false}
              />
            </Field>
            <Field
              label={t("dialog.args")}
              hint={t("dialog.argsHint")}
              htmlFor="mcp-args"
            >
              <Input
                id="mcp-args"
                value={argsText}
                onChange={(event) => setArgsText(event.target.value)}
                placeholder="-y @upstash/context7-mcp"
                spellCheck={false}
              />
            </Field>
            <Field
              label={t("dialog.env")}
              hint={t("dialog.envHint")}
              htmlFor="mcp-env"
            >
              <Textarea
                id="mcp-env"
                rows={3}
                value={envText}
                onChange={(event) => setEnvText(event.target.value)}
                placeholder={"API_KEY=…\nHOME=/tmp"}
                spellCheck={false}
              />
            </Field>
          </>
        )}
        <button type="submit" className="hidden" aria-hidden tabIndex={-1} />
      </form>
    </Modal>
  );
}
