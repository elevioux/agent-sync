import { Toaster } from "sonner";
import { useTheme } from "../theme";

export { toast } from "sonner";

export function ToastHost() {
  const { resolved } = useTheme();
  return (
    <Toaster
      theme={resolved}
      position="bottom-right"
      offset={16}
      gap={8}
      closeButton={false}
      toastOptions={{
        classNames: {
          toast:
            "bg-surface! text-fg! border-line! rounded-md! shadow-menu! text-sm! font-sans! items-center!",
          description: "text-fg-muted! text-xs!",
          actionButton: "bg-accent! text-accent-fg! rounded-sm! text-xs!",
        },
      }}
    />
  );
}
