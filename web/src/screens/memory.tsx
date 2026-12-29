import { useMutation } from "@tanstack/react-query";
import { Brain, Download, Plus } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { useFacts, useProjects, useRefreshFacts } from "@/api/queries";
import type { Fact, Project } from "@/api/types";
import { FactRow, ForgetDialog, KindOptions } from "@/components/fact-row";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, SectionTitle, Skeleton } from "@/components/ui/misc";
import { buttonId, chosenFacts, countLine, label, EVERYWHERE, factProblem, isFiltered, KINDS, LEVELS, NO_CHOICE, ORIGINS, shortName, STATEMENT_LIMIT, type FactChoice, type RowAction } from "@/lib/facts";

const PAGE = 50;
async function saveCopy() {
  const url = URL.createObjectURL(new Blob([JSON.stringify(await backend().exportFacts(), null, 2)], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "lumen-memory.json";
  link.click();
  URL.revokeObjectURL(url);
}

function NewFact() {
  const refresh = useRefreshFacts();
  const [statement, setStatement] = useState("");
  const [kind, setKind] = useState<Fact["kind"]>("fact");
  const [known, setKnown] = useState<Fact | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const create = useMutation({
    mutationFn: () => backend().createFact(statement.trim(), kind),
    onMutate: () => setKnown(null),
    onSuccess: ({ fact, known }) => {
      setStatement("");
      setKnown(known ? fact : null);
      return refresh();
    },
  });
  const confirm = useMutation({
    mutationFn: (id: string) => backend().confirmFact(id),
    onSuccess: (fact) => {
      setKnown(fact);
      field.current?.focus();
      return refresh();
    },
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (statement.trim() && !create.isPending) create.mutate();
  };
  return (
    <form onSubmit={submit} className="space-y-3">
      <div className="flex flex-wrap items-end gap-2">
        <label className={`${label} flex-1 basis-64`}>
          Remember this
          <Input ref={field} value={statement} onChange={(e) => setStatement(e.target.value)} maxLength={STATEMENT_LIMIT} placeholder="Our week starts on Monday" autoComplete="off" />
        </label>
        <label className={label}>
          Kind
          <Select value={kind} onChange={(e) => setKind(e.target.value as Fact["kind"])}>
            <KindOptions />
          </Select>
        </label>
        <Button type="submit" disabled={!statement.trim() || create.isPending}>
          <Plus /> Remember
        </Button>
      </div>
      <p className="text-xs text-muted">Kept on this computer. An answer uses it only when you tick Use memory.</p>
      <div aria-live="polite">
        {known && (
          <div className="flex flex-wrap items-center gap-3 text-sm">
            <p className="min-w-0 wrap-anywhere">
              Lumen already knows this: {shortName(known.statement)} ({LEVELS[known.level]}, {KINDS[known.kind]})
            </p>
            {known.level < 2 && (
              <Button type="button" size="sm" variant="outline" disabled={confirm.isPending} onClick={() => confirm.mutate(known.id)}>Confirm it</Button>
            )}
          </div>
        )}
      </div>
      <ErrorNote error={factProblem(create.error ?? confirm.error)} />
    </form>
  );
}

function Filters({ choice, projects, onChange }: { choice: FactChoice; projects: Project[]; onChange: (next: FactChoice) => void }) {
  const set = (next: Partial<FactChoice>) => onChange({ ...choice, ...next });
  return (
    <div role="search" aria-label="Find in memory" className="grid gap-3 sm:grid-cols-2 lg:grid-cols-[minmax(0,2fr)_repeat(3,minmax(0,1fr))]">
      <label className={label}>
        Search
        <Input type="search" value={choice.words} onChange={(e) => set({ words: e.target.value })} autoComplete="off" />
      </label>
      <label className={label}>
        Where it counts
        <Select value={choice.project} onChange={(e) => set({ project: e.target.value })}>
          <option value="">Any project</option>
          <option value={EVERYWHERE}>Everywhere</option>
          {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </Select>
      </label>
      <label className={label}>
        How sure
        <Select value={choice.level} onChange={(e) => set({ level: e.target.value })}>
          <option value="">Any</option>
          {LEVELS.map((name, level) => <option key={name} value={level}>{name}</option>)}
        </Select>
      </label>
      <label className={label}>
        Where it came from
        <Select value={choice.origin} onChange={(e) => set({ origin: e.target.value })}>
          <option value="">Anywhere</option>
          {Object.entries(ORIGINS).map(([origin, name]) => <option key={origin} value={origin}>{name}</option>)}
        </Select>
      </label>
      <label className="flex items-center gap-2 text-xs text-muted">
        <input type="checkbox" checked={choice.old} onChange={(e) => set({ old: e.target.checked })} className="accent-fg" />
        Also show what is no longer used
      </label>
    </div>
  );
}

function FactList({ facts, projects }: { facts: Fact[]; projects: Project[] }) {
  const [choice, setChoice] = useState(NO_CHOICE);
  const [shown, setShown] = useState(PAGE);
  const [forgetting, setForgetting] = useState<Fact | null>(null);
  const [done, setDone] = useState("");
  const summary = useRef<HTMLParagraphElement>(null);
  const leaving = useRef<string | null>(null);
  const copy = useMutation({ mutationFn: saveCopy });
  const found = chosenFacts(facts, choice);
  const forgotten = (cleaned: boolean, answers: number) => {
    leaving.current = forgetting?.id ?? null;
    setForgetting(null);
    const later = cleaned ? "" : " Another program is using the data, so the last copy goes when Lumen is closed.";
    const said = answers === 0 ? "" : ` ${answers} ${answers === 1 ? "answer" : "answers"} used it and may still say it in other words.`;
    setDone(`Forgotten.${later}${said}`);
  };
  const focusRow = (action: RowAction, fact: string) => (document.getElementById(buttonId(action, fact)) ?? summary.current)?.focus();
  const changed = (fact: string) => {
    leaving.current = fact;
    focusRow("change", fact);
  };
  useEffect(() => {
    if (leaving.current && document.activeElement === document.body) {
      focusRow("change", leaving.current);
    }
    leaving.current = null;
  }, [facts]);
  return (
    <section aria-labelledby="remembered" className="space-y-4">
      <SectionTitle
        actions={
          <Button size="sm" variant="outline" disabled={copy.isPending} onClick={() => copy.mutate()}>
            <Download /> Save a copy
          </Button>
        }
      >
        <span id="remembered">Remembered</span>
      </SectionTitle>
      <ErrorNote error={copy.error} />
      <Filters
        choice={choice}
        projects={projects}
        onChange={(next) => {
          setChoice(next);
          setShown(PAGE);
          setDone("");
        }}
      />
      <p ref={summary} role="status" tabIndex={-1} className="text-xs text-muted">
        {done && `${done} `}
        {countLine(facts, found, choice)}
      </p>
      {found.length > 0 ? (
        <ul aria-label="Memory" className="border-t border-line">
          {found.slice(0, shown).map((fact) => (
            <FactRow key={fact.id} fact={fact} projects={projects} onForget={() => setForgetting(fact)} onDone={() => changed(fact.id)} />
          ))}
        </ul>
      ) : (
        <p className="text-sm text-muted">{isFiltered(choice) ? "Nothing matches." : facts.length > 0 ? "Nothing is in use now." : "Nothing yet. Tell Lumen something above."}</p>
      )}
      {found.length > shown && (
        <Button variant="outline" onClick={() => setShown((n) => n + PAGE)}>
          Show {Math.min(PAGE, found.length - shown)} more
        </Button>
      )}
      {forgetting && <ForgetDialog fact={forgetting} onClose={() => setForgetting(null)} onForgotten={forgotten} onClosed={() => focusRow("forget", forgetting.id)} />}
    </section>
  );
}

export default function MemoryScreen() {
  const facts = useFacts();
  const projects = useProjects();
  const live = backend().mode === "live";
  return (
    <div className="mx-auto max-w-[960px] space-y-8 px-4 py-6 sm:px-6">
      <ScreenHeader index="M" title="Memory" caption="What Lumen keeps about you and how you work. You decide what stays." />
      {!live ? (
        <Empty icon={<Brain />} title="No memory in the recording">Memory is kept by the running app. Recorded examples have none.</Empty>
      ) : (
        <>
          <NewFact />
          <ErrorNote error={facts.error ?? projects.error} />
          {facts.isPending ? <Skeleton className="h-32" /> : facts.data && <FactList facts={facts.data} projects={projects.data ?? []} />}
        </>
      )}
    </div>
  );
}
