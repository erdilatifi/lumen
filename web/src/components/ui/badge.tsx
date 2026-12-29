import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

const badgeVariants = cva(
  "inline-flex items-center gap-1 whitespace-nowrap rounded-sm border px-1.5 py-0.5 font-mono text-[0.6875rem] leading-none [&_svg]:size-3",
  {
    variants: {
      tone: {
        neutral: "border-line-strong text-muted",
        dense: "border-dense/40 bg-dense/10 text-dense",
        keyword: "border-keyword/40 bg-keyword/10 text-keyword",
        fused: "border-fused/40 bg-fused/10 text-fused",
        supported: "border-supported/40 bg-supported/10 text-supported",
        partial: "border-partial/40 bg-partial/10 text-partial",
        unsupported: "border-unsupported/40 bg-unsupported/10 text-unsupported",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

export type Tone = NonNullable<VariantProps<typeof badgeVariants>["tone"]>;

export function Badge({ className, tone, ...props }: ComponentProps<"span"> & VariantProps<typeof badgeVariants>) {
  return <span className={cn(badgeVariants({ tone }), className)} {...props} />;
}
