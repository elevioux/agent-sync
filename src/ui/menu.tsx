import { DropdownMenu as MenuPrimitive } from "radix-ui";
import { Check } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/cn";

export type MenuItem =
  | {
      label: string;
      icon?: ReactNode;
      onSelect: () => void;
      tone?: "danger";
      disabled?: boolean;
      checked?: boolean;
    }
  | { separator: true }
  | { heading: string };

export function Menu({
  trigger,
  items,
  align = "end",
  ariaLabel,
}: {
  trigger: ReactNode;
  items: MenuItem[];
  align?: "start" | "end";
  ariaLabel: string;
}) {
  return (
    <MenuPrimitive.Root>
      <MenuPrimitive.Trigger asChild>{trigger}</MenuPrimitive.Trigger>
      <MenuPrimitive.Portal>
        <MenuPrimitive.Content
          align={align}
          sideOffset={4}
          aria-label={ariaLabel}
          className={cn(
            "z-50 min-w-[168px] overflow-hidden rounded-md border border-line bg-surface p-1",
            "shadow-menu animate-menu-in",
          )}
        >
          {items.map((item, index) =>
            "separator" in item ? (
              <MenuPrimitive.Separator
                key={`sep-${index}`}
                className="my-1 h-px bg-line"
              />
            ) : "heading" in item ? (
              <MenuPrimitive.Label
                key={`label-${index}`}
                className="px-2 pt-1.5 pb-1 text-2xs font-medium text-fg-subtle"
              >
                {item.heading}
              </MenuPrimitive.Label>
            ) : (
              <MenuPrimitive.Item
                key={item.label}
                disabled={item.disabled}
                onSelect={item.onSelect}
                className={cn(
                  "flex h-[28px] cursor-default select-none items-center gap-2 rounded-sm px-2 text-xs outline-none",
                  "text-fg-muted data-[highlighted]:bg-surface-hover data-[highlighted]:text-fg",
                  "data-[disabled]:pointer-events-none data-[disabled]:opacity-45",
                  item.tone === "danger" &&
                    "text-danger data-[highlighted]:bg-danger-soft data-[highlighted]:text-danger",
                )}
              >
                {item.icon}
                <span className="flex-1 truncate">{item.label}</span>
                {item.checked && (
                  <Check size={12} strokeWidth={2.5} className="text-accent" />
                )}
              </MenuPrimitive.Item>
            ),
          )}
        </MenuPrimitive.Content>
      </MenuPrimitive.Portal>
    </MenuPrimitive.Root>
  );
}
