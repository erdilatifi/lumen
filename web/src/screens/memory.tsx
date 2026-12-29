import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Brain, Download, Plus } from "lucide-react";
import { AlertDialog } from "radix-ui";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys, useFacts, useProjects } from "@/api/queries";
import type { CorrectFact, Fact, Project } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input, Select, Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, SectionTitle, Skeleton } from "@/components/ui/misc";
import { chosenFacts, countLine, EVERYWHERE, factProblem, isFiltered, KINDS, LEVELS, NO_CHOICE, ORIGINS, shortName, STATEMENT_LIMIT, STATUSES, type FactChoice } from "@/lib/facts";
import { timeAgo } from "@/lib/utils";

const PAGE = 50;
const label = "grid min-w-0 gap-1.5 text-xs text-muted";

type RowAction = "change" | "forget";
const buttonId = (action: RowAction, fact: string) => `${action}-${fact}`;

function useRefreshFacts() {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: keys.facts });
}

async function saveCopy() {
  const url = URL.createObjectURL(new Blob([JSON.stringify(await backend().exportFacts(), null, 2)], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "lumen-memory.json";
  link.click();
  URL.revokeObjectURL(url);
}

function KindOptions() {
  return Object.entries(KINDS).map(([value, name]) => <option key={value} value={value}>{name}</option>);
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
      <p className="text-xs text-muted">Kept on this computer. Answers do not use it yet.</p>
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

function ChangeFact({ fact, projects, onClose }: { fact: Fact; projects: Project[]; onClose: () => void }) {
  const refresh = useRefreshFacts();
  const [statement, setStatement] = useState(fact.statement);
  const [kind, setKind] = useState(fact.kind);
  const [project, setProject] = useState(fact.project_id ?? "");
  const changes: CorrectFact = {
    ...(statement.trim() === fact.statement ? {} : { statement: statement.trim() }),
    ...(kind === fact.kind ? {} : { kind }),
    ...(project === (fact.project_id ?? "") ? {} : { project_id: project || null }),
  };
  const save = useMutation({
    mutationFn: () => backend().correctFact(fact.id, changes),
    onSuccess: async () => {
      onClose();
      await refresh();
    },
  });
  const ready = statement.trim() !== "" && Object.keys(changes).length > 0;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (ready && !save.isPending) save.mutate();
  };
  return (
    <form aria-label={`Change: ${shortName(fact.statement)}`} onSubmit={submit} className="mt-3 space-y-3">
      <label className={label}>
        Text
        <Textarea autoFocus value={statement} onChange={(e) => setStatement(e.target.value)} maxLength={STATEMENT_LIMIT} rows={3} />
      </label>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className={label}>
          Kind
          <Select value={kind} onChange={(e) => setKind(e.target.value as Fact["kind"])}>
            <KindOptions />
          </Select>
        </label>
        <label className={label}>
          Counts in
          <Select value={project} onChange={(e) => setProject(e.target.value)}>
            <option value="">Everywhere</option>
            {projects.filter((p) => p.status === "active" || p.id === fact.project_id).map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </Select>
        </label>
      </div>
      <p className="text-xs text-muted">New text counts as confirmed by you. The old text is not kept.</p>
      <ErrorNote error={factProblem(save.error)} />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={!ready || save.isPending}>Save</Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>Cancel</Button>
      </div>
    </form>
  );
}

function FactRow({ fact, projects, onForget, onDone }: { fact: Fact; projects: Project[]; onForget: () => void; onDone: () => void }) {
  const refresh = useRefreshFacts();
  const [changing, setChanging] = useState(false);
  const keep = useMutation({
    mutationFn: () => (fact.status === "expired" ? backend().correctFact(fact.id, { expires_at: null }) : backend().confirmFact(fact.id)),
    onSuccess: () => {
      onDone();
      return refresh();
    },
  });
  const name = shortName(fact.statement);
  const place = fact.project_id ? (projects.find((p) => p.id === fact.project_id)?.name ?? "A project") : "Everywhere";
  const close = () => {
    setChanging(false);
    onDone();
  };
  return (
    <li className="border-b border-line px-3 py-3">
      <div className="flex flex-wrap items-start gap-x-4 gap-y-2">
        <div className="min-w-0 flex-1 basis-64">
          <p className="text-[0.9375rem] whitespace-pre-wrap wrap-anywhere">{fact.statement}</p>
          <p className="mt-1 text-xs text-muted">
            {[...(fact.status === "active" ? [] : [STATUSES[fact.status]]), LEVELS[fact.level], KINDS[fact.kind], place, `From: ${ORIGINS[fact.origin].toLowerCase()}`, ...(fact.local_only ? ["Stays on this computer"] : []), timeAgo(fact.updated_at)].join(" · ")}
          </p>
        </div>
        <div className="flex">
          {fact.status === "active" && fact.level < 2 && (
            <Button size="sm" variant="outline" aria-label={`Confirm: ${name}`} disabled={keep.isPending} onClick={() => keep.mutate()}>Confirm</Button>
          )}
          {fact.status === "expired" && (
            <Button size="sm" variant="outline" aria-label={`Use again: ${name}`} disabled={keep.isPending} onClick={() => keep.mutate()}>Use again</Button>
          )}
          {(fact.status === "active" || fact.status === "expired") && (
            <Button id={buttonId("change", fact.id)} size="sm" variant="ghost" aria-label={`Change: ${name}`} aria-expanded={changing} onClick={() => (changing ? close() : setChanging(true))}>Change</Button>
          )}
          <Button id={buttonId("forget", fact.id)} size="sm" variant="ghost" aria-label={`Forget: ${name}`} onClick={onForget}>Forget</Button>
        </div>
      </div>
      <ErrorNote error={factProblem(keep.error)} />
      {changing && <ChangeFact fact={fact} projects={projects} onClose={close} />}
    </li>
  );
}

function ForgetDialog({ fact, onClose, onForgotten, onClosed }: { fact: Fact; onClose: () => void; onForgotten: (cleaned: boolean) => void; onClosed: () => void }) {
  const refresh = useRefreshFacts();
  const forget = useMutation({
    mutationFn: () => backend().forgetFact(fact.id),
    onSuccess: async ({ log_cleaned }) => {
      await refresh();
      onForgotten(log_cleaned);
    },
  });
  return (
    <AlertDialog.Root open onOpenChange={(open) => !open && !forget.isPending && onClose()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
        <AlertDialog.Content
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            onClosed();
          }}
          className="fixed left-1/2 top-[20vh] z-50 w-[min(460px,calc(100vw-32px))] -translate-x-1/2 border border-line-strong bg-bg p-5"
        >
          <AlertDialog.Title className="text-base">Forget this?</AlertDialog.Title>
          <p className="mt-2 max-h-40 overflow-y-auto border-l border-line-strong pl-3 text-sm wrap-anywhere">{fact.statement}</p>
          <AlertDialog.Description className="mt-3 text-sm text-muted">
            It is removed for good, together with what it replaced. {[...fact.statement].length < 8 ? "It is so short that its words are only taken out of the message it came from." : "Its words are taken out of the chats of whoever saved it."} Documents, saved results, answers asked outside a chat and backups made before now still hold them.
          </AlertDialog.Description>
          <ErrorNote error={factProblem(forget.error)} />
          <div className="mt-5 flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button variant="outline">Keep it</Button>
            </AlertDialog.Cancel>
            <Button variant="danger" disabled={forget.isPending} onClick={() => forget.mutate()}>Forget</Button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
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
  const forgotten = (cleaned: boolean) => {
    leaving.current = forgetting?.id ?? null;
    setForgetting(null);
    setDone(cleaned ? "Forgotten." : "Forgotten. Another program is using the data, so the last copy goes when Lumen is closed.");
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
