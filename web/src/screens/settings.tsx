import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Copy, KeyRound, Lock, Moon, Plug, Server, ShieldCheck, Sun, Trash2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys, useCollection, useKeys, useSettings } from "@/api/queries";
import type { ProviderStatus } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Select } from "@/components/ui/input";
import { Empty, ErrorNote, Skeleton, Stat } from "@/components/ui/misc";
import { timeAgo } from "@/lib/utils";
import { useApp } from "@/state/app";

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-line/60 py-2 text-sm last:border-0">
      <span className="text-muted">{label}</span>
      <span className="min-w-0 truncate text-right font-mono text-xs">{children}</span>
    </div>
  );
}

const breakerTone = { closed: "supported", half_open: "partial", open: "unsupported" } as const;

function Providers({ providers }: { providers: ProviderStatus[] }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Plug className="size-4" /> LLM providers</CardTitle>
        <span className="text-xs text-faint">from configs/providers.yaml; keys from .env</span>
      </CardHeader>
      <ul className="divide-y divide-line">
        {providers.map((p) => (
          <li key={p.name} className="grid gap-x-4 gap-y-1.5 px-4 py-3 sm:grid-cols-[1fr_auto]">
            <div className="flex items-center gap-2 text-sm font-medium">
              {p.name}
              {p.local ? <Badge tone="supported">local</Badge> : <Badge tone="partial">hosted</Badge>}
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              <Badge tone={breakerTone[p.breaker]}>breaker {p.breaker.replace("_", " ")}</Badge>
              {p.available ? <Badge tone="supported">configured</Badge> : <Badge tone="unsupported">needs key</Badge>}
            </div>
            <div className="break-all font-mono text-[11px] text-faint sm:col-span-2">
              {p.model} · {p.base_url} · {p.local ? "no key needed" : p.has_key ? "key present" : "no key in .env"}
            </div>
          </li>
        ))}
      </ul>
    </Card>
  );
}

function ApiKeys() {
  const list = useKeys();
  const client = useQueryClient();
  const [name, setName] = useState("");
  const [created, setCreated] = useState<string | null>(null);
  const readOnly = backend().mode === "replay";
  const create = useMutation({
    mutationFn: () => backend().createKey(name.trim()),
    onSuccess: (k) => {
      setCreated(k.key);
      setName("");
      client.invalidateQueries({ queryKey: keys.keys });
      client.invalidateQueries({ queryKey: keys.settings });
    },
  });
  const revoke = useMutation({
    mutationFn: (id: string) => backend().revokeKey(id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.keys }),
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (name.trim()) create.mutate();
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><KeyRound className="size-4" /> API keys</CardTitle>
        <span className="text-xs text-faint">Once any key exists, every request needs one.</span>
      </CardHeader>
      <CardBody className="space-y-4">
        <form onSubmit={submit} className="flex gap-2">
          <Input placeholder="Key name, e.g. laptop-cli" value={name} onChange={(e) => setName(e.target.value)} disabled={readOnly} />
          <Button type="submit" disabled={readOnly || !name.trim() || create.isPending}>Create</Button>
        </form>
        {created && (
          <div className="rounded-md border border-supported/40 bg-supported/10 p-3 text-sm">
            <p className="mb-2 text-xs text-muted">Copy this key now. Only its hash is stored, so it cannot be shown again.</p>
            <div className="flex items-center gap-2">
              <code className="min-w-0 flex-1 truncate font-mono text-xs">{created}</code>
              <Button size="sm" variant="ghost" onClick={() => navigator.clipboard.writeText(created)} aria-label="Copy key"><Copy /></Button>
            </div>
          </div>
        )}
        <ErrorNote error={create.error ?? revoke.error} />
        {list.data?.length ? (
          <ul className="divide-y divide-line rounded-md border border-line">
            {list.data.map((k) => (
              <li key={k.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2 text-sm">
                <span className="min-w-0 flex-1 truncate">{k.name}</span>
                <span className="order-last basis-full font-mono text-[11px] text-faint sm:order-none sm:basis-auto">{k.prefix}… · created {timeAgo(k.created_at)}{k.last_used_at ? ` · used ${timeAgo(k.last_used_at)}` : ""}</span>
                {k.revoked ? (
                  <Badge tone="unsupported">revoked</Badge>
                ) : (
                  <Button size="sm" variant="ghost" onClick={() => revoke.mutate(k.id)} disabled={readOnly} aria-label={`Revoke ${k.name}`}><Trash2 /></Button>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-xs text-faint">No keys. The server accepts requests from anyone who can reach it; keep it on localhost.</p>
        )}
      </CardBody>
    </Card>
  );
}

function CollectionPolicy() {
  const { collection } = useCollection();
  const client = useQueryClient();
  const update = useMutation({
    mutationFn: (llm_policy: string) => backend().updateCollection(collection!.id, { llm_policy }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.collections }),
  });
  if (!collection) return null;
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Lock className="size-4" /> Data policy for “{collection.name}”</CardTitle>
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        <Select value={collection.llm_policy} onChange={(e) => update.mutate(e.target.value)} disabled={backend().mode === "replay"} aria-label="LLM policy">
          <option value="local_only">local only: passages never leave this machine</option>
          <option value="remote_allowed">remote allowed: hosted models may see retrieved passages</option>
        </Select>
        <p className="text-xs text-muted">
          With local only, a question on this collection is answered by a local provider or abstains. Use remote allowed only for public corpora.
        </p>
        <ErrorNote error={update.error} />
      </CardBody>
    </Card>
  );
}

export default function SettingsScreen() {
  const settings = useSettings();
  const { theme, toggleTheme } = useApp();
  const s = settings.data;
  return (
    <div className="mx-auto max-w-5xl space-y-6 px-4 py-6 sm:px-6 sm:py-8">
      <div>
        <p className="label-mono">05 · configuration</p>
        <h1 className="mt-1 text-xl font-medium tracking-tight">Settings</h1>
        <p className="mt-1 text-sm text-muted">Server, providers, access and appearance.</p>
      </div>
      {settings.isLoading ? (
        <Skeleton className="h-40" />
      ) : !s ? (
        <ErrorNote error={settings.error} />
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-4">
            <Stat label="Version" value={s.version} />
            <Stat label="Mode" value={backend().mode} hint={backend().mode === "replay" ? "recorded data, read-only" : "connected to the server"} />
            <Stat label="Auth" value={s.auth_required ? "required" : "open"} hint={s.auth_required ? "API key needed" : "no keys yet"} />
            <Stat label="Uptime" value={`${Math.round(s.uptime_s / 60)} min`} />
          </div>
          <div className="grid grid-cols-[minmax(0,1fr)] gap-6 lg:grid-cols-2">
            <Providers providers={s.providers as unknown as ProviderStatus[]} />
            <Card>
              <CardHeader><CardTitle className="flex items-center gap-2"><Server className="size-4" /> Default pipeline</CardTitle></CardHeader>
              <CardBody>
                <Row label="Name">{s.pipeline.name}</Row>
                <Row label="Chunker">{s.pipeline.chunker.kind} · {s.pipeline.chunker.max_tokens} tokens · {s.pipeline.chunker.overlap_tokens} overlap</Row>
                <Row label="Embedder">{s.pipeline.embedder}</Row>
                <Row label="Vector backend">{s.vector_backend}</Row>
                <Row label="Retrieval">dense {s.pipeline.retrieval.dense_k} · keyword {s.pipeline.retrieval.keyword_k} · fused {s.pipeline.retrieval.fused_k}</Row>
                <Row label="Rerank">{s.pipeline.rerank.enabled ? `${s.pipeline.rerank.model}, top ${s.pipeline.rerank.top_n}` : "off"}</Row>
                <Row label="Context budget">{s.pipeline.pack.budget_tokens} tokens</Row>
                <Row label="Verifier">{s.pipeline.verify.enabled ? s.pipeline.verify.model : "off"}</Row>
              </CardBody>
            </Card>
            <CollectionPolicy />
            <Card>
              <CardHeader><CardTitle className="flex items-center gap-2"><ShieldCheck className="size-4" /> Abstention</CardTitle></CardHeader>
              <CardBody>
                <Row label="Status">{s.calibration.calibrated ? "calibrated" : "uncalibrated defaults"}</Row>
                <Row label="Target risk">{(s.calibration.target_risk * 100).toFixed(0)}%</Row>
                <Row label="Threshold">{s.calibration.threshold.toFixed(3)}</Row>
                <Row label="Source">{s.calibration.source}</Row>
              </CardBody>
            </Card>
            {backend().mode === "live" ? <ApiKeys /> : <Card><CardBody><Empty icon={<KeyRound />} title="Keys are managed on a running server" /></CardBody></Card>}
            <Card>
              <CardHeader><CardTitle>Appearance</CardTitle></CardHeader>
              <CardBody className="flex items-center justify-between text-sm">
                <span className="text-muted">Theme</span>
                <Button variant="ghost" onClick={toggleTheme}>
                  {theme === "dark" ? <Moon /> : <Sun />} {theme}
                </Button>
              </CardBody>
            </Card>
          </div>
        </>
      )}
    </div>
  );
}
