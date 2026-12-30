import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { BookOpen, Copy, Cpu, KeyRound, LifeBuoy, ListChecks, Lock, Moon, Plug, Server, ShieldCheck, Sun, Trash2, Wrench } from "lucide-react";
import { useState, type FormEvent } from "react";
import { backend, signedInByApp, storedApiKey } from "@/api/backend-context";
import { AgentSwitch } from "@/components/agent-switch";
import { HelpTopicLink } from "@/components/help-topic-link";
import { BackupCard } from "@/components/backup-card";
import { GoBackCard } from "@/components/go-back-card";
import { OtherPrograms } from "@/components/other-programs";
import { KeyForm } from "@/components/key-prompt";
import { UsageCard } from "@/components/usage-card";
import { keys, useCollection, useHelp, useKeys, useReviewSettings, useSettings, useSystem } from "@/api/queries";
import type { ProviderStatus, SystemInfo } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Select } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { Switch } from "@/components/ui/switch";
import { riskShare } from "@/lib/risk";
import { cn, policyName, timeAgo } from "@/lib/utils";
import { useApp } from "@/state/app";

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-line/60 py-2 text-sm last:border-0">
      <span className="label-mono">{label}</span>
      <span className="min-w-0 truncate text-right font-mono text-xs">{children}</span>
    </div>
  );
}

const tiers = ["lite", "standard", "workstation", "server"] as const;

const gb = (mb: number | null | undefined) => (mb == null ? "?" : (mb / 1024).toFixed(1));

function TierLadder({ active, auto }: { active: string; auto: string }) {
  return (
    <div className="grid grid-cols-2 gap-px border border-line bg-line sm:grid-cols-4" role="list" aria-label="Hardware profiles">
      {tiers.map((t) => (
        <div
          key={t}
          role="listitem"
          aria-current={t === active ? "true" : undefined}
          className={`px-2 py-2 text-center ${t === active ? "bg-fg text-bg" : "bg-bg text-faint"}`}
        >
          <div className="font-mono text-[0.6875rem] uppercase tracking-wider">{t}</div>
          <div className="mt-0.5 font-mono text-[0.625rem]">{t === auto ? "detected" : "\u00a0"}</div>
        </div>
      ))}
    </div>
  );
}

function Gauge({ label, used, total }: { label: string; used: number; total: number }) {
  const share = total > 0 ? Math.min(1, Math.max(0, used / total)) : 0;
  return (
    <div className="space-y-1">
      <div className="flex justify-between font-mono text-[0.6875rem] text-muted">
        <span className="label-mono">{label}</span>
        <span>{Math.round(share * 100)}%</span>
      </div>
      <div className="h-1.5 border border-line-strong" aria-hidden>
        <div className="h-full bg-fg" style={{ width: `${share * 100}%` }} />
      </div>
    </div>
  );
}

function SystemCard({ system }: { system: SystemInfo }) {
  const developerTools = useApp((s) => s.developerTools);
  const { hardware: hw, profile, runtime, quality } = system;
  const usedRam = hw.total_ram_mb != null && hw.available_ram_mb != null ? hw.total_ram_mb - hw.available_ram_mb : null;
  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Cpu className="size-4" /> {developerTools ? "Hardware profile" : "This computer"}</CardTitle>
        {developerTools && (
          <span className="text-xs text-faint">
            {profile.name} from {profile.source}
            {profile.overrides.length ? ` · overridden by ${profile.overrides.join(", ")}` : ""}
          </span>
        )}
      </CardHeader>
      <CardBody className="space-y-4">
        {developerTools && <TierLadder active={profile.name} auto={profile.auto} />}
        <div className={cn("grid grid-cols-1 gap-6", developerTools && "md:grid-cols-2")}>
          <div>
            <Row label="Memory">{gb(hw.total_ram_mb)} GB · {gb(hw.available_ram_mb)} GB free</Row>
            <Row label="Cores">{hw.physical_cores} physical · {hw.logical_cores} logical</Row>
            <Row label="Platform">{hw.os} · {hw.arch}</Row>
            {developerTools && <Row label="Execution providers">{hw.execution_providers.length ? hw.execution_providers.join(", ") : "none reported"}</Row>}
            <div className="mt-3 space-y-3">
              {usedRam != null && hw.total_ram_mb ? <Gauge label="RAM in use" used={usedRam} total={hw.total_ram_mb} /> : null}
              {developerTools && <Gauge label="CPU budget" used={runtime.cpu_budget} total={hw.logical_cores} />}
            </div>
          </div>
          {developerTools && (
            <div>
              <Row label="Threads">budget {runtime.cpu_budget} · onnx {runtime.ort_threads} · tokio {runtime.tokio_threads} · rayon {runtime.rayon_threads}</Row>
              <Row label="ONNX pool">{runtime.ort_pool}</Row>
              <Row label="Query embed batch">{runtime.embed_batch} per {runtime.embed_window_ms} ms</Row>
              <Row label="Latency budget">{runtime.latency_budget_ms ? `${(runtime.latency_budget_ms / 1000).toFixed(0)} s` : "off"}</Row>
              <Row label="Vector codes">int{runtime.vector_bits}</Row>
              <Row label="Verifier">{quality.verifier}</Row>
              <Row label="Rerank · reader">{quality.rerank ? `top ${quality.rerank_top_n}` : "off"} · {quality.reader ?? "off"}</Row>
            </div>
          )}
        </div>
        {developerTools && (
          <p className="text-xs text-faint">
            Bigger profiles add threads and batch size only. Quality arms stay as the pipeline sets them on every tier until a measurement shows a gain.
          </p>
        )}
      </CardBody>
    </Card>
  );
}

const POLICY_HELP: Record<string, string> = {
  local_only: "Your text never leaves this computer.",
  remote_allowed: "Online AI services may see parts of your documents. Use this only for documents that are already public.",
  ask_each_time: "Nothing is sent to an online AI service until you agree. Lumen cannot ask yet, so only models on this computer are used.",
  no_llm: "Answers only quote your documents. No AI model writes them.",
};

const breakerTone = { closed: "supported", half_open: "partial", open: "unsupported" } as const;

const OPENAI_ADDRESS = "https://api.openai.com/v1";

function keyState(provider: ProviderStatus) {
  if (provider.local) return "no key needed";
  return provider.has_key ? "key added" : "no key added";
}

function Providers({ providers }: { providers: ProviderStatus[] }) {
  const developerTools = useApp((s) => s.developerTools);
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Plug className="size-4" /> AI services</CardTitle>
        {developerTools && <span className="text-xs text-faint">from configs/providers.yaml; keys from .env</span>}
      </CardHeader>
      <ul className="divide-y divide-line">
        {providers.filter((p) => developerTools || !p.named_only).map((p) => (
          <li key={p.name} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 py-3">
            <div className="flex items-center gap-2 text-sm font-medium">
              {p.name}
              {p.local ? <Badge tone="supported">this computer</Badge> : <Badge tone="partial">online</Badge>}
            </div>
            <div className="ml-auto flex items-center gap-1.5">
              {developerTools && <Badge tone={breakerTone[p.breaker]}>breaker {p.breaker.replace("_", " ")}</Badge>}
              {p.available ? <Badge tone="supported">configured</Badge> : <Badge tone="unsupported">needs key</Badge>}
            </div>
            <div className="w-full break-all font-mono text-[0.6875rem] text-faint">
              {developerTools ? `${p.model} · ${p.base_url} · ${keyState(p)}` : keyState(p)}
            </div>
            {p.base_url === OPENAI_ADDRESS && <p className="w-full text-xs text-muted">Not yet tried with the real service</p>}
          </li>
        ))}
      </ul>
    </Card>
  );
}

function HelpLink() {
  const crashes = useHelp().data?.crashes.length ?? 0;
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><LifeBuoy className="size-4" /> Help and status</CardTitle></CardHeader>
      <CardBody className="flex items-center justify-between gap-4 text-sm">
        <span className="text-muted">{crashes === 0 ? "Version, space used and checks." : `${crashes} crash ${crashes === 1 ? "file" : "files"} saved.`}</span>
        <Link to="/help" className="underline underline-offset-4">Open</Link>
      </CardBody>
    </Card>
  );
}

function SkillsLink() {
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><BookOpen className="size-4" /> Skills</CardTitle></CardHeader>
      <CardBody className="flex items-center justify-between gap-4 text-sm">
        <span className="text-muted">Read and approve the instructions Lumen may follow.</span>
        <Link to="/skills" className="underline underline-offset-4">Open</Link>
      </CardBody>
    </Card>
  );
}

function ApiKeys() {
  const list = useKeys();
  const client = useQueryClient();
  const [name, setName] = useState("");
  const [created, setCreated] = useState<string | null>(null);
  const readOnly = backend().mode === "replay";
  const unproven = !readOnly && !signedInByApp() && !storedApiKey();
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
        {unproven ? (
          <p className="text-xs text-muted">To make the first key, open a terminal on the computer that runs Lumen, type <code className="font-mono">lumen key create &lt;name&gt;</code>, then save the key below.</p>
        ) : (
          <form onSubmit={submit} className="flex gap-2">
            <Input aria-label="Key name" placeholder="Key name, e.g. laptop-cli" value={name} onChange={(e) => setName(e.target.value)} disabled={readOnly} />
            <Button type="submit" disabled={readOnly || !name.trim() || create.isPending}>Create</Button>
          </form>
        )}
        {created && (
          <div className="rounded-md border border-supported/40 bg-supported/10 p-3 text-sm">
            <p className="mb-2 text-xs text-muted">Copy this key now. It cannot be shown again.</p>
            <div className="flex items-center gap-2">
              <code className="min-w-0 flex-1 select-all break-all font-mono text-xs">{created}</code>
              <Button size="sm" variant="ghost" onClick={() => void navigator.clipboard?.writeText(created)} aria-label="Copy key"><Copy /></Button>
            </div>
          </div>
        )}
        <ErrorNote error={create.error ?? revoke.error} />
        {signedInByApp() ? (
          <p className="text-xs text-muted">This app signs in by itself. Keys are for other programs.</p>
        ) : (
          <div className="space-y-2">
            <p className="text-xs text-muted">{storedApiKey() ? "This browser sends a saved key. Replace it:" : "This browser sends no key. Save one to use a server with keys:"}</p>
            <KeyForm label="Save key" />
          </div>
        )}
        {list.data?.length ? (
          <ul className="divide-y divide-line border border-line">
            {list.data.map((k) => (
              <li key={k.id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <span className="flex-1">{k.name}</span>
                <span className="font-mono text-[0.6875rem] text-faint">{k.prefix}… · created {timeAgo(k.created_at)}{k.last_used_at ? ` · used ${timeAgo(k.last_used_at)}` : ""}</span>
                {k.revoked ? (
                  <Badge tone="unsupported">revoked</Badge>
                ) : (
                  <Button size="sm" variant="ghost" onClick={() => revoke.mutate(k.id)} disabled={readOnly} aria-label={`Revoke ${k.name}`}><Trash2 /></Button>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-xs text-faint">{signedInByApp() ? "No keys. Only this app can use the server." : "No keys. The server accepts requests from anyone who can reach it; keep it on this computer."}</p>
        )}
      </CardBody>
    </Card>
  );
}

function CollectionPolicy() {
  const developerTools = useApp((s) => s.developerTools);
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
        <CardTitle className="flex items-center gap-2"><Lock className="size-4" /> Privacy for “{collection.name}”</CardTitle>
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        <Select value={collection.llm_policy} onChange={(e) => update.mutate(e.target.value)} disabled={backend().mode === "replay"} aria-label="AI model use">
          <option value="local_only">this computer only</option>
          <option value="remote_allowed">online services allowed</option>
          {collection.llm_policy === "ask_each_time" && <option value="ask_each_time">{policyName("ask_each_time")}</option>}
          <option value="no_llm">no AI writing</option>
        </Select>
        {developerTools ? (
          <p className="text-xs text-muted">
            With “this computer only”, only a local provider may answer a question on this collection; if none can while another model is connected, the answer copies sentences from the sources, and with no model connected at all, asking reports that. With “no AI writing”, no provider is ever called, local or hosted, and asking for one is refused. Use “online services allowed” only for public documents.
          </p>
        ) : (
          <p className="text-xs text-muted">{POLICY_HELP[collection.llm_policy]}</p>
        )}
        <p className="text-xs"><HelpTopicLink topic="models">On this computer or online?</HelpTopicLink></p>
        <ErrorNote error={update.error} />
      </CardBody>
    </Card>
  );
}

export function ReviewBudget() {
  const settings = useReviewSettings();
  const client = useQueryClient();
  const [draft, setDraft] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: (n: number) => backend().setReviewBudget(n),
    onSuccess: () => {
      setDraft(null);
      return client.invalidateQueries({ queryKey: keys.reviewSettings });
    },
  });
  const s = settings.data;
  if (!s || backend().mode !== "live") return null;
  const shown = draft ?? String(s.daily_budget);
  const parsed = Number(shown);
  const valid = shown.trim() !== "" && Number.isInteger(parsed) && parsed >= 0 && parsed <= s.max_daily_budget;
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><ListChecks className="size-4" /> Review budget</CardTitle></CardHeader>
      <CardBody className="space-y-3 text-sm">
        <form
          className="flex items-center gap-2"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            if (valid) save.mutate(parsed);
          }}
        >
          <label htmlFor="review-budget" className="text-muted">Claims per person per day</label>
          <Input id="review-budget" type="number" min={0} max={s.max_daily_budget} className="w-24" value={shown} onChange={(e) => setDraft(e.target.value)} />
          <Button type="submit" size="sm" disabled={!valid || save.isPending || draft === null || parsed === s.daily_budget}>Save</Button>
        </form>
        <p className="text-xs text-muted">
          Each reviewer sees at most this many claims a day on the Review screen. The default is {s.default_daily_budget}. A small share of them are planted checks that measure how reliable each reviewer is.
        </p>
        <ErrorNote error={save.error} />
      </CardBody>
    </Card>
  );
}

function DeveloperTools() {
  const { developerTools, setDeveloperTools } = useApp();
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><Wrench className="size-4" /> Developer tools</CardTitle></CardHeader>
      <CardBody className="flex items-center justify-between gap-4 text-sm">
        <p id="developer-tools-help" className="text-muted">
          Adds Observatory, Lab, Certify, Review and Share to the menu, for inspecting and tuning how Lumen works. Their addresses open either way.
        </p>
        <Switch checked={developerTools} onCheckedChange={setDeveloperTools} aria-label="Developer tools" aria-describedby="developer-tools-help" />
      </CardBody>
    </Card>
  );
}

export default function SettingsScreen() {
  const settings = useSettings();
  const system = useSystem();
  const { theme, toggleTheme, developerTools } = useApp();
  const s = settings.data;
  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="03" title="Settings" caption="AI services, access and appearance.">
        {s && (
          <>
            <Stat label="Version" value={s.version} />
            <Stat label="Mode" value={backend().mode} hint={backend().mode === "replay" ? "recorded data, read-only" : "connected to the server"} />
            <Stat label="Access" value={s.auth_required ? "required" : "open"} hint={signedInByApp() ? "this app signs in by itself" : s.auth_required ? "API key needed" : "no keys yet"} />
            <Stat label="Uptime" value={`${Math.round(s.uptime_s / 60)} min`} />
          </>
        )}
      </ScreenHeader>
      {settings.isLoading ? (
        <Skeleton className="h-40" />
      ) : !s ? (
        <ErrorNote error={settings.error} />
      ) : (
        <>
          <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
            {system.data ? <SystemCard system={system.data} /> : null}
            <Providers providers={s.providers as unknown as ProviderStatus[]} />
            <OtherPrograms />
            {developerTools && <Card>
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
            </Card>}
            <CollectionPolicy />
            {backend().mode === "live" && <UsageCard />}
            {developerTools && <ReviewBudget />}
            <Card>
              <CardHeader><CardTitle className="flex items-center gap-2"><ShieldCheck className="size-4" /> When Lumen declines to answer</CardTitle></CardHeader>
              <CardBody>
                {developerTools ? (
                  <>
                    <Row label="Status">{s.calibration.calibrated ? "calibrated" : "uncalibrated defaults"}</Row>
                    <Row label="Target risk">{(s.calibration.target_risk * 100).toFixed(0)}% {riskShare(s.calibration.risk_kind)}</Row>
                    <Row label="Threshold">{s.calibration.threshold.toFixed(3)}</Row>
                    <Row label="Source">{s.calibration.source}</Row>
                  </>
                ) : (
                  <p className="text-sm text-muted">When your documents do not support an answer, Lumen says so instead of guessing.</p>
                )}
              </CardBody>
            </Card>
            {backend().mode === "live" ? <ApiKeys /> : <Card><CardBody><Empty icon={<KeyRound />} title="Keys are managed on a running server" /></CardBody></Card>}
            {backend().mode === "live" && <AgentSwitch />}
            {backend().mode === "live" && <BackupCard />}
            {backend().mode === "live" && <SkillsLink />}
            {backend().mode === "live" && <HelpLink />}
            <GoBackCard />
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
      <DeveloperTools />
    </div>
  );
}
