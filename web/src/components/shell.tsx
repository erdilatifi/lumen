import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import { Moon, Radio, Search, Sun } from "lucide-react";
import { useEffect, useState } from "react";
import { backend, replayOnly, switchMode } from "@/api/backend-context";
import { useCollection, useHealth } from "@/api/queries";
import { Select } from "@/components/ui/input";
import { Kbd } from "@/components/ui/misc";
import { Tooltip } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { useApp } from "@/state/app";
import { CommandPalette } from "./command-palette";
import { screens } from "./screens";
import { TraceDrawer } from "./trace-drawer";

function useActiveScreen() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const base = import.meta.env.BASE_URL.replace(/\/$/, "");
  const local = path.startsWith(base) ? path.slice(base.length) || "/" : path;
  return screens.find((s) => (s.to === "/" ? local === "/" : local.startsWith(s.to))) ?? screens[0];
}

function Rail() {
  const active = useActiveScreen();
  return (
    <nav aria-label="Screens" className="hidden w-14 shrink-0 flex-col items-center gap-1 border-r border-line bg-bg py-3 sm:flex">
      <Link to="/" className="mb-5 grid size-9 place-items-center" aria-label="Lumen home">
        <img src={`${import.meta.env.BASE_URL}lumen.svg`} alt="" className="size-7" />
      </Link>
      {screens.map(({ to, label, icon: Icon, key }) => {
        const on = active.to === to;
        return (
          <Tooltip key={to} side="right" content={<span>{label} <Kbd className="ml-1">g {key}</Kbd></span>}>
            <Link
              to={to}
              aria-label={label}
              aria-current={on ? "page" : undefined}
              className={cn(
                "group relative grid size-10 place-items-center rounded-md text-faint transition-colors hover:text-fg",
                on && "text-fg",
              )}
            >
              <span
                aria-hidden
                className={cn(
                  "absolute -left-2 h-5 w-px bg-fg transition-all duration-300",
                  on ? "opacity-100 shadow-[0_0_10px_var(--fg)]" : "h-0 opacity-0",
                )}
              />
              <span aria-hidden className={cn("absolute inset-1 rounded-md border border-transparent transition-colors", on ? "border-line-strong bg-raised" : "group-hover:border-line")} />
              <Icon className={cn("relative size-[18px]", on && "drop-shadow-[0_0_6px_var(--fg)]")} />
            </Link>
          </Tooltip>
        );
      })}
      <span className="label-mono mt-auto [writing-mode:vertical-rl] rotate-180 tracking-[0.3em]">lumen</span>
    </nav>
  );
}

function BottomNav() {
  const active = useActiveScreen();
  return (
    <nav aria-label="Screens" className="grid shrink-0 grid-cols-5 border-t border-line bg-bg pb-[env(safe-area-inset-bottom)] sm:hidden">
      {screens.map(({ to, label, icon: Icon }) => {
        const on = active.to === to;
        return (
          <Link key={to} to={to} aria-current={on ? "page" : undefined} className={cn("flex flex-col items-center gap-0.5 py-2 text-[10px] transition-colors", on ? "text-fg" : "text-faint")}>
            <Icon className={cn("size-[18px]", on && "drop-shadow-[0_0_6px_var(--fg)]")} />
            {label}
          </Link>
        );
      })}
    </nav>
  );
}

function ModeBadge() {
  const health = useHealth();
  const mode = backend().mode;
  if (mode === "replay") {
    return (
      <Tooltip content="Running from recorded traces and projections. Nothing is sent to a server.">
        <button
          type="button"
          disabled={replayOnly()}
          onClick={() => (switchMode("live"), window.location.reload())}
          className="flex items-center gap-1.5 rounded-sm border border-line-strong px-2 py-1 font-mono text-[10px] uppercase tracking-[0.14em] text-muted"
        >
          <Radio className="size-3" /> replay
        </button>
      </Tooltip>
    );
  }
  const ok = health.data === true;
  return (
    <Tooltip content={ok ? "Connected to the Lumen server" : "Server unreachable. Switch to replay to explore recorded data."}>
      <button
        type="button"
        onClick={() => !ok && (switchMode("replay"), window.location.reload())}
        aria-label={ok ? "Live" : "Offline, switch to replay"}
        className={cn(
          "flex shrink-0 items-center gap-1.5 rounded-sm border px-2 py-1 font-mono text-[10px] uppercase tracking-[0.14em]",
          ok ? "border-line-strong text-fg" : "border-unsupported/50 text-unsupported",
        )}
      >
        <span className={cn("size-1.5 rounded-full", ok ? "animate-pulse-soft bg-fg shadow-[0_0_8px_var(--fg)]" : "bg-unsupported")} />
        {ok ? "live" : <><span className="sm:hidden">offline</span><span className="hidden sm:inline">offline · use replay</span></>}
      </button>
    </Tooltip>
  );
}

function TopBar() {
  const { collection, collections } = useCollection();
  const setCollection = useApp((s) => s.setCollection);
  const { theme, toggleTheme, setPaletteOpen } = useApp();
  const active = useActiveScreen();
  return (
    <header className="flex h-12 shrink-0 items-center gap-2 border-b border-line bg-bg/70 px-3 backdrop-blur-xl sm:gap-3 sm:px-4">
      <span className="hidden font-mono text-xs font-medium tracking-[0.32em] sm:inline">LUMEN</span>
      <span className="hidden text-line-strong sm:inline">/</span>
      <span className="label-mono hidden sm:inline">{active.label}</span>
      <span className="hidden text-line-strong sm:inline">/</span>
      <label className="sr-only" htmlFor="collection">Collection</label>
      <Select
        id="collection"
        className="h-7 w-full min-w-0 max-w-44 border-line bg-transparent font-mono text-xs"
        value={collection?.name ?? ""}
        onChange={(e) => setCollection(e.target.value)}
      >
        {collections.map((c) => (
          <option key={c.id} value={c.name}>
            {c.name} · {c.document_count} docs
          </option>
        ))}
      </Select>
      <div className="ml-auto flex shrink-0 items-center gap-2">
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="hidden items-center gap-2 rounded-sm border border-line px-2.5 py-1 text-xs text-faint transition-colors hover:border-line-strong hover:text-fg sm:flex"
        >
          <Search className="size-3.5" /> Search or jump <Kbd>Ctrl K</Kbd>
        </button>
        <ModeBadge />
        <button
          type="button"
          onClick={toggleTheme}
          aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
          className="rounded-sm p-1.5 text-muted hover:bg-raised hover:text-fg"
        >
          {theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
        </button>
      </div>
    </header>
  );
}

function useFrameTime() {
  const [ms, setMs] = useState<number | null>(null);
  useEffect(() => {
    let frame = 0;
    let frames = 0;
    let since = performance.now();
    const tick = (now: number) => {
      frames++;
      if (now - since >= 1000) {
        setMs((now - since) / frames);
        frames = 0;
        since = now;
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, []);
  return ms;
}

function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(t);
  }, []);
  return now;
}

function StatusBar() {
  const { collection } = useCollection();
  const ms = useFrameTime();
  const now = useClock();
  const mode = backend().mode;
  return (
    <footer className="hidden h-7 shrink-0 items-center gap-4 overflow-hidden border-t border-line bg-bg px-4 font-mono text-[10px] uppercase tracking-[0.14em] text-faint sm:flex">
      <span className="flex items-center gap-1.5 text-muted">
        <span className="size-1 rounded-full bg-fg shadow-[0_0_6px_var(--fg)]" /> {mode}
      </span>
      {collection && (
        <span className="hidden sm:inline">
          {collection.name} · {collection.document_count.toLocaleString()} docs · policy {collection.llm_policy.replace("_", " ")}
        </span>
      )}
      <span className="ml-auto tabular" title="Measured frame time of this page">
        frame {ms === null ? "–" : `${ms.toFixed(1)} ms · ${Math.round(1000 / ms)} fps`}
      </span>
      <span className="tabular hidden sm:inline">{now.toLocaleTimeString([], { hour12: false })}</span>
    </footer>
  );
}

export function Shell() {
  return (
    <div className="flex h-full flex-col">
      <div className="flex min-h-0 flex-1">
        <Rail />
        <div className="flex min-w-0 flex-1 flex-col">
          <TopBar />
          <main className="grid-field relative min-h-0 flex-1 overflow-y-auto">
            <Outlet />
          </main>
        </div>
      </div>
      <StatusBar />
      <BottomNav />
      <CommandPalette />
      <TraceDrawer />
    </div>
  );
}
