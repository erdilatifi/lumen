import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Kbd({ className, ...props }: ComponentProps<"kbd">) {
  return (
    <kbd
      className={cn("rounded-sm border border-line-strong px-1.5 py-0.5 font-mono text-[0.625rem] uppercase tracking-[0.08em] text-muted", className)}
      {...props}
    />
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("animate-pulse-soft rounded-md bg-raised", className)} />;
}

export function Empty({ icon, title, children }: { icon?: ReactNode; title: ReactNode; children?: ReactNode }) {
  return (
    <div className="brackets panel flex flex-col items-center justify-center gap-2 px-6 py-12 text-center">
      {icon ? <div className="text-faint [&_svg]:size-6 [&_svg]:stroke-[1.25]">{icon}</div> : null}
      <p className="hud-title mt-1">{title}</p>
      {children ? <div className="max-w-md text-sm text-muted">{children}</div> : null}
    </div>
  );
}

export function Stat({ label, value, hint, className }: { label: ReactNode; value: ReactNode; hint?: ReactNode; className?: string }) {
  return (
    <div className={cn("min-w-0 border-l border-line-strong pl-3", className)}>
      <div className="label-mono">{label}</div>
      <div className="readout mt-2 truncate text-[1.625rem]">{value}</div>
      {hint ? <div className="mt-1.5 text-[0.6875rem] text-muted">{hint}</div> : null}
    </div>
  );
}

export function Figure({ label, value }: { label: ReactNode; value: ReactNode }) {
  return (
    <div>
      <dt className="label-mono">{label}</dt>
      <dd className="readout mt-1 text-[1.375rem]">{value}</dd>
    </div>
  );
}

export function Gauge({ value, tone = "var(--fg)", className }: { value: number | null | undefined; tone?: string; className?: string }) {
  return (
    <div className={cn("segments relative h-1.5 w-32 bg-line-strong/60", className)}>
      <div className="h-full origin-left transition-[width] duration-700" style={{ width: `${Math.max(0, Math.min(1, value ?? 0)) * 100}%`, background: tone }} />
    </div>
  );
}

export function ScreenHeader({
  index,
  title,
  caption,
  heading = true,
  children,
}: {
  index: string;
  title: ReactNode;
  caption?: ReactNode;
  heading?: boolean;
  children?: ReactNode;
}) {
  const Title = heading ? "h1" : "p";
  return (
    <header>
      <div className="flex flex-wrap items-end justify-between gap-x-10 gap-y-4 pb-4">
        <div className="flex min-w-0 items-start gap-4">
          <span aria-hidden className="readout text-[2.5rem] text-faint">{index}</span>
          <div className="min-w-0 pt-1">
            <Title className="hud-title">{title}</Title>
            {caption ? <p className="mt-2 max-w-xl text-[0.8125rem] leading-5 text-muted">{caption}</p> : null}
          </div>
        </div>
        {children ? <div className="flex flex-wrap items-end gap-x-8 gap-y-3">{children}</div> : null}
      </div>
      <div aria-hidden className="animate-sweep h-px origin-left bg-line-strong" />
    </header>
  );
}

export function SectionTitle({ children, actions }: { children: ReactNode; actions?: ReactNode }) {
  return (
    <div className="mb-3 flex items-center gap-3">
      <h2 className="label-mono flex shrink-0 items-center gap-2 font-medium text-muted"><span aria-hidden className="size-1.5 bg-fg" />{children}</h2>
      <span aria-hidden className="h-px min-w-4 flex-1 bg-line" />
      {actions}
    </div>
  );
}

export function ErrorNote({ error }: { error: unknown }) {
  if (!error) return null;
  const message = error instanceof Error ? error.message : String(error);
  return (
    <div role="alert" className="rounded-md border border-unsupported/40 bg-unsupported/10 px-3 py-2 text-sm text-unsupported">
      {message}
    </div>
  );
}
