import { X } from "lucide-react";
import { useEffect, useRef, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Sheet } from "@/components/ui/sheet";

const WIDE = "(min-width: 1024px)";

const query = () => (typeof window.matchMedia === "function" ? window.matchMedia(WIDE) : undefined);

function useWide() {
  return useSyncExternalStore(
    (changed) => {
      const media = query();
      media?.addEventListener("change", changed);
      return () => media?.removeEventListener("change", changed);
    },
    () => query()?.matches ?? false,
  );
}

function Column({ onClose, children }: { onClose: () => void; children: ReactNode }) {
  const close = useRef<HTMLButtonElement>(null);
  const opener = useRef<Element | null>(null);
  useEffect(() => {
    opener.current = document.activeElement;
    close.current?.focus();
    return () => {
      if (opener.current instanceof HTMLElement && opener.current.isConnected) opener.current.focus();
    };
  }, []);
  return (
    <aside aria-label="Result" onKeyDown={(e) => e.key === "Escape" && !e.defaultPrevented && onClose()} className="flex w-[min(44%,640px)] shrink-0 flex-col border-l border-line bg-bg/80">
      <div className="flex h-11 shrink-0 items-center justify-between border-b border-line px-4">
        <span className="label-mono">Result</span>
        <Button ref={close} size="icon" variant="ghost" className="size-7" aria-label="Close the result" onClick={onClose}><X /></Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
    </aside>
  );
}

export function Beside({ open, onClose, children }: { open: boolean; onClose: () => void; children: ReactNode }) {
  const wide = useWide();
  if (!open) return null;
  if (wide) return <Column onClose={onClose}>{children}</Column>;
  return (
    <Sheet open onOpenChange={(next) => !next && onClose()} title="Result" description="Read, edit and export a saved result" className="max-h-[85vh] overflow-y-auto">
      {children}
    </Sheet>
  );
}
