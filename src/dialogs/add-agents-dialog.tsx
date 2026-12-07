import { useState } from "react";
import { useI18n } from "../i18n";
import type { AgentKind, Runtime } from "../types";
import { Button } from "../ui/button";
import { Checkbox } from "../ui/checkbox";
import { Modal } from "../ui/dialog";

type Option = { key: string; label: string; kind: AgentKind; runtime: Runtime };

export function AddAgentsDialog({
  options,
  busy,
  onClose,
  onAdd,
}: {
  options: Option[];
  busy: boolean;
  onClose: () => void;
  onAdd: (picked: Option[]) => Promise<void>;
}) {
  const { t } = useI18n();
  const [picked, setPicked] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  function toggle(key: string) {
    setPicked((current) =>
      current.includes(key)
        ? current.filter((item) => item !== key)
        : [...current, key],
    );
  }

  async function submit() {
    const chosen = options.filter((option) => picked.includes(option.key));
    if (chosen.length === 0) return;
    try {
      setError(null);
      await onAdd(chosen);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Modal
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("dialog.addAgentTitle")}
      description={t("dialog.addAgentHint")}
      footer={
        <>
          <Button onClick={onClose}>{t("actions.cancel")}</Button>
          <Button
            variant="primary"
            disabled={busy || picked.length === 0}
            onClick={() => void submit()}
          >
            {t("actions.add")}
          </Button>
        </>
      }
    >
      {error && <p className="mb-2 text-xs text-danger">{error}</p>}
      {options.length === 0 ? (
        <p className="py-3 text-xs text-fg-muted">{t("dialog.addAgentEmpty")}</p>
      ) : (
        <div className="-mx-1 space-y-0.5">
          {options.map((option) => {
            const id = `agent-${option.key}`;
            const checked = picked.includes(option.key);
            return (
              <div
                key={option.key}
                onClick={(event) => {
                  if ((event.target as HTMLElement).closest("[role=checkbox]")) {
                    return;
                  }
                  toggle(option.key);
                }}
                className="flex cursor-pointer items-center gap-2.5 rounded-sm px-1.5 py-1.5 hover:bg-surface-hover"
              >
                <Checkbox
                  id={id}
                  label={option.label}
                  checked={checked}
                  onCheckedChange={() => toggle(option.key)}
                />
                <span className="flex-1 cursor-pointer truncate text-sm text-fg">
                  {option.label}
                </span>
              </div>
            );
          })}
        </div>
      )}
    </Modal>
  );
}
