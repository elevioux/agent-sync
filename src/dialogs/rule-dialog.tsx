import { useState } from "react";
import { useI18n } from "../i18n";
import { api } from "../api";
import type { AppState, AssetInfo } from "../types";
import { Button } from "../ui/button";
import { Modal } from "../ui/dialog";
import { Field, Textarea } from "../ui/fields";

export function RuleDialog({
  mode,
  asset,
  busy,
  onClose,
  onSaved,
  onError,
  setBusy,
}: {
  mode: "add" | "edit";
  asset: AssetInfo | null;
  busy: boolean;
  onClose: () => void;
  onSaved: (next: { assets: AssetInfo[]; state?: AppState }) => void;
  onError: (message: string | null) => void;
  setBusy: (value: boolean) => void;
}) {
  const { t } = useI18n();
  const editing = mode === "edit";
  const [content, setContent] = useState(asset?.detail ?? "");
  const [error, setError] = useState<string | null>(null);

  async function submit() {
    if (!content.trim()) {
      setError(t("errors.missingContent"));
      return;
    }
    try {
      setBusy(true);
      setError(null);
      onError(null);
      if (editing) {
        if (!asset) return;
        onSaved(await api.updateRule(asset.id, content));
      } else {
        onSaved({ assets: await api.saveRule(content) });
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={editing ? t("dialog.ruleEditTitle") : t("dialog.ruleAddTitle")}
      description={t("dialog.ruleContentHint")}
      size="lg"
      footer={
        <>
          <Button onClick={onClose}>{t("actions.cancel")}</Button>
          <Button variant="primary" disabled={busy} onClick={() => void submit()}>
            {editing ? t("actions.save") : t("actions.add")}
          </Button>
        </>
      }
    >
      {error && <p className="mb-2 text-xs text-danger">{error}</p>}
      <Field label={t("dialog.ruleContent")} htmlFor="rule-content">
        <Textarea
          id="rule-content"
          value={content}
          onChange={(event) => setContent(event.target.value)}
          rows={16}
          autoFocus
          spellCheck={false}
          placeholder={t("dialog.rulePlaceholder")}
        />
      </Field>
    </Modal>
  );
}
