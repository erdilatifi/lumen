import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Kbd({ className, ...props }: ComponentProps<"kbd">) {
  return (
    <kbd
      className={cn("rounded border border-line-strong bg-raised px-1.5 py-0.5 font-mono text-[10px] text-muted", className)}
      {...props}
    />
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("animate-pulse-soft rounded-md bg-raised", className)} />;
}

export function Empty({ icon, title, children }: { icon?: ReactNode; title: ReactNode; children?: ReactNode }) {
  return (
    <div className="brackets flex flex-col items-center justify-center gap-2 rounded-lg border border-line px-6 py-12 text-center">
      {icon ? <div className="text-faint [&_svg]:size-6">{icon}</div> : null}
      <p className="text-sm font-medium">{title}</p>
      {children ? <div className="max-w-md text-sm text-muted">{children}</div> : null}
    </div>
  );
}

export function Stat({ label, value, hint }: { label: ReactNode; value: ReactNode; hint?: ReactNode }) {
  return (
    <div className="min-w-0">
      <div className="label-mono">{label}</div>
      <div className="tabular mt-1 truncate font-mono text-xl tracking-tight">{value}</div>
      {hint ? <div className="mt-0.5 text-xs text-muted">{hint}</div> : null}
    </div>
  );
}

export function SectionTitle({ children, actions }: { children: ReactNode; actions?: ReactNode }) {
  return (
    <div className="mb-3 flex items-center justify-between gap-3">
      <h2 className="label-mono flex items-center gap-2 font-medium"><span aria-hidden className="size-1.5 bg-fg" />{children}</h2>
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
