import { useRef } from "react";
import { cn } from "../lib/cn";

type Option<T extends string> = { value: T; label: string };

/**
 * Two visual variants over the same markup:
 * - `tabs`: page-level filters (tablist + arrow-key roving focus)
 * - `radio`: form choices (radiogroup + arrow-key selection)
 */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
  className,
  variant = "tabs",
}: {
  value: T;
  options: Option<T>[];
  onChange: (value: T) => void;
  ariaLabel: string;
  className?: string;
  variant?: "tabs" | "radio";
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const isRadio = variant === "radio";

  function onKeyDown(event: React.KeyboardEvent) {
    const keys = [
      "ArrowLeft",
      "ArrowRight",
      "ArrowUp",
      "ArrowDown",
      "Home",
      "End",
    ];
    if (!keys.includes(event.key)) return;
    event.preventDefault();
    const index = options.findIndex((option) => option.value === value);
    let next = index;
    if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      next = (index - 1 + options.length) % options.length;
    } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      next = (index + 1) % options.length;
    } else if (event.key === "Home") {
      next = 0;
    } else {
      next = options.length - 1;
    }
    onChange(options[next].value);
    refs.current[next]?.focus();
  }

  return (
    <div
      role={isRadio ? "radiogroup" : "tablist"}
      aria-label={ariaLabel}
      onKeyDown={onKeyDown}
      className={cn(
        "inline-flex items-center gap-0.5 rounded-md bg-sunken p-0.5",
        className,
      )}
    >
      {options.map((option, index) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            ref={(node) => {
              refs.current[index] = node;
            }}
            type="button"
            role={isRadio ? "radio" : "tab"}
            aria-checked={isRadio ? active : undefined}
            aria-selected={isRadio ? undefined : active}
            tabIndex={active ? 0 : -1}
            onClick={() => onChange(option.value)}
            className={cn(
              "h-[var(--as-tab-h)] rounded-sm px-2.5 text-xs font-medium transition-colors duration-150",
              active
                ? "bg-surface text-fg shadow-sm"
                : "text-fg-muted hover:text-fg",
            )}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
