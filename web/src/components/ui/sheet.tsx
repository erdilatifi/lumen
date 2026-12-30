import { X } from "lucide-react";
import { Dialog } from "radix-ui";
import { useRef, type ReactNode } from "react";
import { cn } from "@/lib/utils";
import { SHEET } from "@/text/sheet";

export function Sheet({
  open,
  onOpenChange,
  title,
  description,
  children,
  side = "right",
  className,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  side?: "right" | "center";
  className?: string;
}) {
  const opener = useRef<Element | null>(null);
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/60 backdrop-blur-sm" />
        <Dialog.Content
          onOpenAutoFocus={() => {
            opener.current = document.activeElement;
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            if (opener.current instanceof HTMLElement && opener.current.isConnected) opener.current.focus();
          }}
          className={cn(
            "fixed z-50 flex flex-col border-line-strong bg-bg/95 shadow-2xl backdrop-blur-xl focus-visible:outline-none",
            side === "right"
              ? "inset-y-0 right-0 w-full max-w-3xl border-l"
              : "left-1/2 top-[12vh] w-[min(640px,calc(100vw-32px))] -translate-x-1/2 rounded-xl border",
            className,
          )}
        >
          <div className="flex items-start justify-between gap-4 border-b border-line px-5 py-4">
            <div className="min-w-0">
              <Dialog.Title className="truncate text-sm font-medium">{title}</Dialog.Title>
              <Dialog.Description className={description ? "mt-1 text-xs text-muted" : "sr-only"}>
                {description ?? SHEET.description}
              </Dialog.Description>
            </div>
            <Dialog.Close className="rounded-md p-1 text-muted hover:bg-raised hover:text-fg" aria-label={SHEET.close}>
              <X className="size-4" />
            </Dialog.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
