import { ProjectAlarm } from "@/components/learning-alarm";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link, useBlocker, useNavigate, useParams } from "@tanstack/react-router";
import { Archive, ArrowLeft, Files, Plus, Undo2 } from "lucide-react";
import { AlertDialog } from "radix-ui";
import { useState, type FormEvent } from "react";
import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import { AgentFolder } from "@/components/agent-folder";
import { keys, useCollections, useProject, useProjectCollections, useProjectConversations } from "@/api/queries";
import type { Collection, Project } from "@/api/types";
import { EraseProject } from "@/components/erase-project";
import { ResultsList } from "@/components/output/list";
import { Button } from "@/components/ui/button";
import { Input, Select, Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, SectionTitle, Skeleton } from "@/components/ui/misc";
import { allowsMore, changedFields, DEFAULT_PROJECT, GOAL_LIMIT, INSTRUCTIONS_LIMIT, NAME_LIMIT, privacyChoices, unsentFields, type ProjectDraft } from "@/lib/project";
import { cn, docsLabel, timeAgo } from "@/lib/utils";
import { useApp } from "@/state/app";
import { PROJECT_TEXT } from "@/text/project";
import { PROJECT_SCREEN_WORDS } from "@/text/project";

function useKeepProject() {
  const client = useQueryClient();
  return (project: Project) => {
    client.setQueryData(keys.project(project.id), project);
    return client.invalidateQueries({ queryKey: keys.projects, exact: true });
  };
}

function UnsavedGuard({ unsaved }: { unsaved: boolean }) {
  const leaving = useBlocker({ shouldBlockFn: () => unsaved, enableBeforeUnload: () => unsaved, withResolver: true });
  return (
    <AlertDialog.Root open={leaving.status === "blocked"} onOpenChange={(open) => !open && leaving.reset?.()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/60" />
        <AlertDialog.Content className="fixed left-1/2 top-[20vh] z-50 w-[min(420px,calc(100vw-32px))] -translate-x-1/2 border border-line-strong bg-bg p-5">
          <AlertDialog.Title className="text-base">{PROJECT_TEXT.leaveWithoutSaving}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-sm text-muted">{PROJECT_TEXT.yourChangesToThis}</AlertDialog.Description>
          <div className="mt-5 flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button variant="outline">{PROJECT_TEXT.stay}</Button>
            </AlertDialog.Cancel>
            <Button onClick={() => leaving.proceed?.()}>{PROJECT_TEXT.leaveWithoutSaving2}</Button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

function Details({ project }: { project: Project }) {
  const keep = useKeepProject();
  const [draft, setDraft] = useState<ProjectDraft>({});
  const save = useMutation({
    mutationFn: ({ changes }: { changes: ProjectDraft; sent: ProjectDraft }) => backend().updateProject(project.id, changes),
    onSuccess: (saved, { sent }) => {
      setDraft((now) => unsentFields(now, sent));
      return keep(saved);
    },
  });
  const shown = { ...project, ...draft };
  const changes = changedFields(project, draft);
  const changed = Object.keys(changes).length > 0;
  const archived = project.status === "archived";
  const edit = (next: ProjectDraft) => setDraft((now) => ({ ...now, ...next }));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (changed && shown.name.trim() && !save.isPending) save.mutate({ changes, sent: draft });
  };
  return (
    <form onSubmit={submit}>
      <UnsavedGuard unsaved={changed} />
      <fieldset disabled={archived} className="min-w-0 space-y-6">
        <label className="grid gap-1.5 text-xs text-muted">
          {PROJECT_TEXT.name}
          <Input value={shown.name} onChange={(e) => edit({ name: e.target.value })} maxLength={NAME_LIMIT} required autoComplete="off" />
        </label>
        {project.goal_held ? <Waiting field="Goal" /> : (
          <label className="grid gap-1.5 text-xs text-muted">
            {PROJECT_TEXT.goal}
            <Textarea value={shown.goal} onChange={(e) => edit({ goal: e.target.value })} maxLength={GOAL_LIMIT} rows={3} placeholder={PROJECT_TEXT.whatShouldComeOut} />
          </label>
        )}
        {project.instructions_held ? <Waiting field="Instructions" /> : (
          <div className="grid gap-1.5">
            <label htmlFor="instructions" className="text-xs text-muted">{PROJECT_TEXT.instructions}</label>
            <Textarea
              id="instructions"
              aria-describedby="instructions-help"
              value={shown.instructions}
              onChange={(e) => edit({ instructions: e.target.value })}
              maxLength={INSTRUCTIONS_LIMIT}
              rows={6}
              placeholder={PROJECT_TEXT.howShouldLumenWork}
            />
            <p id="instructions-help" className="text-xs text-muted">{PROJECT_TEXT.chatAndAgentTasks}</p>
          </div>
        )}
        <fieldset aria-describedby="privacy-help" className="min-w-0">
          <legend className="mb-1.5 text-xs text-muted">{PROJECT_TEXT.privacy}</legend>
          <div className="grid gap-2 sm:grid-cols-3">
            {privacyChoices(project.llm_policy).map((choice) => (
              <label
                key={choice.value}
                className={cn(
                  "flex cursor-pointer items-start gap-3 border p-3 transition-colors has-disabled:cursor-default has-focus-visible:outline has-focus-visible:outline-offset-2 has-focus-visible:outline-accent",
                  shown.llm_policy === choice.value ? "border-fg" : "border-line-strong hover:border-fg",
                )}
              >
                <input
                  type="radio"
                  name="privacy"
                  value={choice.value}
                  checked={shown.llm_policy === choice.value}
                  onChange={() => edit({ llm_policy: choice.value })}
                  className="mt-0.5 accent-fg"
                />
                <span>
                  <span className="block text-sm">{choice.label}</span>
                  <span className="mt-0.5 block text-xs text-muted">{choice.hint}</span>
                </span>
              </label>
            ))}
          </div>
          <p id="privacy-help" className="mt-2 text-xs text-muted">
            {PROJECT_TEXT.chatAgentTasksAnd}
          </p>
        </fieldset>
        <ErrorNote error={save.error} />
        {!archived && (
          <div className="flex flex-wrap items-center gap-3">
            <Button type="submit" disabled={!changed || !shown.name.trim() || save.isPending}>{PROJECT_TEXT.save}</Button>
            {changed && <Button type="button" variant="ghost" onClick={() => setDraft({})}>{PROJECT_TEXT.undoChanges}</Button>}
            <span role="status" className="text-xs text-muted">{changed ? PROJECT_TEXT.notSavedYet : save.isSuccess ? PROJECT_TEXT.saved : ""}</span>
          </div>
        )}
      </fieldset>
    </form>
  );
}

function Waiting({ field }: { field: "Goal" | "Instructions" }) {
  return (
    <div className="grid gap-1.5">
      <span className="text-xs text-muted">{field}</span>
      <p className="text-sm text-muted">{PROJECT_TEXT.importedTextForThis}</p>
    </div>
  );
}

function HeldImport({ project }: { project: Project }) {
  const keep = useKeepProject();
  const [read, setRead] = useState(false);
  const held = [
    { field: "goal" as const, label: PROJECT_SCREEN_WORDS.importedGoal, text: project.goal, held: project.goal_held },
    { field: "instructions" as const, label: PROJECT_SCREEN_WORDS.importedInstructions, text: project.instructions, held: project.instructions_held },
  ].filter((part) => part.held);
  const decide = useMutation({
    mutationFn: (accepted: boolean) =>
      backend().updateProject(project.id, accepted ? { accept_imported: true } : Object.fromEntries(held.map((part) => [part.field, ""]))),
    onSuccess: keep,
  });
  if (held.length === 0) return null;
  return (
    <section aria-labelledby="held-import" className="space-y-3 border border-line-strong p-4">
      <SectionTitle><span id="held-import">{PROJECT_TEXT.importedTextNotIn}</span></SectionTitle>
      <p className="text-sm text-muted">
        {PROJECT_TEXT.cameInImport(timeAgo(project.created_at))}
      </p>
      {held.map(({ label, text }) => (
        <div key={label}>
          <h3 className="text-xs text-muted">{label}</h3>
          <p className="mt-1 whitespace-pre-wrap border-l border-line-strong pl-3 text-sm wrap-anywhere">{text}</p>
        </div>
      ))}
      {project.status !== "archived" && (
        <>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={read} onChange={(e) => setRead(e.target.checked)} className="accent-fg" />
            {PROJECT_TEXT.iHaveReadAll}
          </label>
          <div className="flex flex-wrap gap-2">
            <Button size="sm" disabled={!read || decide.isPending} onClick={() => decide.mutate(true)}>{PROJECT_TEXT.accept}</Button>
            <Button size="sm" variant="outline" disabled={decide.isPending} onClick={() => decide.mutate(false)}>{PROJECT_TEXT.deleteThisText}</Button>
          </div>
        </>
      )}
      <ErrorNote error={decide.error} />
    </section>
  );
}

function ProjectFiles({ project }: { project: Project }) {
  const client = useQueryClient();
  const navigate = useNavigate();
  const setCollection = useApp((s) => s.setCollection);
  const linked = useProjectCollections(project.id);
  const collections = useCollections();
  const [picked, setPicked] = useState("");
  const refresh = () => client.invalidateQueries({ queryKey: keys.projectCollections(project.id) });
  const add = useMutation({
    mutationFn: (id: string) => backend().linkCollection(project.id, id),
    onSuccess: () => {
      setPicked("");
      return refresh();
    },
  });
  const remove = useMutation({ mutationFn: (id: string) => backend().unlinkCollection(project.id, id), onSuccess: refresh });
  const removeHidden = useMutation({ mutationFn: () => backend().unlinkHiddenCollections(project.id), onSuccess: refresh });
  const archived = project.status === "archived";
  const { collections: files, hidden } = linked.data ?? { collections: [], hidden: 0 };
  const inside = new Set(files.map((l) => l.collection.id));
  const outside = (collections.data ?? []).filter((c) => !inside.has(c.id));
  const others = outside.filter((c) => !allowsMore(c.llm_policy, project.llm_policy));
  const open = (collection: Collection) => {
    setCollection(collection.name);
    void navigate({ to: "/corpus" });
  };
  return (
    <section aria-labelledby="project-files" className="space-y-3">
      <SectionTitle><span id="project-files">{PROJECT_TEXT.files}</span></SectionTitle>
      <ErrorNote error={linked.error ?? collections.error} />
      {linked.isPending ? (
        <Skeleton className="h-20" />
      ) : files.length > 0 ? (
        <ul aria-label={PROJECT_TEXT.collectionsInThisProject} className="border-t border-line">
          {files.map(({ collection, display_name }) => (
            <li key={collection.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line py-2">
              <span className="min-w-0 flex-1 truncate text-sm">{display_name}</span>
              <span className="tabular text-xs text-muted">{collection.document_count.toLocaleString()} {docsLabel(collection.document_count)}</span>
              <span className="flex">
                <Button size="sm" variant="ghost" aria-label={PROJECT_TEXT.openNamed(display_name)} onClick={() => open(collection)}>{PROJECT_TEXT.open}</Button>
                {!archived && (
                  <Button size="sm" variant="ghost" aria-label={PROJECT_TEXT.removeFromProject(display_name)} disabled={remove.isPending} onClick={() => remove.mutate(collection.id)}>
                    {PROJECT_TEXT.remove}
                  </Button>
                )}
              </span>
            </li>
          ))}
        </ul>
      ) : (
        !linked.error && hidden === 0 && <p className="text-sm text-muted">{PROJECT_TEXT.noFilesInThis}</p>
      )}
      {hidden > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-sm text-muted">{hidden === 1 ? PROJECT_TEXT.n1MoreCollectionIs : PROJECT_SCREEN_WORDS.moreCollectionsAreHere(hidden)}</p>
          <Button size="sm" variant="ghost" aria-label={PROJECT_TEXT.removeWhatIMay} disabled={removeHidden.isPending} onClick={() => removeHidden.mutate()}>{PROJECT_TEXT.remove}</Button>
        </div>
      )}
      {!archived && others.length > 0 && (
        <form
          className="flex flex-wrap items-end gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (picked && !add.isPending) add.mutate(picked);
          }}
        >
          <label className="grid min-w-0 flex-1 gap-1.5 text-xs text-muted">
            {PROJECT_TEXT.addACollection}
            <Select value={picked} onChange={(e) => setPicked(e.target.value)}>
              <option value="">{PROJECT_TEXT.chooseOne}</option>
              {others.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
            </Select>
          </label>
          <Button type="submit" variant="outline" disabled={!picked || add.isPending}>{PROJECT_TEXT.add}</Button>
        </form>
      )}
      {!archived && others.length < outside.length && (
        <p className="text-xs text-muted">{PROJECT_TEXT.collectionsThatAllowMore}</p>
      )}
      <p className="text-xs text-muted">
        {inside.size > 0 && PROJECT_TEXT.removingKeepsFiles}
        {PROJECT_TEXT.addNewFilesOn} <Link to="/corpus" className="underline underline-offset-4 hover:text-fg">{PROJECT_TEXT.documents}</Link> {PROJECT_TEXT.screenEnd}
      </p>
      <ErrorNote error={add.error ?? remove.error ?? removeHidden.error} />
    </section>
  );
}

function ProjectConversations({ project }: { project: Project }) {
  const chat = useApp((s) => s.developerTools);
  const conversations = useProjectConversations(project.id, project.status);
  const startable = chat && project.status === "active";
  if (!conversations.error && !conversations.data?.length && !startable) return null;
  return (
    <section aria-labelledby="project-conversations" className="space-y-3">
      <SectionTitle><span id="project-conversations">{PROJECT_TEXT.conversations}</span></SectionTitle>
      <ErrorNote error={conversations.error} />
      <ul aria-label={PROJECT_TEXT.conversationsInThisProject} className="border-t border-line empty:hidden">
        {(conversations.data ?? []).map((c) => (
          <li key={c.id} className="flex items-baseline gap-3 border-b border-line py-2.5">
            {chat ? (
              <Link to="/chat" search={{ c: c.id, project: project.id }} className="min-w-0 flex-1 truncate text-sm hover:underline hover:underline-offset-4">{c.title || "Untitled"}</Link>
            ) : (
              <span className="min-w-0 flex-1 truncate text-sm">{c.title || "Untitled"}</span>
            )}
            <span className="text-xs text-muted">{timeAgo(c.updated_at)}</span>
          </li>
        ))}
      </ul>
      {startable && (
        <Button asChild variant="outline" size="sm">
          <Link to="/chat" search={{ project: project.id }}><Plus />{" "}{PROJECT_TEXT.newChat}</Link>
        </Button>
      )}
    </section>
  );
}

function ArchiveProject({ project }: { project: Project }) {
  const keep = useKeepProject();
  const navigate = useNavigate();
  const client = useQueryClient();
  const archived = project.status === "archived";
  const onErased = () => {
    void client.invalidateQueries({ queryKey: keys.projects, exact: true });
    return navigate({ to: "/projects" });
  };
  const move = useMutation({
    mutationFn: () => backend().updateProject(project.id, { status: archived ? "active" : "archived" }),
    onSuccess: keep,
  });
  if (project.id === DEFAULT_PROJECT) return null;
  return (
    <section aria-labelledby="project-archive" className="space-y-3">
      <SectionTitle><span id="project-archive">{PROJECT_TEXT.archive}</span></SectionTitle>
      <p className="text-xs text-muted">{archived ? PROJECT_TEXT.thisProjectIsArchived : PROJECT_TEXT.archivingTakesTheProject}</p>
      <Button variant="outline" size="sm" disabled={move.isPending} onClick={() => move.mutate()}>
        {archived ? <Undo2 /> : <Archive />} {archived ? PROJECT_TEXT.bringBack : PROJECT_TEXT.archiveProject}
      </Button>
      <ErrorNote error={move.error} />
      <p className="text-xs text-muted">{PROJECT_TEXT.erasingRemovesTheProject}</p>
      <EraseProject id={project.id} name={project.name} onGone={onErased} />
    </section>
  );
}

function ProjectPage({ id }: { id: string }) {
  const { data: project, error, isPending } = useProject(id);
  const missing = error instanceof ApiError && error.status === 404;
  return (
    <div className="mx-auto max-w-[1120px] space-y-8 px-4 py-6 sm:px-6">
      <Link to="/projects" className="inline-flex items-center gap-2 text-xs text-muted hover:text-fg">
        <ArrowLeft className="size-3.5" />{" "}{PROJECT_TEXT.allProjects}
      </Link>
      {project ? (
        <>
          <header className="flex flex-wrap items-baseline gap-x-4 gap-y-2 border-b border-line-strong pb-4">
            <h1 className="min-w-0 text-2xl font-light tracking-tight wrap-anywhere">{project.name}</h1>
            {project.status === "archived" && <span className="border border-line-strong px-1.5 py-0.5 text-xs text-muted">{PROJECT_TEXT.archived}</span>}
          </header>
          <ProjectAlarm project={project.id} />
          <HeldImport project={project} />
          <div className="grid gap-10 lg:grid-cols-[minmax(0,1fr)_340px]">
            <Details project={project} />
            <div className="min-w-0 space-y-10">
              <ProjectFiles project={project} />
              <AgentFolder project={project.id} />
              <ProjectConversations project={project} />
              <ResultsList project={project.id} />
              <ArchiveProject project={project} />
            </div>
          </div>
        </>
      ) : isPending ? (
        <Skeleton className="h-72" />
      ) : missing ? (
        <Empty icon={<Files />} title={PROJECT_TEXT.projectNotFound}>{PROJECT_TEXT.itMayHaveBeen}</Empty>
      ) : (
        <ErrorNote error={error} />
      )}
    </div>
  );
}

export default function ProjectScreen() {
  const { id = "" } = useParams({ strict: false });
  return <ProjectPage key={id} id={id} />;
}
