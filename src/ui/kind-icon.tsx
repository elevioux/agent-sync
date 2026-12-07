import { Plug, Puzzle, ScrollText } from "lucide-react";
import type { AssetKind } from "../types";
import { cn } from "../lib/cn";

const icons = {
  skill: Puzzle,
  mcp: Plug,
  rule: ScrollText,
} as const;

export function KindIcon({
  kind,
  size = 14,
  className,
}: {
  kind: AssetKind;
  size?: number;
  className?: string;
}) {
  const Icon = icons[kind];
  return (
    <Icon
      size={size}
      strokeWidth={1.8}
      aria-hidden
      className={cn("shrink-0 text-fg-subtle", className)}
    />
  );
}
