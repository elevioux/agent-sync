import { useState } from "react";
import { useI18n } from "../i18n";
import { api } from "../api";
import type { AppState, AssetInfo } from "../types";
import { Button } from "../ui/button";
import { Modal } from "../ui/dialog";
import { Field, Textarea } from "../ui/fields";

export function SkillDialog({
  asset,
  content: initial,
  busy,
  onClose,
  onSaved,
  onError,
  setBusy,
}: {
  asset: AssetInfo;
  content: string;
  busy: boolean;
  onClose: () => void;
  onSaved: (mutation: { assets: AssetInfo[]; state: AppState }) => void;
  onError: (message: string | null) => void;
  setBusy: (value: boolean) => void;
}) {
  const { t } = useI18n();
  const [content, setContent] = useState(initial);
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
      onSaved(await api.updateSkillMd(asset.id, content));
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
      title={t("dialog.skillTitle", { name: asset.name })}
      size="lg"
      footer={
        <>
          <Button onClick={onClose}>{t("actions.cancel")}</Button>
          <Button variant="primary" disabled={busy} onClick={() => void submit()}>
            {t("actions.save")}
          </Button>
        </>
      }
    >
      {error && <p className="mb-2 text-xs text-danger">{error}</p>}
      <Field label="SKILL.md" htmlFor="skill-content">
        <Textarea
          id="skill-content"
          value={content}
          onChange={(event) => setContent(event.target.value)}
          rows={16}
          autoFocus
          spellCheck={false}
        />
      </Field>
    </Modal>
  );
}
