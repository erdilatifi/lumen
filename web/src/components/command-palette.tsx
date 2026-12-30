import { useMatch, useNavigate } from "@tanstack/react-router";
import { Command } from "cmdk";
import { Dialog } from "radix-ui";
import { Moon, Radio, ScrollText } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { backend, replayOnly, switchMode } from "@/api/backend-context";
import { useCollection, useTraces } from "@/api/queries";
import { docsLabel } from "@/lib/utils";
import { useApp } from "@/state/app";
import { visibleScreens } from "./screens";
import { item, SearchHits } from "./search-hits";
import { COMMAND_PALETTE_TEXT } from "@/text/command-palette";
import { COMMAND_PALETTE_WORDS } from "@/text/command-palette";

export function CommandPalette() {
  const { paletteOpen, setPaletteOpen, toggleTheme, openTrace, setCollection, developerTools } = useApp();
  const navigate = useNavigate();
  const { collection, collections } = useCollection();
  const traces = useTraces(collection?.id);
  const pendingG = useRef(0);
  const project = useMatch({ from: "/projects/$id", shouldThrow: false })?.params.id;
  const [typed, setTyped] = useState("");
  const [onlyHere, setOnlyHere] = useState(false);
  const live = backend().mode === "live";
  const jumpTargets = developerTools ? "a screen, collection, trace or action" : "a screen, collection or action";

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable]");
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen(!useApp.getState().paletteOpen);
        return;
      }
      if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.key === "g") {
        pendingG.current = Date.now();
        return;
      }
      if (Date.now() - pendingG.current < 800) {
        const screen = visibleScreens(useApp.getState().developerTools).find((s) => s.key === e.key);
        if (screen) navigate({ to: screen.to });
        pendingG.current = 0;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate, setPaletteOpen]);

  const show = (open: boolean) => {
    setPaletteOpen(open);
    setTyped("");
  };

  const run = (fn: () => void) => {
    show(false);
    fn();
  };

  return (
    <Dialog.Root open={paletteOpen} onOpenChange={show}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/60 backdrop-blur-sm" />
        <Dialog.Content className="fixed left-1/2 top-[14vh] z-50 w-[min(600px,calc(100vw-32px))] -translate-x-1/2 brackets overflow-hidden rounded-xl border border-line-strong bg-bg/95 shadow-2xl backdrop-blur-xl">
          <Dialog.Title className="sr-only">{COMMAND_PALETTE_TEXT.commandPalette}</Dialog.Title>
          <Dialog.Description className="sr-only">{COMMAND_PALETTE_TEXT.jumpTo(jumpTargets)}</Dialog.Description>
          <Command label={COMMAND_PALETTE_TEXT.commandPalette} className="flex flex-col">
            <Command.Input
              autoFocus
              value={typed}
              onValueChange={setTyped}
              placeholder={live ? COMMAND_PALETTE_TEXT.searchFilesConversationsAnd : COMMAND_PALETTE_TEXT.jumpTo(jumpTargets)}
              className="h-12 border-b border-line bg-transparent px-4 text-sm outline-none placeholder:text-faint"
            />
            {live && project && (
              <label className="flex items-center gap-2 border-b border-line px-4 py-2 text-xs text-muted">
                <input type="checkbox" checked={onlyHere} onChange={(e) => setOnlyHere(e.target.checked)} />{" "}{COMMAND_PALETTE_TEXT.searchOnlyInThis}
              </label>
            )}
            <Command.List className="max-h-[50vh] overflow-y-auto p-2">
              {live ? (
                <SearchHits typed={typed} project={onlyHere ? project : undefined} onOpen={run} />
              ) : (
                <Command.Empty className="px-3 py-6 text-center text-sm text-muted">{COMMAND_PALETTE_TEXT.noMatches}</Command.Empty>
              )}
              <Command.Group heading="Screens" className="text-[0.6875rem] text-faint [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:py-1.5">
                {visibleScreens(developerTools).map(({ to, label, icon: Icon, key }) => (
                  <Command.Item key={to} value={`screen ${label}`} onSelect={() => run(() => navigate({ to }))} className={item}>
                    <Icon /> {label}
                    <span className="ml-auto font-mono text-[0.625rem] text-faint">{COMMAND_PALETTE_TEXT.goKey(key)}</span>
                  </Command.Item>
                ))}
              </Command.Group>
              <Command.Group heading="Collections" className="text-[0.6875rem] text-faint [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:py-1.5">
                {collections.map((c) => (
                  <Command.Item key={c.id} value={`collection ${c.name}`} onSelect={() => run(() => setCollection(c.name))} className={item}>
                    <span className="font-mono text-xs">{c.name}</span>
                    <span className="ml-auto text-[0.6875rem] text-faint">{c.document_count} {docsLabel(c.document_count)}</span>
                  </Command.Item>
                ))}
              </Command.Group>
              {developerTools && (
                <Command.Group heading={COMMAND_PALETTE_WORDS.recentTraces} className="text-[0.6875rem] text-faint [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:py-1.5">
                  {(traces.data ?? []).slice(0, 12).map((t) => (
                    <Command.Item key={t.id} value={`trace ${t.query} ${t.id}`} onSelect={() => run(() => openTrace(t.id))} className={item}>
                      <ScrollText /> <span className="truncate">{t.query}</span>
                    </Command.Item>
                  ))}
                </Command.Group>
              )}
              <Command.Group heading="Actions" className="text-[0.6875rem] text-faint [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:py-1.5">
                <Command.Item value={COMMAND_PALETTE_WORDS.toggleThemeLightDark} onSelect={() => run(toggleTheme)} className={item}>
                  <Moon />{" "}{COMMAND_PALETTE_TEXT.toggleTheme}
                </Command.Item>
                {!replayOnly() && (
                  <Command.Item
                    value={COMMAND_PALETTE_WORDS.switchReplayLiveMode}
                    onSelect={() => run(() => (switchMode(backend().mode === "live" ? "replay" : "live"), window.location.reload()))}
                    className={item}
                  >
                    <Radio />{" "}{COMMAND_PALETTE_TEXT.switchTo(backend().mode === "live" ? COMMAND_PALETTE_TEXT.replay : COMMAND_PALETTE_TEXT.live)}
                  </Command.Item>
                )}
              </Command.Group>
            </Command.List>
          </Command>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
