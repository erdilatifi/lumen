import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, FolderPlus, Pause, Play, RotateCw, Trash2 } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys, useBackgroundWork, useCollection, useFolderFiles, useFolders } from "@/api/queries";
import type { ConnectedFolder, FileState, FolderEstimate } from "@/api/types";
import { HelpTopicLink } from "@/components/help-topic-link";
import { CreateCollection } from "@/components/create-collection";
import { IngestProgress } from "@/components/ingest-progress";
import { Badge, type Tone } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Empty, ErrorNote, Figure, ScreenHeader, SectionTitle, Skeleton, Stat } from "@/components/ui/misc";
import { UploadDrop } from "@/components/upload-drop";
import { cn, filesLabel, fileSize, roughTime, timeAgo } from "@/lib/utils";
import { KNOWLEDGE_TEXT } from "@/text/knowledge";
import { KNOWLEDGE_WORDS } from "@/text/knowledge";

const STATES: Record<ConnectedFolder["state"], { label: string; tone: Tone; again: string }> = {
  reading: { label: KNOWLEDGE_WORDS.reading, tone: "dense", again: KNOWLEDGE_WORDS.checkAgain },
  ready: { label: KNOWLEDGE_WORDS.upToDate, tone: "neutral", again: KNOWLEDGE_WORDS.checkAgain },
  stopped: { label: KNOWLEDGE_WORDS.stopped, tone: "partial", again: "Continue" },
  not_reachable: { label: KNOWLEDGE_WORDS.notReachable, tone: "partial", again: KNOWLEDGE_WORDS.tryAgain },
};

const UNREAD: Record<FileState, string> = { partial: "partly read", skipped: "skipped", failed: "failed" };

const UNREAD_STATES: FileState[] = ["failed", "partial", "skipped"];

const readable = (folder: ConnectedFolder) => folder.counts.ok + folder.counts.partial;

function Estimate({ estimate }: { estimate: FolderEstimate }) {
  const { files, bytes, seconds, left_out } = estimate;
  const leftOut = left_out.reduce((sum, group) => sum + group.count, 0);
  return (
    <>
      <p className="break-all font-mono text-xs text-muted">{estimate.location}</p>
      {files === 0 ? (
        <p>{KNOWLEDGE_TEXT.thereIsNoFile}</p>
      ) : (
        <dl className="flex flex-wrap gap-x-10 gap-y-3">
          <Figure label={KNOWLEDGE_TEXT.filesToRead} value={files.toLocaleString()} />
          <Figure label={KNOWLEDGE_TEXT.size} value={fileSize(bytes)} />
          <Figure label={KNOWLEDGE_TEXT.timeOnThisComputer} value={seconds == null ? "not known" : roughTime(seconds)} />
        </dl>
      )}
      {leftOut > 0 && (
        <div>
          <p className="text-muted">{KNOWLEDGE_TEXT.willBeSkipped(filesLabel(leftOut))}</p>
          <ul className="mt-2 max-h-60 divide-y divide-line overflow-y-auto border border-line text-xs" tabIndex={0} aria-label={KNOWLEDGE_TEXT.whatWillBeSkipped}>
            {left_out.map((group) => (
              <li key={group.reason} className="px-3 py-2">
                <p><span className="tabular font-mono">{group.count.toLocaleString()}</span> · {group.reason}</p>
                <p className="mt-0.5 break-all font-mono text-faint">
                  {group.examples.join(", ")}
                  {group.count > group.examples.length && " …"}
                </p>
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}

function AddFolder({ collection }: { collection: string }) {
  const client = useQueryClient();
  const [path, setPath] = useState("");
  const estimate = useMutation({ mutationFn: (location: string) => backend().estimateFolder(collection, location) });
  const add = useMutation({
    mutationFn: (location: string) => backend().addFolder(collection, location),
    onSuccess: () => {
      setPath("");
      estimate.reset();
      return client.invalidateQueries({ queryKey: keys.folders(collection) });
    },
  });
  const typed = path.trim();
  const change = (value: string) => {
    setPath(value);
    estimate.reset();
    add.reset();
  };
  const choose = async () => {
    const chosen = await window.lumenChooseFolder?.();
    if (!chosen) return;
    change(chosen);
    estimate.mutate(chosen);
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (typed) estimate.mutate(typed);
  };
  return (
    <div className="space-y-3 text-sm">
      <form onSubmit={submit} className="flex flex-wrap gap-2">
        <Input
          aria-label={KNOWLEDGE_TEXT.folderToAdd}
          placeholder={KNOWLEDGE_TEXT.fullPathOfA}
          value={path}
          onChange={(e) => change(e.target.value)}
          className="min-w-0 flex-1 basis-60 font-mono"
        />
        {window.lumenChooseFolder && (
          <Button type="button" variant="outline" onClick={choose}>
            <FolderOpen />{" "}{KNOWLEDGE_TEXT.chooseFolder}
          </Button>
        )}
        <Button type="submit" variant="outline" disabled={!typed || estimate.isPending}>
          <FolderPlus /> {estimate.isPending ? KNOWLEDGE_TEXT.looking : KNOWLEDGE_TEXT.lookAtFolder}
        </Button>
      </form>
      <p className="text-xs text-muted">{KNOWLEDGE_TEXT.lumenOnlyReadsThe}</p>
      {estimate.data && (
        <div role="status" className="space-y-4 border border-line-strong p-4">
          <Estimate estimate={estimate.data} />
          <div className="flex gap-2">
            {estimate.data.files > 0 && (
              <Button autoFocus size="sm" onClick={() => add.mutate(estimate.data.location)} disabled={add.isPending}>{KNOWLEDGE_TEXT.startReading}</Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => change("")}>{KNOWLEDGE_TEXT.cancel}</Button>
          </div>
        </div>
      )}
      <ErrorNote error={estimate.error ?? add.error} />
    </div>
  );
}

function UnreadFiles({ folder, state, again }: { folder: ConnectedFolder; state: FileState; again?: (path: string) => void }) {
  const files = useFolderFiles(folder, state);
  const list = files.data?.pages.flat() ?? [];
  if (files.isLoading) return <Skeleton className="h-16" />;
  return (
    <div className="space-y-2">
      <ul className="max-h-96 divide-y divide-line overflow-y-auto border border-line">
        {list.map((file) => (
          <li key={file.path} className="flex items-center gap-3 px-3 py-2 text-xs">
            <div className="min-w-0 flex-1">
              <p className="break-all font-mono">{file.path}</p>
              <p className="mt-0.5 text-muted">{file.reason}</p>
            </div>
            {again && <Button size="sm" variant="outline" aria-label={KNOWLEDGE_TEXT.tryAgainFile(file.path)} onClick={() => again(file.path)}>{KNOWLEDGE_TEXT.tryAgain}</Button>}
          </li>
        ))}
      </ul>
      {files.hasNextPage && (
        <Button size="sm" variant="ghost" onClick={() => files.fetchNextPage()} disabled={files.isFetchingNextPage}>{KNOWLEDGE_TEXT.showMore}</Button>
      )}
      <ErrorNote error={files.error} />
    </div>
  );
}

function Progress({ folder }: { folder: ConnectedFolder }) {
  const { done, total } = folder.reading ?? { done: 0, total: 0 };
  const usable = readable(folder);
  return (
    <div className="space-y-2">
      <div
        role="progressbar"
        aria-label={KNOWLEDGE_TEXT.reading(folder.name)}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={done}
        className="segments h-1 overflow-hidden bg-raised"
      >
        <div className="h-full bg-dense transition-[width]" style={{ width: `${total ? (done / total) * 100 : 0}%` }} />
      </div>
      <p className="text-muted">
        {total ? `${done.toLocaleString()} of ${filesLabel(total)} checked.` : KNOWLEDGE_TEXT.lookingForNewAnd}
        {usable > 0 && KNOWLEDGE_WORDS.youCanAlreadyAsk(filesLabel(usable))}
      </p>
    </div>
  );
}

function Folder({ folder }: { folder: ConnectedFolder }) {
  const client = useQueryClient();
  const [open, setOpen] = useState<FileState | null>(null);
  const [removing, setRemoving] = useState(false);
  const removeButton = useRef<HTMLButtonElement>(null);
  const keep = () => {
    setRemoving(false);
    removeButton.current?.focus();
  };
  const refresh = () => client.invalidateQueries({ queryKey: keys.folders(folder.collection_id) });
  const sync = useMutation({ mutationFn: (path?: string) => backend().syncFolder(folder.id, path), onSuccess: refresh });
  const remove = useMutation({ mutationFn: () => backend().removeFolder(folder.id), onSuccess: refresh });
  const usable = readable(folder);
  useEffect(() => {
    void client.invalidateQueries({ queryKey: keys.collections });
    void client.invalidateQueries({ queryKey: keys.documents(folder.collection_id) });
    return () => {
      void client.invalidateQueries({ queryKey: keys.collections });
    };
  }, [client, folder.collection_id, usable]);
  const { label, tone, again } = STATES[folder.state];
  const busy = folder.state === "reading" || sync.isPending;
  const manages = folder.location != null;
  const unread = UNREAD_STATES.filter((state) => folder.counts[state] > 0);
  const shown = open && folder.counts[open] > 0 ? open : null;
  return (
    <Card>
      <CardHeader className="flex-wrap gap-2">
        <div className="min-w-0">
          <h3 className="flex flex-wrap items-center gap-2 text-sm font-medium">
            <span className="break-all">{folder.name}</span> <Badge tone={tone}>{label}</Badge>
          </h3>
          {folder.location && <p className="mt-1 break-all font-mono text-[0.6875rem] text-faint">{folder.location}</p>}
        </div>
        {manages && (
          <div className="flex gap-2">
            <Button size="sm" variant="outline" onClick={() => sync.mutate(undefined)} disabled={busy}><RotateCw /> {again}</Button>
            <Button ref={removeButton} size="sm" variant="ghost" onClick={() => setRemoving(true)} aria-label={KNOWLEDGE_TEXT.remove(folder.name)}><Trash2 /></Button>
          </div>
        )}
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        {folder.state === "reading" && <Progress folder={folder} />}
        {folder.state === "not_reachable" && (
          <p>{KNOWLEDGE_TEXT.lumenCannotReachThis}</p>
        )}
        {folder.state === "stopped" && (
          <p>
            {KNOWLEDGE_TEXT.stoppedEarly}
            {folder.problem && <span className="block break-words text-muted">{KNOWLEDGE_TEXT.reason(folder.problem)}</span>}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
          <span>{KNOWLEDGE_TEXT.filesRead(filesLabel(folder.counts.ok))}</span>
          {unread.map((state) => (
            <button
              key={state}
              type="button"
              aria-expanded={shown === state}
              onClick={() => setOpen(shown === state ? null : state)}
              className={cn("rounded-sm border border-line px-2 py-1 hover:border-line-strong hover:text-fg", shown === state && "border-line-strong bg-raised text-fg")}
            >
              {folder.counts[state].toLocaleString()} {UNREAD[state]}
            </button>
          ))}
          <span className="ml-auto">{folder.last_sync_at ? KNOWLEDGE_WORDS.lastUpdate(timeAgo(folder.last_sync_at)) : KNOWLEDGE_TEXT.notFinishedYet}</span>
        </div>
        {shown && <UnreadFiles key={shown} folder={folder} state={shown} again={manages && !busy ? sync.mutate : undefined} />}
        {removing && (
          <div className="space-y-2 border border-line-strong p-3">
            <p>{KNOWLEDGE_TEXT.removeThisFolderFrom}</p>
            <div className="flex gap-2">
              <Button size="sm" variant="danger" onClick={() => remove.mutate()} disabled={remove.isPending}>{KNOWLEDGE_TEXT.removeFolder}</Button>
              <Button autoFocus size="sm" variant="ghost" onClick={keep}>{KNOWLEDGE_TEXT.keepIt}</Button>
            </div>
          </div>
        )}
        <ErrorNote error={sync.error ?? remove.error} />
      </CardBody>
    </Card>
  );
}

function Folders({ collection }: { collection: string }) {
  const folders = useFolders(collection);
  if (folders.isLoading) return <Skeleton className="h-32" />;
  if (!folders.data) return <ErrorNote error={folders.error} />;
  if (folders.data.length === 0) {
    return <Empty icon={<FolderOpen />} title={KNOWLEDGE_TEXT.noFoldersYet}>{KNOWLEDGE_TEXT.addAFolderAbove}</Empty>;
  }
  return (
    <div className="space-y-3">
      {folders.data.map((folder) => <Folder key={folder.id} folder={folder} />)}
      <ErrorNote error={folders.error} />
    </div>
  );
}

function BackgroundChecks() {
  const client = useQueryClient();
  const work = useBackgroundWork();
  const pause = useMutation({
    mutationFn: (paused: boolean) => backend().pauseBackgroundWork(paused),
    onSuccess: (now) => client.setQueryData(keys.backgroundWork, now),
  });
  if (!work.data) return null;
  const { paused } = work.data;
  return (
    <div className="mb-3 space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-3 text-sm text-muted">
        <p>
          {paused
            ? KNOWLEDGE_TEXT.backgroundChecksArePaused
            : KNOWLEDGE_TEXT.lumenChecksYourFolders}
        </p>
        <Button size="sm" variant="ghost" onClick={() => pause.mutate(!paused)} disabled={pause.isPending}>
          {paused ? <><Play /> Resume</> : <><Pause /> Pause</>}
        </Button>
      </div>
      <ErrorNote error={pause.error} />
    </div>
  );
}

export default function KnowledgeScreen() {
  const { collection, isLoading, error } = useCollection();
  const live = backend().mode === "live";
  return (
    <div className="mx-auto max-w-[1080px] space-y-8 px-4 py-6 sm:px-6">
      <ScreenHeader index="02" title={KNOWLEDGE_TEXT.knowledge} caption={KNOWLEDGE_TEXT.theFoldersLumenReads}>
        {collection && <Stat label={KNOWLEDGE_TEXT.documents} value={collection.document_count.toLocaleString()} />}
      </ScreenHeader>
      <ErrorNote error={error} />
      {!live ? (
        <Empty icon={<FolderOpen />} title={KNOWLEDGE_TEXT.notPartOfThe}>{KNOWLEDGE_TEXT.foldersCanBeAdded}</Empty>
      ) : isLoading ? (
        <Skeleton className="h-24" />
      ) : (
        <>
          {collection ? (
            <div key={collection.id} className="space-y-8">
              <section>
                <SectionTitle>{KNOWLEDGE_TEXT.addAFolder}</SectionTitle>
                <p className="mb-3 text-xs text-muted"><HelpTopicLink topic="connect">{KNOWLEDGE_TEXT.howConnectingAFolder}</HelpTopicLink></p>
                <AddFolder collection={collection.id} />
              </section>
              <section>
                <SectionTitle>{KNOWLEDGE_TEXT.foldersIn(collection.name)}</SectionTitle>
                <BackgroundChecks />
                <Folders collection={collection.id} />
              </section>
              <section>
                <SectionTitle>{KNOWLEDGE_TEXT.addSingleFiles}</SectionTitle>
                <div className="grid gap-6 md:grid-cols-2">
                  <UploadDrop collection={collection.id} />
                  <IngestProgress empty={KNOWLEDGE_WORDS.noFilesAddedThis} />
                </div>
              </section>
            </div>
          ) : (
            !error && <Empty icon={<FolderOpen />} title={KNOWLEDGE_TEXT.noCollectionYet}>{KNOWLEDGE_TEXT.aCollectionHoldsFolders}</Empty>
          )}
          <section>
            <SectionTitle>{KNOWLEDGE_TEXT.newCollection}</SectionTitle>
            <CreateCollection />
          </section>
        </>
      )}
    </div>
  );
}
