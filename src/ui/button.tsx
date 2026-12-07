import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "../lib/cn";

export const buttonStyles = cva(
  [
    "inline-flex select-none items-center justify-center gap-1.5 whitespace-nowrap",
    "rounded-sm font-medium transition-colors duration-150",
    "disabled:pointer-events-none disabled:opacity-45",
  ],
  {
    variants: {
      variant: {
        primary: "bg-accent text-accent-fg hover:bg-accent-hover",
        secondary:
          "border border-line bg-surface text-fg hover:bg-surface-hover active:bg-surface-active",
        soft: "bg-surface-hover text-fg hover:bg-surface-active",
        ghost: "text-fg-muted hover:bg-surface-hover hover:text-fg",
        danger: "text-danger hover:bg-danger-soft",
      },
      size: {
        sm: "h-[26px] px-2 text-xs",
        md: "h-[var(--as-control-h)] px-2.5 text-sm",
        lg: "h-[var(--as-control-h-lg)] px-3.5 text-sm",
        icon: "size-[26px] p-0",
        iconMd: "size-[var(--as-control-h)] p-0",
      },
    },
    defaultVariants: { variant: "secondary", size: "md" },
  },
);

type ButtonProps = ComponentProps<"button"> &
  VariantProps<typeof buttonStyles>;

export function Button({ className, variant, size, ...props }: ButtonProps) {
  return (
    <button
      type="button"
      className={cn(buttonStyles({ variant, size }), className)}
      {...props}
    />
  );
}

type IconButtonProps = Omit<ButtonProps, "children" | "size"> & {
  label: string;
  icon: React.ReactNode;
  size?: "icon" | "iconMd";
};

export function IconButton({
  className,
  variant = "ghost",
  size = "icon",
  label,
  icon,
  ...props
}: IconButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cn(buttonStyles({ variant, size }), className)}
      {...props}
    >
      {icon}
    </button>
  );
}
