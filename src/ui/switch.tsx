import { Switch as SwitchPrimitive } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../lib/cn";

type SwitchProps = {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  disabled?: boolean;
  label: string;
  className?: string;
  id?: string;
  /**
   * The toggle is on, but the write did not happen (e.g. the target already has
   * a copy). Renders in the warning tone so "on" and "applied" never look alike.
   */
  pending?: boolean;
} & Pick<ComponentProps<"button">, "title">;

export function Switch({
  checked,
  onCheckedChange,
  disabled,
  label,
  className,
  id,
  title,
  pending = false,
}: SwitchProps) {
  return (
    <SwitchPrimitive.Root
      id={id}
      aria-label={label}
      title={title}
      checked={checked}
      disabled={disabled}
      onCheckedChange={onCheckedChange}
      className={cn(
        "relative inline-flex h-[var(--as-switch-h)] w-[var(--as-switch-w)] shrink-0 items-center rounded-full px-[2px]",
        "border border-transparent bg-line-strong transition-colors duration-150",
        "data-[state=checked]:bg-accent",
        "disabled:cursor-not-allowed disabled:opacity-45",
        pending &&
          "data-[state=checked]:bg-warning-soft data-[state=checked]:ring-1 data-[state=checked]:ring-warning",
        className,
      )}
    >
      <SwitchPrimitive.Thumb
        className={cn(
          "block size-[var(--as-switch-thumb)] rounded-full bg-surface shadow-sm",
          "translate-x-0 transition-transform duration-150",
          "data-[state=checked]:translate-x-[14px] data-[state=checked]:bg-accent-fg",
          pending && "data-[state=checked]:bg-warning",
        )}
      />
    </SwitchPrimitive.Root>
  );
}
