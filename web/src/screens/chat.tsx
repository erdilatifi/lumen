import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Bot, Download, PanelLeft } from "lucide-react";
import { Fragment, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { useAgentSettings, useAgentTasks, useStopAgentTask } from "@/api/agent";
import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import { announce, useConversation, useConversations, useConversationSync, useMessages } from "@/api/conversations";
import { keys, useCollection, useProject } from "@/api/queries";
import { AgentStart, AgentTaskCard } from "@/components/conversation/agent-task";
import { Composer } from "@/components/conversation/composer";
import { ConversationList } from "@/components/conversation/list";
import { AnswerMessage, QuestionMessage } from "@/components/conversation/message";
import { Beside } from "@/components/output/beside";
import { OutputView } from "@/components/output/output-view";
import { SaveAnswer } from "@/components/output/save";
import { Button } from "@/components/ui/button";
import { Empty, ErrorNote, Skeleton } from "@/components/ui/misc";
import { Sheet } from "@/components/ui/sheet";
import { answerText, fromStored, questionText, titleFrom, versionKey, visiblePath, type ChatMessage } from "@/lib/chat";
import { DEFAULT_PROJECT } from "@/lib/project";
import { fileName, save, toMarkdown } from "@/lib/chat-export";
import { startRun, stopRun, useRuns, withRun, type AnswerMode } from "@/lib/chat-runs";

const NEAR_THE_END = 120;
const NO_CHOICE = {};

export default function ChatScreen() {
  const { c: id, project, r: result, ask: prepared = "" } = useSearch({ from: "/chat" });
  const client = useQueryClient();
  const navigate = useNavigate();
  const { collection } = useCollection();
  const [title, setTitle] = useState("");
  const [listOpen, setListOpen] = useState(false);
  const [drafts, setDrafts] = useState<Record<string, string>>({ "": prepared });
  const [chosen, setChosen] = useState<Record<string, Record<string, string>>>({});
  const [mode, setMode] = useState<AnswerMode>("auto");
  const [tasking, setTasking] = useState<string>();
  const [memory, setMemory] = useState(false);
  const [keeping, setKeeping] = useState<{ id: string; text: string }>();
  const input = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const page = useRef<HTMLDivElement>(null);
  const followsEnd = useRef(true);
  const stopped = useRef(false);
  useConversationSync();

  const run = useRuns((s) => (id ? s.runs[id] : undefined));
  const writing = !!run?.active;
  const agent = useAgentSettings().data?.enabled;
  const tasks = useAgentTasks(id);
  const running = tasks.data?.find((t) => t.state === "running");
  const stopTask = useStopAgentTask();
  const conversation = useConversation(id);
  const messages = useMessages(id, writing);
  const inProject = conversation.data?.project_id ?? project;
  const { data: shownProject } = useProject(inProject === DEFAULT_PROJECT ? undefined : inProject);
  const archived = shownProject?.status === "archived";
  const list = useConversations(project, useDeferredValue(title), project && archived ? "archived" : "active");
  const gone = conversation.error instanceof ApiError && conversation.error.status === 404;

  const all = useMemo(() => withRun((messages.data ?? []).map(fromStored), run), [messages.data, run]);
  const choice = (id && chosen[id]) || NO_CHOICE;
  const path = useMemo(() => visiblePath(all, choice), [all, choice]);

  useEffect(() => {
    followsEnd.current = true;
    input.current?.focus();
  }, [id]);
  useEffect(() => {
    if (followsEnd.current) end.current?.scrollIntoView({ block: "end" });
  }, [path]);

  const open = (c: string | undefined) => {
    setListOpen(false);
    void navigate({ to: "/chat", search: { c, project } });
    if (!c) input.current?.focus();
  };

  const showResult = (r: string | undefined) => void navigate({ to: "/chat", search: { c: id, project, r } });

  const send = (conversationId: string, query: string, parentId: string | null, again?: ChatMessage) => {
    followsEnd.current = true;
    input.current?.focus();
    setChosen((all) => ({ ...all, [conversationId]: {} }));
    void startRun(client, conversationId, { query, mode, parentId, memory, again, stored: messages.data?.length ?? 0 });
  };

  const start = useMutation({
    mutationFn: (query: string) => backend().createConversation(titleFrom(query), project),
    onMutate: () => {
      stopped.current = false;
    },
    onSuccess: async (created, query) => {
      if (stopped.current) {
        await backend().deleteConversation(created.id);
        return;
      }
      setDrafts((all) => ({ ...all, "": "" }));
      announce(client, created.id);
      send(created.id, query, null);
      open(created.id);
    },
  });

  const ask = (query: string) => {
    if (!id) return start.mutate(query);
    setDrafts((all) => ({ ...all, [id]: "" }));
    const stored = new Set(messages.data?.map((m) => m.id));
    const last = path.findLast((s) => stored.has(s.message.id));
    send(id, query, last?.message.id ?? null);
  };

  const stopRunning = stopTask.mutate;
  const runningId = running?.id;
  const stop = useCallback(() => {
    if (runningId) stopRunning(runningId);
    else if (id) stopRun(id);
    else stopped.current = true;
  }, [id, runningId, stopRunning]);

  const draft = drafts[id ?? ""] ?? "";
  const prepare = useMutation({
    mutationFn: () => backend().createConversation(titleFrom(draft.trim()), project),
    onSuccess: (created) => {
      setDrafts((all) => ({ ...all, "": "", [created.id]: draft }));
      setTasking(created.id);
      announce(client, created.id);
      open(created.id);
    },
  });
  const startingTask = !!id && tasking === id && !running;

  const exported = useMutation({
    mutationFn: async () => {
      const shown = path.map((s) => s.message);
      const ids = shown.flatMap((m) => m.trace_ids);
      const traces = await Promise.all(
        ids.map((t) => client.fetchQuery({ queryKey: keys.trace(t), queryFn: () => backend().trace(t) }).then((found) => [t, found] as const, () => [t, undefined] as const)),
      );
      const name = conversation.data?.title ?? "";
      save(fileName(name), toMarkdown(name, shown, Object.fromEntries(traces)));
    },
  });

  if (backend().mode === "replay") {
    return (
      <div className="p-6">
        <Empty title="Chats need a running Lumen">These are recorded examples, and nothing can be added to them.</Empty>
      </div>
    );
  }

  const chats = (
    <ConversationList
      conversations={list.data ?? []}
      loading={list.isLoading}
      error={list.error}
      active={id}
      title={title}
      onTitle={setTitle}
      onOpen={open}
      onNew={() => open(undefined)}
      onDeleted={(deleted) => {
        stopRun(deleted);
        if (deleted === id) open(undefined);
      }}
    />
  );
  const last = path.at(-1)?.message;
  const spoken = !last || last.role === "user" ? "" : last.status === "streaming" ? "Lumen is writing an answer." : last.status === "done" ? "The answer is ready." : "The answer was not finished.";

  return (
    <div className="flex h-full">
      <aside className="hidden w-64 shrink-0 border-r border-line bg-bg/70 lg:block">{chats}</aside>
      <Sheet open={listOpen} onOpenChange={setListOpen} title="Chats" description="Open, rename or delete a chat" className="max-w-sm">
        {chats}
      </Sheet>
      <section aria-label="Chat" className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-11 shrink-0 items-center gap-2 border-b border-line bg-bg/70 px-3 sm:px-5">
          <Button size="sm" variant="ghost" className="lg:hidden" onClick={() => setListOpen(true)}><PanelLeft /> Chats</Button>
          <h1 className="min-w-0 flex-1 truncate text-sm font-medium">
            {conversation.data?.title || (id ? "Untitled chat" : "New chat")}
            {shownProject && <span className="ml-2 font-normal text-faint">in {shownProject.name}</span>}
          </h1>
          {id && path.length > 0 && (
            <Button size="sm" variant="ghost" disabled={writing || exported.isPending} onClick={() => exported.mutate()} aria-label="Save this chat as a file"><Download /> <span className="hidden sm:inline">Save as file</span></Button>
          )}
        </header>
        <div
          ref={page}
          onScroll={(e) => {
            const at = e.currentTarget;
            followsEnd.current = at.scrollHeight - at.scrollTop - at.clientHeight < NEAR_THE_END;
          }}
          className="min-h-0 flex-1 overflow-y-auto"
        >
          <div className="mx-auto max-w-3xl space-y-7 px-4 py-6 sm:px-6">
            {id && messages.isLoading && !run && <Skeleton className="h-32" />}
            {gone ? (
              <Empty title="This chat is not here">
                <p>It was deleted, or it belongs to someone else.</p>
                <Button size="sm" variant="outline" className="mt-3" onClick={() => open(undefined)}>New chat</Button>
              </Empty>
            ) : (
              <ErrorNote error={messages.error} />
            )}
            {!id && (
              <div className="pt-[12vh]">
                <p className="text-[1.375rem] tracking-tight">What do you want to know?</p>
                <p className="mt-2 max-w-md text-sm leading-6 text-muted">Lumen looks in your files first and shows where each part of an answer comes from. What comes from the AI model alone is marked as not checked.</p>
              </div>
            )}
            {!gone &&
              path.map((step, i) => {
                const { message } = step;
                const choose = (version: string) => {
                  followsEnd.current = false;
                  setChosen((all) => ({ ...all, [id!]: { ...choice, [versionKey(message)]: version } }));
                };
                const from = message.imported && !path[i - 1]?.message.imported && <p className="label-mono -mb-4 text-muted">From an imported project file</p>;
                if (message.role === "user") {
                  return (
                    <Fragment key={versionKey(message)}>
                      {from}
                      <QuestionMessage step={step} busy={writing || archived || !!running} onChoose={choose} onEdit={(text) => send(id!, text, versionKey(message))} />
                    </Fragment>
                  );
                }
                const question = path[i - 1]?.message;
                const again = () => {
                  if (!question) return;
                  if (question.id === "asked") send(id!, questionText(question), question.parent_id);
                  else send(id!, questionText(question), question.id, question);
                };
                const task = tasks.data?.find((t) => t.answer_id === message.id);
                const here = message.status !== "streaming" || !!task || (writing && message.id === run.answer.id);
                return (
                  <Fragment key={message.id}>
                    {from}
                    {task && <AgentTaskCard task={task} />}
                    <AnswerMessage step={step} here={here} busy={writing || archived || !!running} onChoose={choose} onAgain={again} onKeep={archived ? undefined : () => setKeeping({ id: message.id, text: answerText(message) })} />
                  </Fragment>
                );
              })}
            <ErrorNote error={start.error ?? prepare.error ?? stopTask.error ?? exported.error} />
            <div ref={end} />
          </div>
        </div>
        <p role="status" className="sr-only">{spoken}</p>
        {archived && !gone && (
          <p className="shrink-0 border-t border-line px-3 py-4 text-center text-sm text-muted sm:px-6">This project is archived. Bring it back to ask in it again.</p>
        )}
        {!gone && !archived && (
          <div className="shrink-0 px-3 pb-3 sm:px-6">
            <div className="mx-auto max-w-3xl">
              {startingTask && inProject && (
                <AgentStart
                  key={id}
                  conversation={id}
                  project={inProject}
                  text={draft.trim()}
                  onStarted={() => {
                    setTasking(undefined);
                    setDrafts((all) => ({ ...all, [id]: "" }));
                  }}
                  onClose={() => setTasking(undefined)}
                />
              )}
              {agent && !startingTask && !running && !writing && (
                <Button size="sm" variant="ghost" className="mb-1" disabled={(!id && !draft.trim()) || prepare.isPending} onClick={() => (id ? setTasking(id) : prepare.mutate())}>
                  <Bot /> Run as an agent task
                </Button>
              )}
              <Composer
                key={id ?? ""}
                project={inProject}
                collection={collection?.id}
                draft={draft}
                onDraft={(text) => setDrafts((all) => ({ ...all, [id ?? ""]: text }))}
                mode={mode}
                onMode={setMode}
                memory={memory}
                onMemory={setMemory}
                writing={writing || start.isPending || !!running}
                onAsk={ask}
                onStop={stop}
                inputRef={input}
              />
            </div>
          </div>
        )}
      </section>
      <Beside open={!!result} onClose={() => showResult(undefined)}>
        {result && (
          <div className="p-4">
            <OutputView key={result} id={result} beside readOnly={archived} onBack={() => showResult(undefined)} />
          </div>
        )}
      </Beside>
      {keeping && (
        <SaveAnswer open onOpenChange={(open) => !open && setKeeping(undefined)} message={keeping.id} text={keeping.text} project={inProject} onSaved={showResult} />
      )}
    </div>
  );
}
