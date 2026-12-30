import { LearnedSection } from "@/screens/learned";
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
import { MEMORY } from "@/text/memory";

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
          {MEMORY.rememberThis}
          <Input ref={field} value={statement} onChange={(e) => setStatement(e.target.value)} maxLength={STATEMENT_LIMIT} placeholder={MEMORY.example} autoComplete="off" />
        </label>
        <label className={label}>
          {MEMORY.kind}
          <Select value={kind} onChange={(e) => setKind(e.target.value as Fact["kind"])}>
            <KindOptions />
          </Select>
        </label>
        <Button type="submit" disabled={!statement.trim() || create.isPending}>
          <Plus /> {MEMORY.remember}
        </Button>
      </div>
      <p className="text-xs text-muted">{MEMORY.keptHere}</p>
      <div aria-live="polite">
        {known && (
          <div className="flex flex-wrap items-center gap-3 text-sm">
            <p className="min-w-0 wrap-anywhere">
              {MEMORY.known(shortName(known.statement), LEVELS[known.level]!, KINDS[known.kind])}
            </p>
            {known.level < 2 && (
              <Button type="button" size="sm" variant="outline" disabled={confirm.isPending} onClick={() => confirm.mutate(known.id)}>{MEMORY.confirm}</Button>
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
    <div role="search" aria-label={MEMORY.find} className="grid gap-3 sm:grid-cols-2 lg:grid-cols-[minmax(0,2fr)_repeat(3,minmax(0,1fr))]">
      <label className={label}>
        {MEMORY.search}
        <Input type="search" value={choice.words} onChange={(e) => set({ words: e.target.value })} autoComplete="off" />
      </label>
      <label className={label}>
        {MEMORY.where}
        <Select value={choice.project} onChange={(e) => set({ project: e.target.value })}>
          <option value="">{MEMORY.anyProject}</option>
          <option value={EVERYWHERE}>{MEMORY.everywhere}</option>
          {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </Select>
      </label>
      <label className={label}>
        {MEMORY.howSure}
        <Select value={choice.level} onChange={(e) => set({ level: e.target.value })}>
          <option value="">{MEMORY.any}</option>
          {LEVELS.map((name, level) => <option key={name} value={level}>{name}</option>)}
        </Select>
      </label>
      <label className={label}>
        {MEMORY.origin}
        <Select value={choice.origin} onChange={(e) => set({ origin: e.target.value })}>
          <option value="">{MEMORY.anywhere}</option>
          {Object.entries(ORIGINS).map(([origin, name]) => <option key={origin} value={origin}>{name}</option>)}
        </Select>
      </label>
      <label className="flex items-center gap-2 text-xs text-muted">
        <input type="checkbox" checked={choice.old} onChange={(e) => set({ old: e.target.checked })} className="accent-fg" />
        {MEMORY.alsoOld}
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
    setDone(MEMORY.forgotten(cleaned, answers));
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
            <Download /> {MEMORY.saveCopy}
          </Button>
        }
      >
        <span id="remembered">{MEMORY.remembered}</span>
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
        <ul aria-label={MEMORY.title} className="border-t border-line">
          {found.slice(0, shown).map((fact) => (
            <FactRow key={fact.id} fact={fact} projects={projects} onForget={() => setForgetting(fact)} onDone={() => changed(fact.id)} />
          ))}
        </ul>
      ) : (
        <p className="text-sm text-muted">{isFiltered(choice) ? MEMORY.noMatch : facts.length > 0 ? MEMORY.noneInUse : MEMORY.nothingYet}</p>
      )}
      {found.length > shown && (
        <Button variant="outline" onClick={() => setShown((n) => n + PAGE)}>
          {MEMORY.more(Math.min(PAGE, found.length - shown))}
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
      <ScreenHeader index="M" title={MEMORY.title} caption={MEMORY.caption} />
      {!live ? (
        <Empty icon={<Brain />} title={MEMORY.noRecording}>{MEMORY.noRecordingWhy}</Empty>
      ) : (
        <>
          <NewFact />
          <ErrorNote error={facts.error ?? projects.error} />
          {facts.isPending ? <Skeleton className="h-32" /> : facts.data && <FactList facts={facts.data} projects={projects.data ?? []} />}
          <LearnedSection />
        </>
      )}
    </div>
  );
}
