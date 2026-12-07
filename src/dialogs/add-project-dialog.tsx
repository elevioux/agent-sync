import { FolderOpen } from "lucide-react";
import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useI18n } from "../i18n";
import { Button } from "../ui/button";
import { Modal } from "../ui/dialog";
import { Field } from "../ui/fields";

export function AddProjectDialog({
  onClose,
  onSubmit,
}: {
  onClose: () => void;
  onSubmit: (path: string) => Promise<void>;
}) {
  const { t } = useI18n();
  const [path, setPath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function pickPath() {
    const dir = await open({ directory: true, multiple: false });
    if (!dir || Array.isArray(dir)) return;
    setPath(dir);
    setError(null);
  }

  async function submit() {
    if (!path) {
      setError(t("errors.missingPath"));
      return;
    }
    try {
      setSaving(true);
      setError(null);
      await onSubmit(path);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Modal
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("dialog.addProjectTitle")}
      description={t("dialog.addProjectHint")}
      footer={
        <>
          <Button onClick={onClose}>{t("actions.cancel")}</Button>
          <Button
            variant="primary"
            disabled={saving || !path}
            onClick={() => void submit()}
          >
            {t("actions.add")}
          </Button>
        </>
      }
    >
      {error && <p className="mb-2 text-xs text-danger">{error}</p>}
      <Field label={t("dialog.projectFolder")}>
        <div className="flex items-center gap-2">
          <div
            className="min-w-0 flex-1 truncate rounded-sm border border-line bg-bg px-2 py-1.5 font-mono text-2xs text-fg-muted"
            title={path ?? undefined}
          >
            {path ?? t("dialog.notChosen")}
          </div>
          <Button onClick={() => void pickPath()}>
            <FolderOpen size={13} strokeWidth={1.9} />
            {t("actions.chooseFolder")}
          </Button>
        </div>
      </Field>
    </Modal>
  );
}
