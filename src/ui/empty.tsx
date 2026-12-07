import type { ReactNode } from "react";
import { cn } from "../lib/cn";

export function EmptyState({
  icon,
  title,
  hint,
  action,
  className,
}: {
  icon: ReactNode;
  title: string;
  hint?: string;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex flex-col items-center justify-center px-6 py-14 text-center",
        className,
      )}
    >
      <div className="mb-3 grid size-9 place-items-center rounded-full bg-sunken text-fg-subtle">
        {icon}
      </div>
      <p className="text-sm font-medium text-fg">{title}</p>
      {hint && (
        <p className="mt-1 max-w-[300px] text-xs leading-[18px] text-fg-muted">
          {hint}
        </p>
      )}
      {action && <div className="mt-3.5">{action}</div>}
    </div>
  );
}
