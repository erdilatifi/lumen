import { Slider as S } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Slider({ className, ...props }: ComponentProps<typeof S.Root>) {
  const thumbs = props.value ?? props.defaultValue ?? [0];
  return (
    <S.Root className={cn("relative flex h-5 w-full touch-none select-none items-center", className)} {...props}>
      <S.Track className="relative h-1 grow overflow-hidden rounded-full bg-line-strong">
        <S.Range className="absolute h-full bg-dense" />
      </S.Track>
      {thumbs.map((_, i) => (
        <S.Thumb
          key={i}
          className="block size-3.5 rounded-full border border-dense bg-bg shadow focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-dense/30"
        />
      ))}
    </S.Root>
  );
}
