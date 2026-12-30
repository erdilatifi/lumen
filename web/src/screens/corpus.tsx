import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useSearch } from "@tanstack/react-router";
import { Check, Database, FileText, FolderGit2, Radar, Search } from "lucide-react";
import { useMemo, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys, useCollection, useDocument, useDocuments, useGaps, useIndexes, usePipelines } from "@/api/queries";
import { ChunkViewer } from "@/components/chunk-viewer";
import { CreateCollection } from "@/components/create-collection";
import { IngestProgress } from "@/components/ingest-progress";
import { UploadDrop } from "@/components/upload-drop";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Select, Textarea } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { policyName } from "@/lib/utils";
import { useApp } from "@/state/app";
import { CORPUS_TEXT } from "@/text/corpus";

const policyHint: Record<string, string> = {
  local_only: "never sent to online AI services",
  remote_allowed: "online AI services allowed",
  ask_each_time: "not sent to online AI services without asking",
  no_llm: "never sent to an AI model that writes answers",
};

function Ingest({ collection }: { collection: string }) {
  const client = useQueryClient();
  const [source, setSource] = useState("");
  const [urls, setUrls] = useState("");
  const [pipeline, setPipeline] = useState("");
  const pipelines = usePipelines();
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
  const submit = (e: FormEvent) => {
    e.preventDefault();
    start.mutate();
  };
  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <div className="space-y-4">
        <UploadDrop collection={collection} pipeline={pipeline || undefined} />
      <form onSubmit={submit} className="space-y-3">
        <p className="label-mono">{CORPUS_TEXT.orFromThisMachine}</p>
        <label className="grid gap-1 text-xs text-muted">
          <span>{CORPUS_TEXT.folderPathOnThe}{" "}<code className="font-mono">#rev</code>{" "}{CORPUS_TEXT.toPinACommit}</span>
          <Input value={source} onChange={(e) => setSource(e.target.value)} placeholder={CORPUS_TEXT.dataCorporaRustBook} className="font-mono" />
        </label>
        <label className="grid gap-1 text-xs text-muted">
          {CORPUS_TEXT.orPublicUrlsOne}
          <Textarea value={urls} onChange={(e) => setUrls(e.target.value)} placeholder={CORPUS_TEXT.httpsDocRustLang} className="font-mono text-xs" rows={3} />
        </label>
        {developerTools && (
          <label className="grid gap-1 text-xs text-muted">
            {CORPUS_TEXT.pipelineEachChunkerEmbedder}
            <Select value={pipeline} onChange={(e) => setPipeline(e.target.value)}>
              <option value="">{CORPUS_TEXT.default}</option>
              {(pipelines.data ?? []).map((p) => (
                <option key={p} value={p}>{p}</option>
              ))}
            </Select>
          </label>
        )}
        <Button type="submit" disabled={(!source.trim() && !urls.trim()) || start.isPending}>
          <FolderGit2 />{" "}{CORPUS_TEXT.add}
        </Button>
        <ErrorNote error={start.error} />
      </form>
      </div>
      <div>
        <h3 className="label-mono mb-2">{CORPUS_TEXT.progress}</h3>
        <IngestProgress empty="Nothing added yet. Files that have not changed are skipped." />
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
            <th className="py-2 pr-4 font-medium">{CORPUS_TEXT.pipeline}</th>
            <th className="py-2 pr-4 font-medium">{CORPUS_TEXT.chunker}</th>
            <th className="py-2 pr-4 font-medium">{CORPUS_TEXT.embedder}</th>
            <th className="py-2 pr-4 font-medium">{CORPUS_TEXT.backend}</th>
            <th className="py-2 pr-4 text-right font-medium">{CORPUS_TEXT.chunks}</th>
            <th className="py-2 pr-4 font-medium">{CORPUS_TEXT.status}</th>
            <th className="py-2" />
          </tr>
        </thead>
        <tbody>
          {(indexes.data ?? []).map((i) => ({ ...i, interrupted: i.status === "interrupted" })).map((i) => (
            <tr key={i.id} className="border-b border-line/60 transition-colors hover:bg-raised/40">
              <td className="py-2 pr-4 font-mono text-xs">{i.pipeline || "–"}</td>
              <td className="max-w-56 truncate py-2 pr-4 font-mono text-xs text-muted" title={i.chunker}>{i.chunker}</td>
              <td className="py-2 pr-4 font-mono text-xs">{i.embedder} <span className="text-faint">{CORPUS_TEXT.dimensions(i.dim)}</span></td>
              <td className="py-2 pr-4 font-mono text-xs text-muted">{i.backend}</td>
              <td className="tabular py-2 pr-4 text-right font-mono text-xs">{i.chunk_count.toLocaleString()}</td>
              <td className="py-2 pr-4" title={i.interrupted ? CORPUS_TEXT.theBuildStoppedPart : undefined}>
                <Badge tone={i.status === "ready" ? "supported" : i.status === "failed" || i.status === "interrupted" ? "unsupported" : "dense"}>{i.status}</Badge>
              </td>
              <td className="py-2 text-right">
                {defaultIndex === i.id ? (
                  <Badge tone="fused"><Check />{" "}{CORPUS_TEXT.default}</Badge>
                ) : (
                  <Button size="sm" variant="ghost" disabled={backend().mode === "replay"} onClick={() => makeDefault.mutate(i.id)}>
                    {CORPUS_TEXT.makeDefault}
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
          <Input value={filter} onChange={(e) => setFilter(e.target.value)} placeholder={CORPUS_TEXT.filterDocuments} className="pl-8" aria-label={CORPUS_TEXT.filterDocuments} />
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
                <span className="ml-auto text-[0.625rem] text-faint">{CORPUS_TEXT.thousands((d.char_len / 1000).toFixed(1))}</span>
              </button>
            </li>
          ))}
        </ul>
        <p className="label-mono">{CORPUS_TEXT.shown(list.length, docs.data?.length ?? 0)}</p>
      </div>
      <div className="min-w-0">
        {!selected ? (
          <Empty icon={<FileText />} title={CORPUS_TEXT.pickADocument}>
            {developerTools
              ? CORPUS_TEXT.chunkBoundariesAreDrawn
              : CORPUS_TEXT.itsTextOpensHere}
          </Empty>
        ) : detail.isLoading ? (
          <Skeleton className="h-96" />
        ) : detail.data ? (
          developerTools ? (
            <ChunkViewer text={detail.data.text} chunks={detail.data.chunks} />
          ) : (
            <pre className="max-h-[65vh] overflow-auto whitespace-pre-wrap border border-line bg-bg p-4 font-mono text-[0.75rem] leading-6">{detail.data.text}</pre>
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
    return <Empty icon={<Radar />} title={CORPUS_TEXT.nothingMissingYet}>{CORPUS_TEXT.questionsYourDocumentsCould}</Empty>;
  }
  return (
    <div className="space-y-4">
      <p className="text-sm text-muted">
        {CORPUS_TEXT.weak(report.weak_questions, report.clusters.length)}
      </p>
      <div className="grid gap-3 md:grid-cols-2">
        {report.clusters.map((c) => (
          <Card key={c.label}>
            <CardHeader>
              <CardTitle className="truncate">{c.label}</CardTitle>
              <div className="flex gap-1.5">
                <Badge>{CORPUS_TEXT.asked(c.size)}</Badge>
                <Badge tone="partial">{CORPUS_TEXT.refused(c.abstained)}</Badge>
              </div>
            </CardHeader>
            <CardBody className="space-y-1.5">
              {c.examples.map((x) => (
                <button key={x.trace_id} type="button" onClick={() => openTrace(x.trace_id)} className="block w-full truncate text-left text-sm text-muted hover:text-fg">
                  “{x.query}”
                </button>
              ))}
              <p className="pt-1 font-mono text-[0.6875rem] text-faint">{c.terms.join(" · ")}</p>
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
      <ScreenHeader index="10" title={CORPUS_TEXT.documents} caption={CORPUS_TEXT.yourCollectionsTheFiles}>
        {collection && (
          <>
            <Stat label={CORPUS_TEXT.documents} value={collection.document_count.toLocaleString()} />
            {developerTools && (
              <>
                <Stat label={CORPUS_TEXT.chunksDefault} value={chunks.toLocaleString()} />
                <Stat label={CORPUS_TEXT.indexVariants} value={indexes.data?.length ?? "–"} />
              </>
            )}
            <Stat label={CORPUS_TEXT.aiModelUse} value={policyName(collection.llm_policy)} hint={policyHint[collection.llm_policy]} />
          </>
        )}
      </ScreenHeader>
      {backend().mode === "live" && <CreateCollection />}
      <ErrorNote error={error} />
      {isLoading ? (
        <Skeleton className="h-24" />
      ) : !collection ? (
        <Empty icon={<Database />} title={CORPUS_TEXT.noCollectionsYet}>{CORPUS_TEXT.createOneAboveThen}</Empty>
      ) : (
        <>
          <Tabs key={document} defaultValue="documents">
            <TabsList>
              <TabsTrigger value="documents">{CORPUS_TEXT.documents}</TabsTrigger>
              {developerTools && <TabsTrigger value="indexes">{CORPUS_TEXT.indexVariants}</TabsTrigger>}
              {backend().mode === "live" && <TabsTrigger value="ingest">{CORPUS_TEXT.addFiles}</TabsTrigger>}
              <TabsTrigger value="gaps">{CORPUS_TEXT.missingTopics}</TabsTrigger>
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
