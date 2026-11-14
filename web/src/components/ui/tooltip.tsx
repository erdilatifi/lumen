import { Tooltip as T } from "radix-ui";
import type { ReactNode } from "react";

export const TooltipProvider = T.Provider;

export function Tooltip({
  content,
  children,
  side = "top",
}: {
  content: ReactNode;
  children: ReactNode;
  side?: "top" | "bottom" | "left" | "right";
}) {
  return (
    <T.Root delayDuration={250}>
      <T.Trigger asChild>{children}</T.Trigger>
      <T.Portal>
        <T.Content
          side={side}
          sideOffset={6}
          className="z-50 max-w-xs rounded-md border border-line-strong bg-bg/95 px-2.5 py-1.5 text-xs text-fg shadow-[0_8px_30px_-8px_rgb(0_0_0/0.6)] backdrop-blur"
        >
          {content}
        </T.Content>
      </T.Portal>
    </T.Root>
  );
}
