import { Search, X } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { useI18n } from "../i18n";
import { cn } from "../lib/cn";

const controlBase = [
  "w-full rounded-sm border border-line bg-surface text-sm text-fg",
  "placeholder:text-fg-subtle transition-colors duration-150",
  "hover:border-line-strong focus:border-accent focus:outline-none focus:ring-2 focus:ring-accent/20",
  "disabled:pointer-events-none disabled:opacity-45",
];

export function Input({ className, ...props }: ComponentProps<"input">) {
  return (
    <input
      className={cn(controlBase, "h-[var(--as-control-h)] px-2", className)}
      {...props}
    />
  );
}

export function Textarea({ className, ...props }: ComponentProps<"textarea">) {
  return (
    <textarea
      className={cn(
        controlBase,
        "resize-y px-2 py-1.5 font-mono text-xs leading-[18px]",
        className,
      )}
      {...props}
    />
  );
}

export function Select({ className, ...props }: ComponentProps<"select">) {
  return (
    <select
      className={cn(controlBase, "h-[var(--as-control-h)] px-1.5 pr-1", className)}
      {...props}
    />
  );
}

export function Field({
  label,
  hint,
  htmlFor,
  children,
  className,
}: {
  label: string;
  hint?: string;
  htmlFor?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("grid gap-1.5", className)}>
      <label
        htmlFor={htmlFor}
        className="flex items-baseline gap-1.5 text-xs font-medium text-fg-muted"
      >
        {label}
        {hint && (
          <span className="text-2xs font-normal text-fg-subtle">{hint}</span>
        )}
      </label>
      {children}
    </div>
  );
}

export function SearchInput({
  value,
  onChange,
  placeholder,
  className,
  ariaLabel,
}: {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  className?: string;
  ariaLabel?: string;
}) {
  const { t } = useI18n();
  return (
    <div className={cn("relative", className)}>
      <Search
        size={13}
        strokeWidth={2}
        aria-hidden
        className="pointer-events-none absolute top-1/2 left-2 -translate-y-1/2 text-fg-subtle"
      />
      <input
        type="search"
        value={value}
        aria-label={ariaLabel ?? placeholder}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
        className={cn(
          controlBase,
          "h-[var(--as-control-h-sm)] pr-6 pl-[26px] text-xs",
          "[&::-webkit-search-cancel-button]:hidden",
        )}
      />
      {value && (
        <button
          type="button"
          aria-label={t("actions.clear")}
          onClick={() => onChange("")}
          className="absolute top-1/2 right-1 grid size-4 -translate-y-1/2 place-items-center rounded-xs text-fg-subtle hover:bg-surface-hover hover:text-fg"
        >
          <X size={11} strokeWidth={2.2} />
        </button>
      )}
    </div>
  );
}
