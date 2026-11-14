import { Slider as S } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Slider({ className, ...props }: ComponentProps<typeof S.Root>) {
  const thumbs = props.value ?? props.defaultValue ?? [0];
  return (
    <S.Root className={cn("relative flex h-5 w-full touch-none select-none items-center", className)} {...props}>
      <S.Track className="relative h-px grow overflow-hidden bg-line-strong">
        <S.Range className="absolute h-full bg-fg" />
      </S.Track>
      {thumbs.map((_, i) => (
        <S.Thumb
          key={i}
          className="block size-3 rotate-45 border border-fg bg-bg shadow-[0_0_12px_-2px_var(--fg)] transition-transform hover:scale-125 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-fg/20"
        />
      ))}
    </S.Root>
  );
}
