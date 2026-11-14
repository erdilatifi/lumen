import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import { Moon, Radio, Sun } from "lucide-react";
import { useEffect } from "react";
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

function Rail() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  return (
    <nav aria-label="Screens" className="flex w-14 shrink-0 flex-col items-center gap-1 border-r border-line bg-surface py-3">
      <Link to="/" className="mb-4 grid size-9 place-items-center" aria-label="Lumen home">
        <img src={`${import.meta.env.BASE_URL}lumen.svg`} alt="" className="size-7" />
      </Link>
      {screens.map(({ to, label, icon: Icon, key }) => {
        const active = to === "/" ? path === "/" : path.startsWith(to);
        return (
          <Tooltip key={to} side="right" content={<span>{label} <Kbd className="ml-1">g {key}</Kbd></span>}>
            <Link
              to={to}
              aria-label={label}
              aria-current={active ? "page" : undefined}
              className={cn(
                "relative grid size-10 place-items-center rounded-md text-faint transition-colors hover:bg-raised hover:text-fg",
                active && "bg-raised text-fg before:absolute before:-left-2 before:h-5 before:w-0.5 before:rounded-full before:bg-dense",
              )}
            >
              <Icon className="size-[18px]" />
            </Link>
          </Tooltip>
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
          className="flex items-center gap-1.5 rounded-full border border-keyword/40 bg-keyword/10 px-2.5 py-1 font-mono text-[11px] text-keyword"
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
        className={cn(
          "flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[11px]",
          ok ? "border-supported/40 bg-supported/10 text-supported" : "border-unsupported/40 bg-unsupported/10 text-unsupported",
        )}
      >
        <span className={cn("size-1.5 rounded-full", ok ? "bg-supported" : "bg-unsupported")} />
        {ok ? "live" : "offline · use replay"}
      </button>
    </Tooltip>
  );
}

function TopBar() {
  const { collection, collections } = useCollection();
  const setCollection = useApp((s) => s.setCollection);
  const { theme, toggleTheme, setPaletteOpen } = useApp();
  return (
    <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line bg-surface/80 px-4 backdrop-blur">
      <span className="font-medium tracking-tight">Lumen</span>
      <span className="text-faint">/</span>
      <label className="sr-only" htmlFor="collection">Collection</label>
      <Select
        id="collection"
        className="h-7 w-44 font-mono text-xs"
        value={collection?.name ?? ""}
        onChange={(e) => setCollection(e.target.value)}
      >
        {collections.map((c) => (
          <option key={c.id} value={c.name}>
            {c.name} · {c.document_count} docs
          </option>
        ))}
      </Select>
      <div className="ml-auto flex items-center gap-2">
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="hidden items-center gap-2 rounded-md border border-line-strong px-2.5 py-1 text-xs text-muted hover:text-fg sm:flex"
        >
          Search or jump <Kbd>Ctrl K</Kbd>
        </button>
        <ModeBadge />
        <button
          type="button"
          onClick={toggleTheme}
          aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
          className="rounded-md p-1.5 text-muted hover:bg-raised hover:text-fg"
        >
          {theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
        </button>
      </div>
    </header>
  );
}

export function Shell() {
  const theme = useApp((s) => s.theme);
  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
  }, [theme]);
  return (
    <div className="flex h-full">
      <Rail />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        <main className="min-h-0 flex-1 overflow-y-auto">
          <Outlet />
        </main>
      </div>
      <CommandPalette />
      <TraceDrawer />
    </div>
  );
}
