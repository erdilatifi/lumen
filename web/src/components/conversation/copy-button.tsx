import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { COPY } from "@/text/chat-extras";

export function CopyButton({ text, label = COPY.copy }: { text: string; label?: string }) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  useEffect(() => {
    if (state === "idle") return;
    const timer = setTimeout(() => setState("idle"), 2000);
    return () => clearTimeout(timer);
  }, [state]);
  const copy = () =>
    navigator.clipboard.writeText(text).then(
      () => setState("copied"),
      () => setState("failed"),
    );
  return (
    <Button size="sm" variant="ghost" onClick={() => void copy()}>
      {state === "copied" ? <Check /> : <Copy />}
      <span role="status">{state === "copied" ? COPY.copied : state === "failed" ? COPY.failed : label}</span>
    </Button>
  );
}
