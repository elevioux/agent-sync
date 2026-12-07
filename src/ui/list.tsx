import type { HTMLAttributes, ReactNode } from "react";
import { cn } from "../lib/cn";

export function List({
  children,
  className,
}: {
  children: ReactNode;
  className?: string;
}) {
  return <ul className={cn("border-t border-line", className)}>{children}</ul>;
}

type ListRowProps = HTMLAttributes<HTMLLIElement> & {
  leading?: ReactNode;
  title: ReactNode;
  titleClassName?: string;
  subtitle?: ReactNode;
  subtitleTitle?: string;
  trailing?: ReactNode;
  /** Read-only rows should not advertise a hover state. */
  interactive?: boolean;
};

export function ListRow({
  leading,
  title,
  titleClassName,
  subtitle,
  subtitleTitle,
  trailing,
  interactive = true,
  className,
  children,
  ...props
}: ListRowProps) {
  return (
    <li
      className={cn(
        "group flex min-h-[var(--as-row-h)] items-center gap-2.5 border-b border-line px-4",
        "transition-colors duration-150",
        interactive && "hover:bg-surface-hover",
        className,
      )}
      {...props}
    >
      {leading}
      <div className="min-w-0 flex-1 py-1">
        <div className={cn("truncate text-sm text-fg", titleClassName)}>
          {title}
        </div>
        {subtitle && (
          <div
            title={subtitleTitle}
            className="mt-px line-clamp-2 text-2xs leading-[15px] break-words text-fg-muted"
          >
            {subtitle}
          </div>
        )}
        {children}
      </div>
      {trailing && (
        <div className="flex shrink-0 items-center gap-2">{trailing}</div>
      )}
    </li>
  );
}
