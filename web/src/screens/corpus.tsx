import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useSearch } from "@tanstack/react-router";
import { Check, Database, FileText, FolderGit2, Plus, Radar, Search } from "lucide-react";
import { useMemo, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys, useCollection, useDocument, useDocuments, useGaps, useIndexes, useJobs, usePipelines } from "@/api/queries";
import { ChunkViewer } from "@/components/chunk-viewer";
import { UploadDrop } from "@/components/upload-drop";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Select, Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { jobSummary } from "@/lib/upload";
import { policyName, timeAgo } from "@/lib/utils";
import { useApp } from "@/state/app";

const policyHint: Record<string, string> = {
  local_only: "never sent to online AI services",
  remote_allowed: "online AI services allowed",
  ask_each_time: "not sent to online AI services without asking",
  no_llm: "never sent to an AI model that writes answers",
};

function CreateCollection() {
  const client = useQueryClient();
  const setCollection = useApp((s) => s.setCollection);
  const [name, setName] = useState("");
  const [policy, setPolicy] = useState("local_only");
  const create = useMutation({
    mutationFn: () => backend().createCollection(name.trim(), policy),
    onSuccess: (c) => {
      client.invalidateQueries({ queryKey: keys.collections });
      setCollection(c.name);
      setName("");
    },
  });
  return (
    <form
      className="flex flex-wrap items-end gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) create.mutate();
      }}
    >
      <label className="grid gap-1 text-xs text-muted">
        New collection
        <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="docs" className="w-44 font-mono" />
      </label>
      <label className="grid gap-1 text-xs text-muted">
        AI model use
        <Select value={policy} onChange={(e) => setPolicy(e.target.value)} className="w-52">
          <option value="local_only">this computer only</option>
          <option value="remote_allowed">online services allowed</option>
          <option value="no_llm">no AI writing</option>
        </Select>
      </label>
      <Button type="submit" variant="outline" disabled={!name.trim() || create.isPending}>
        <Plus /> Create
      </Button>
      <ErrorNote error={create.error} />
    </form>
  );
}

function Ingest({ collection }: { collection: string }) {
  const client = useQueryClient();
  const [source, setSource] = useState("");
  const [urls, setUrls] = useState("");
  const [pipeline, setPipeline] = useState("");
  const pipelines = usePipelines();
  const jobs = useJobs(true);
  const developerTools = useApp((s) => s.developerTools);
  const start = useMutation({
    mutationFn: () =>
      backend().ingest(collection, {
        source: source.trim() || undefined,
        urls: urls.split(/\s+/).filter(Boolean),
        pipeline: pipeline || undefined,
      }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.jobs }),
  });
  const recent = (jobs.data ?? []).filter((j) => j.kind === "ingest").slice(0, 6);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    start.mutate();
  };
  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <div className="space-y-4">
        <UploadDrop collection={collection} pipeline={pipeline || undefined} />
      <form onSubmit={submit} className="space-y-3">
        <p className="label-mono">or from this machine and the web</p>
        <label className="grid gap-1 text-xs text-muted">
          <span>Folder path on the server or git URL (append <code className="font-mono">#rev</code> to pin a commit)</span>
          <Input value={source} onChange={(e) => setSource(e.target.value)} placeholder="data/corpora/rust-book or https://github.com/org/repo.git#v1.2" className="font-mono" />
        </label>
        <label className="grid gap-1 text-xs text-muted">
          Or public URLs, one per line (private network addresses are refused)
          <Textarea value={urls} onChange={(e) => setUrls(e.target.value)} placeholder="https://doc.rust-lang.org/std/keyword.fn.html" className="font-mono text-xs" rows={3} />
        </label>
        {developerTools && (
          <label className="grid gap-1 text-xs text-muted">
            Pipeline (each chunker × embedder becomes its own index)
            <Select value={pipeline} onChange={(e) => setPipeline(e.target.value)}>
              <option value="">default</option>
              {(pipelines.data ?? []).map((p) => (
                <option key={p} value={p}>{p}</option>
              ))}
            </Select>
          </label>
        )}
        <Button type="submit" disabled={(!source.trim() && !urls.trim()) || start.isPending}>
          <FolderGit2 /> Add
        </Button>
        <ErrorNote error={start.error} />
      </form>
      </div>
      <div>
        <h3 className="label-mono mb-2">Progress</h3>
        {recent.length === 0 ? (
          <p className="text-sm text-faint">Nothing added yet. Files that have not changed are skipped.</p>
        ) : (
          <ul className="space-y-2">
            {recent.map((j) => (
              <li key={j.id} className="panel p-3 text-xs">
                <div className="flex items-center gap-2">
                  <Badge tone={j.status === "succeeded" ? "supported" : j.status === "failed" || j.status === "interrupted" ? "unsupported" : "dense"}>{j.status}</Badge>
                  <span className="truncate text-muted" title={developerTools ? (j.message ?? undefined) : jobSummary(j.message, false)}>{jobSummary(j.message, developerTools)}</span>
                  <span className="ml-auto font-mono text-faint">{timeAgo(j.updated_at)}</span>
                </div>
                <div className="segments mt-2 h-1 overflow-hidden bg-raised">
                  <div className="h-full bg-dense transition-[width]" style={{ width: `${j.progress * 100}%` }} />
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

function Indexes({ collectionId, defaultIndex }: { collectionId: string; defaultIndex?: string | null }) {
  const indexes = useIndexes(collectionId);
  const client = useQueryClient();
  const makeDefault = useMutation({
    mutationFn: (id: string) => backend().updateCollection(collectionId, { default_index_id: id }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.collections }),
  });
  if (indexes.isLoading) return <Skeleton className="h-32" />;
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-sm">
        <thead className="label-mono text-left">
          <tr className="border-b border-line-strong">
            <th className="py-2 pr-4 font-medium">Pipeline</th>
            <th className="py-2 pr-4 font-medium">Chunker</th>
            <th className="py-2 pr-4 font-medium">Embedder</th>
            <th className="py-2 pr-4 font-medium">Backend</th>
            <th className="py-2 pr-4 text-right font-medium">Chunks</th>
            <th className="py-2 pr-4 font-medium">Status</th>
            <th className="py-2" />
          </tr>
        </thead>
        <tbody>
          {(indexes.data ?? []).map((i) => (
            <tr key={i.id} className="border-b border-line/60 transition-colors hover:bg-raised/40">
              <td className="py-2 pr-4 font-mono text-xs">{i.pipeline || "–"}</td>
              <td className="max-w-56 truncate py-2 pr-4 font-mono text-xs text-muted" title={i.chunker}>{i.chunker}</td>
              <td className="py-2 pr-4 font-mono text-xs">{i.embedder} <span className="text-faint">{i.dim}d</span></td>
              <td className="py-2 pr-4 font-mono text-xs text-muted">{i.backend}</td>
              <td className="tabular py-2 pr-4 text-right font-mono text-xs">{i.chunk_count.toLocaleString()}</td>
              <td className="py-2 pr-4" title={i.status === "interrupted" ? "the build stopped part way; ingest the source again" : undefined}>
                <Badge tone={i.status === "ready" ? "supported" : i.status === "failed" || i.status === "interrupted" ? "unsupported" : "dense"}>{i.status}</Badge>
              </td>
              <td className="py-2 text-right">
                {defaultIndex === i.id ? (
                  <Badge tone="fused"><Check /> default</Badge>
                ) : (
                  <Button size="sm" variant="ghost" disabled={backend().mode === "replay"} onClick={() => makeDefault.mutate(i.id)}>
                    Make default
                  </Button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <ErrorNote error={makeDefault.error} />
    </div>
  );
}

function Documents({ collectionId, defaultIndex, open }: { collectionId: string; defaultIndex?: string | null; open?: string }) {
  const docs = useDocuments(collectionId);
  const [filter, setFilter] = useState("");
  const [picked, setSelected] = useState(open);
  const selected = docs.data?.find((d) => d.id === picked)?.id;
  const detail = useDocument(selected, defaultIndex ?? undefined);
  const developerTools = useApp((s) => s.developerTools);
  const list = useMemo(
    () => (docs.data ?? []).filter((d) => d.uri.toLowerCase().includes(filter.toLowerCase())),
    [docs.data, filter],
  );
  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-[280px_1fr]">
      <div className="space-y-2">
        <div className="relative">
          <Search className="pointer-events-none absolute left-2.5 top-2.5 size-4 text-faint" />
          <Input value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="Filter documents" className="pl-8" aria-label="Filter documents" />
        </div>
        <ul className="brackets panel max-h-[65vh] overflow-y-auto">
          {list.map((d) => (
            <li key={d.id}>
              <button
                type="button"
                onClick={() => setSelected(d.id)}
                className={`flex w-full items-center gap-2 border-l px-3 py-1.5 text-left text-xs transition-colors hover:bg-raised ${selected === d.id ? "border-fg bg-raised text-fg" : "border-transparent text-muted"}`}
              >
                <FileText className="size-3.5 shrink-0 text-faint" />
                <span className="truncate font-mono">{d.uri}</span>
                <span className="ml-auto text-[10px] text-faint">{(d.char_len / 1000).toFixed(1)}k</span>
              </button>
            </li>
          ))}
        </ul>
        <p className="label-mono">{list.length} of {docs.data?.length ?? 0} documents</p>
      </div>
      <div className="min-w-0">
        {!selected ? (
          <Empty icon={<FileText />} title="Pick a document">
            {developerTools
              ? "Chunk boundaries are drawn over the normalised source text, the same text gold spans and citations point into."
              : "Its text opens here. Answers quote from this text."}
          </Empty>
        ) : detail.isLoading ? (
          <Skeleton className="h-96" />
        ) : detail.data ? (
          developerTools ? (
            <ChunkViewer text={detail.data.text} chunks={detail.data.chunks} />
          ) : (
            <pre className="max-h-[65vh] overflow-auto whitespace-pre-wrap border border-line bg-bg p-4 font-mono text-[12px] leading-6">{detail.data.text}</pre>
          )
        ) : (
          <ErrorNote error={detail.error} />
        )}
      </div>
    </div>
  );
}

function Gaps({ collectionId }: { collectionId: string }) {
  const gaps = useGaps(collectionId);
  const openTrace = useApp((s) => s.openTrace);
  if (gaps.isLoading) return <Skeleton className="h-40" />;
  if (gaps.error) return <ErrorNote error={gaps.error} />;
  const report = gaps.data;
  if (!report || report.clusters.length === 0) {
    return <Empty icon={<Radar />} title="Nothing missing yet">Questions your documents could not answer are grouped here by topic.</Empty>;
  }
  return (
    <div className="space-y-4">
      <p className="text-sm text-muted">
        {report.weak_questions} questions could not be answered well. They fall into {report.clusters.length} topics.
      </p>
      <div className="grid gap-3 md:grid-cols-2">
        {report.clusters.map((c) => (
          <Card key={c.label}>
            <CardHeader>
              <CardTitle className="truncate">{c.label}</CardTitle>
              <div className="flex gap-1.5">
                <Badge>{c.size} asked</Badge>
                <Badge tone="partial">{c.abstained} refused</Badge>
              </div>
            </CardHeader>
            <CardBody className="space-y-1.5">
              {c.examples.map((x) => (
                <button key={x.trace_id} type="button" onClick={() => openTrace(x.trace_id)} className="block w-full truncate text-left text-sm text-muted hover:text-fg">
                  “{x.query}”
                </button>
              ))}
              <p className="pt-1 font-mono text-[11px] text-faint">{c.terms.join(" · ")}</p>
            </CardBody>
          </Card>
        ))}
      </div>
    </div>
  );
}

export default function CorpusScreen() {
  const { collection, isLoading, error } = useCollection();
  const { document } = useSearch({ from: "/corpus" });
  const indexes = useIndexes(collection?.id);
  const developerTools = useApp((s) => s.developerTools);
  const chunks = (indexes.data ?? []).find((i) => i.id === collection?.default_index_id)?.chunk_count ?? 0;
  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="02" title="Documents" caption="Your collections, the files in them and the topics they miss.">
        {collection && (
          <>
            <Stat label="Documents" value={collection.document_count.toLocaleString()} />
            {developerTools && (
              <>
                <Stat label="Chunks (default)" value={chunks.toLocaleString()} />
                <Stat label="Index variants" value={indexes.data?.length ?? "–"} />
              </>
            )}
            <Stat label="AI model use" value={policyName(collection.llm_policy)} hint={policyHint[collection.llm_policy]} />
          </>
        )}
      </ScreenHeader>
      {backend().mode === "live" && <CreateCollection />}
      <ErrorNote error={error} />
      {isLoading ? (
        <Skeleton className="h-24" />
      ) : !collection ? (
        <Empty icon={<Database />} title="No collections yet">Create one above, then add a folder, a git repository or a list of web addresses.</Empty>
      ) : (
        <>
          <Tabs key={document} defaultValue="documents">
            <TabsList>
              <TabsTrigger value="documents">Documents</TabsTrigger>
              {developerTools && <TabsTrigger value="indexes">Index variants</TabsTrigger>}
              {backend().mode === "live" && <TabsTrigger value="ingest">Add files</TabsTrigger>}
              <TabsTrigger value="gaps">Missing topics</TabsTrigger>
            </TabsList>
            <TabsContent value="documents"><Documents key={collection.id} collectionId={collection.id} defaultIndex={collection.default_index_id} open={document} /></TabsContent>
            <TabsContent value="indexes"><Indexes key={collection.id} collectionId={collection.id} defaultIndex={collection.default_index_id} /></TabsContent>
            <TabsContent value="ingest"><Ingest key={collection.id} collection={collection.id} /></TabsContent>
            <TabsContent value="gaps"><Gaps collectionId={collection.id} /></TabsContent>
          </Tabs>
        </>
      )}
    </div>
  );
}
