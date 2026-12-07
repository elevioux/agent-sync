import { Dialog as DialogPrimitive } from "radix-ui";
import { X } from "lucide-react";
import { useRef, type ReactNode } from "react";
import { useI18n } from "../i18n";
import { cn } from "../lib/cn";
import { IconButton } from "./button";

type ModalProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  footer?: ReactNode;
  children?: ReactNode;
  size?: "sm" | "md" | "lg";
};

const widths = {
  sm: "max-w-[420px]",
  md: "max-w-[520px]",
  lg: "max-w-[760px]",
} as const;

export function Modal({
  open,
  onOpenChange,
  title,
  description,
  footer,
  children,
  size = "md",
}: ModalProps) {
  const { t } = useI18n();
  const contentRef = useRef<HTMLDivElement>(null);

  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay
          data-testid="modal-overlay"
          className="fixed inset-0 z-40 bg-[var(--as-backdrop)] animate-fade-in"
        />
        <div className="fixed inset-0 z-50 grid place-items-center p-6 pointer-events-none">
          <DialogPrimitive.Content
            ref={contentRef}
            tabIndex={-1}
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              const target = contentRef.current?.querySelector<HTMLElement>(
                "input:not([type=hidden]), textarea, select, [data-autofocus]",
              );
              (target ?? contentRef.current)?.focus();
            }}
            // Deliberate: a stray backdrop click must not discard an edited form.
            onPointerDownOutside={(event) => event.preventDefault()}
            className={cn(
              "pointer-events-auto flex max-h-[calc(100vh-48px)] w-full flex-col outline-none",
              "rounded-lg border border-line bg-surface shadow-overlay animate-pop-in",
              widths[size],
            )}
          >
            <div className="flex items-start gap-3 px-4 pt-3.5 pb-2">
              <div className="min-w-0 flex-1">
                <DialogPrimitive.Title className="text-sm font-semibold text-fg">
                  {title}
                </DialogPrimitive.Title>
                {description ? (
                  <DialogPrimitive.Description className="mt-0.5 text-xs text-fg-muted">
                    {description}
                  </DialogPrimitive.Description>
                ) : (
                  <DialogPrimitive.Description className="sr-only">
                    {title}
                  </DialogPrimitive.Description>
                )}
              </div>
              <IconButton
                data-testid="modal-close"
                label={t("actions.close")}
                icon={<X size={15} strokeWidth={1.8} />}
                onClick={() => onOpenChange(false)}
                className="-mr-1 -mt-0.5"
              />
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
              {children}
            </div>
            {footer && (
              <div className="flex items-center justify-end gap-2 border-t border-line bg-surface px-4 py-2.5">
                {footer}
              </div>
            )}
          </DialogPrimitive.Content>
        </div>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
