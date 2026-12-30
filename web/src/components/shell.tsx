import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import { Moon, Radio, Search, Sun } from "lucide-react";
import { type ComponentProps, useEffect, useRef, useState } from "react";
import { backend, replayOnly, signedInByApp, switchMode } from "@/api/backend-context";
import { useCollection, useHealth } from "@/api/queries";
import { Select } from "@/components/ui/input";
import { Kbd } from "@/components/ui/misc";
import { Tooltip } from "@/components/ui/tooltip";
import { useLiveChanges } from "@/lib/use-live-changes";
import { cn, docsLabel, policyName } from "@/lib/utils";
import { applyTheme, useApp } from "@/state/app";
import { CommandPalette } from "./command-palette";
import { KeyPrompt } from "./key-prompt";
import { screenNumber, screens, visibleScreens } from "./screens";
import { TraceDrawer } from "./trace-drawer";
import { SHELL_TEXT } from "@/text/shell";

function useActiveScreen() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const base = import.meta.env.BASE_URL.replace(/\/$/, "");
  const found = path.startsWith(base) ? path.slice(base.length) || "/" : path;
  const local = found === "/help" ? "/settings" : found === "/" && backend().mode === "replay" ? "/ask" : found;
  return screens.find((s) => (s.to === "/" ? local === "/" : local.startsWith(s.to))) ?? screens[0];
}

function Rail() {
  const active = useActiveScreen();
  const developerTools = useApp((s) => s.developerTools);
  return (
    <nav aria-label={SHELL_TEXT.screens} className="relative flex w-14 shrink-0 flex-col items-center border-r border-line bg-bg pb-3">
      <Link to="/" className="grid h-12 w-full shrink-0 place-items-center border-b border-line" aria-label={SHELL_TEXT.lumenHome}>
        <img src={`${import.meta.env.BASE_URL}lumen.svg`} alt="" className="size-6" />
      </Link>
      <div className="mt-3 flex flex-col items-center gap-1.5 [@media(max-height:640px)]:gap-1">
        {visibleScreens(developerTools).map((screen) => {
          const { to, label, icon: Icon, key } = screen;
          const on = active.to === to;
          return (
            <Tooltip key={to} side="right" content={<span>{label} <Kbd className="ml-1">{SHELL_TEXT.goKey(key)}</Kbd></span>}>
              <Link
                to={to}
                aria-label={label}
                aria-current={on ? "page" : undefined}
                className={cn(
                  "group relative grid size-10 place-items-center text-faint transition-colors hover:text-fg",
                  on && "brackets bg-raised/70 text-fg",
                )}
              >
                <span
                  aria-hidden
                  className={cn(
                    "absolute -left-2 top-1/2 w-px -translate-y-1/2 bg-fg transition-all duration-300",
                    on ? "h-6 opacity-100 shadow-[0_0_10px_var(--fg)]" : "h-0 opacity-0",
                  )}
                />
                <Icon className={cn("size-[17px] stroke-[1.5]", on && "drop-shadow-[0_0_6px_var(--fg)]")} />
                <span aria-hidden className={cn("absolute bottom-0.5 right-1 font-mono text-[0.5rem] leading-none", on ? "text-muted" : "text-faint/70")}>{screenNumber(key)}</span>
              </Link>
            </Tooltip>
          );
        })}
      </div>
      <span className="label-mono mt-auto [writing-mode:vertical-rl] [@media(max-height:640px)]:hidden rotate-180 tracking-[0.3em]">{SHELL_TEXT.lumen}</span>
    </nav>
  );
}

function ModeBadge() {
  const health = useHealth();
  const mode = backend().mode;
  if (mode === "replay") {
    return (
      <Tooltip content="Running from recorded examples. Nothing is sent to a server.">
        <button
          type="button"
          disabled={replayOnly()}
          onClick={() => (switchMode("live"), window.location.reload())}
          className="flex items-center gap-1.5 rounded-sm border border-line-strong px-2 py-1 font-mono text-[0.625rem] uppercase tracking-[0.14em] text-muted"
        >
          <Radio className="size-3" />{" "}{SHELL_TEXT.replay}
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
          "flex items-center gap-1.5 rounded-sm border px-2 py-1 font-mono text-[0.625rem] uppercase tracking-[0.14em]",
          ok ? "border-line-strong text-fg" : "border-unsupported/50 text-unsupported",
        )}
      >
        <span className={cn("size-1.5 rounded-full", ok ? "bg-fg shadow-[0_0_8px_var(--fg)]" : "bg-unsupported")} />
        {ok ? SHELL_TEXT.live : SHELL_TEXT.offlineUseReplay}
      </button>
    </Tooltip>
  );
}

function TopBar() {
  const { collection, collections } = useCollection();
  const setCollection = useApp((s) => s.setCollection);
  const { theme, toggleTheme, setPaletteOpen } = useApp();
  const dark = theme === "dark";
  const active = useActiveScreen();
  return (
    <header className="flex h-12 shrink-0 items-center gap-2 sm:gap-3 border-b border-line bg-bg/70 px-3 sm:px-5 backdrop-blur-xl">
      <span className="hud-title hidden sm:inline">{SHELL_TEXT.lumen2}</span>
      <span aria-hidden className="hidden h-3 w-px bg-line-strong sm:inline" />
      <span className="label-mono hidden whitespace-nowrap text-muted sm:inline">{screenNumber(active.key)} · {active.label}</span>
      <span aria-hidden className="hidden h-3 w-px bg-line-strong sm:inline" />
      <label className="sr-only" htmlFor="collection">{SHELL_TEXT.collection}</label>
      <Select
        id="collection"
        className="h-7 w-44 min-w-0 shrink border-transparent bg-transparent px-1 font-mono text-xs hover:border-line"
        value={collection?.name ?? ""}
        onChange={(e) => setCollection(e.target.value)}
      >
        {collections.map((c) => (
          <option key={c.id} value={c.name}>
            {c.name} · {c.document_count} {docsLabel(c.document_count)}
          </option>
        ))}
      </Select>
      <div className="ml-auto flex items-center gap-2">
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="hidden items-center gap-2 whitespace-nowrap rounded-sm border border-line px-2.5 py-1 text-xs text-faint transition-colors hover:border-line-strong hover:text-fg md:flex"
        >
          <Search className="size-3.5" />{" "}{SHELL_TEXT.searchOrJump}{" "}<Kbd>{SHELL_TEXT.ctrlK}</Kbd>
        </button>
        <ModeBadge />
        <button
          type="button"
          onClick={toggleTheme}
          aria-label={SHELL_TEXT.switchTheme(dark ? SHELL_TEXT.light : SHELL_TEXT.dark)}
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

function FrameRate() {
  const ms = useFrameTime();
  return (
    <>
      <Cell className="border-l tabular" title={SHELL_TEXT.measuredFrameTimeOf}>
        {SHELL_TEXT.frame}{" "}<span className="text-muted">{ms === null ? "–" : `${ms.toFixed(1)} ms`}</span>
      </Cell>
      <Cell className="border-l tabular">
        <span className="text-muted">{ms === null ? "–" : Math.round(1000 / ms)}</span>{" "}{SHELL_TEXT.fps}
      </Cell>
    </>
  );
}

function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(t);
  }, []);
  return now;
}

function Cell({ className, ...props }: ComponentProps<"span">) {
  return <span className={cn("flex h-full items-center gap-1.5 border-line px-3", className)} {...props} />;
}

function StatusBar() {
  const { collection } = useCollection();
  const now = useClock();
  const mode = backend().mode;
  const developerTools = useApp((s) => s.developerTools);
  return (
    <footer className="flex h-7 shrink-0 items-center overflow-hidden border-t border-line bg-bg font-mono text-[0.625rem] uppercase tracking-[0.14em] text-faint">
      <Cell className="w-14 justify-center border-r px-0 text-muted">
        <span className="size-1 rounded-full bg-fg shadow-[0_0_6px_var(--fg)]" /> {mode === "replay" ? SHELL_TEXT.rec : SHELL_TEXT.live}
      </Cell>
      {collection && (
        <>
          <Cell className="border-r text-muted">{collection.name}</Cell>
          <Cell className="hidden border-r sm:flex"><span className="tabular text-muted">{collection.document_count.toLocaleString()}</span> {docsLabel(collection.document_count)}</Cell>
          <Cell className="hidden border-r md:flex">{SHELL_TEXT.aiUse}{" "}<span className="text-muted">{policyName(collection.llm_policy)}</span></Cell>
        </>
      )}
      <span className="ml-auto" />
      {developerTools && !signedInByApp() && <FrameRate />}
      <Cell className="tabular hidden border-l text-muted sm:flex">{now.toLocaleTimeString([], { hour12: false })}</Cell>
    </footer>
  );
}

export function Shell() {
  const theme = useApp((s) => s.theme);
  const active = useActiveScreen();
  useEffect(() => applyTheme(theme), [theme]);
  useEffect(() => {
    document.title = `${active.label} · Lumen`;
  }, [active.label]);
  const main = useRef<HTMLElement>(null);
  useLiveChanges();
  return (
    <div className="flex h-full flex-col">
      <button
        type="button"
        onClick={() => main.current?.focus()}
        className="sr-only focus:not-sr-only focus:absolute focus:left-2 focus:top-2 focus:z-50 focus:border focus:border-fg focus:bg-bg focus:px-3 focus:py-2 focus:text-sm"
      >
        {SHELL_TEXT.skipToContent}
      </button>
      <div className="flex min-h-0 flex-1">
        <Rail />
        <div className="flex min-w-0 flex-1 flex-col">
          <TopBar />
          <div className="relative min-h-0 flex-1">
            <div aria-hidden className="grid-field pointer-events-none absolute inset-0" />
            <div aria-hidden className="atmosphere pointer-events-none absolute inset-0" />
            <main ref={main} tabIndex={-1} className="absolute inset-0 overflow-y-auto">
              <KeyPrompt />
              <div key={active.to} className="animate-rise h-full">
                <Outlet />
              </div>
            </main>
            <div aria-hidden className="brackets pointer-events-none absolute inset-1.5 z-30 opacity-60" />
          </div>
        </div>
      </div>
      <StatusBar />
      <CommandPalette />
      <TraceDrawer />
    </div>
  );
}
