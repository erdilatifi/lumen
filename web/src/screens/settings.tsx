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
import { SETTINGS_TEXT } from "@/text/settings";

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
    <div className="grid grid-cols-2 gap-px border border-line bg-line sm:grid-cols-4" role="list" aria-label={SETTINGS_TEXT.hardwareProfiles}>
      {tiers.map((t) => (
        <div
          key={t}
          role="listitem"
          aria-current={t === active ? "true" : undefined}
          className={`px-2 py-2 text-center ${t === active ? "bg-fg text-bg" : "bg-bg text-faint"}`}
        >
          <div className="font-mono text-[0.6875rem] uppercase tracking-wider">{t}</div>
          <div className="mt-0.5 font-mono text-[0.625rem]">{t === auto ? SETTINGS_TEXT.detected : "\u00a0"}</div>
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
        <CardTitle className="flex items-center gap-2"><Cpu className="size-4" /> {developerTools ? SETTINGS_TEXT.hardwareProfile : SETTINGS_TEXT.thisComputer}</CardTitle>
        {developerTools && (
          <span className="text-xs text-faint">
            {SETTINGS_TEXT.profileFrom(profile.name, profile.source)}
            {profile.overrides.length ? ` · overridden by ${profile.overrides.join(", ")}` : ""}
          </span>
        )}
      </CardHeader>
      <CardBody className="space-y-4">
        {developerTools && <TierLadder active={profile.name} auto={profile.auto} />}
        <div className={cn("grid grid-cols-1 gap-6", developerTools && "md:grid-cols-2")}>
          <div>
            <Row label={SETTINGS_TEXT.memory}>{SETTINGS_TEXT.memorySize(String(gb(hw.total_ram_mb)), String(gb(hw.available_ram_mb)))}</Row>
            <Row label={SETTINGS_TEXT.cores}>{SETTINGS_TEXT.coreCount(hw.physical_cores, hw.logical_cores)}</Row>
            <Row label={SETTINGS_TEXT.platform}>{hw.os} · {hw.arch}</Row>
            {developerTools && <Row label={SETTINGS_TEXT.executionProviders}>{hw.execution_providers.length ? hw.execution_providers.join(", ") : SETTINGS_TEXT.noneReported}</Row>}
            <div className="mt-3 space-y-3">
              {usedRam != null && hw.total_ram_mb ? <Gauge label={SETTINGS_TEXT.ramInUse} used={usedRam} total={hw.total_ram_mb} /> : null}
              {developerTools && <Gauge label={SETTINGS_TEXT.cpuBudget} used={runtime.cpu_budget} total={hw.logical_cores} />}
            </div>
          </div>
          {developerTools && (
            <div>
              <Row label={SETTINGS_TEXT.threads}>{SETTINGS_TEXT.threadBudget(runtime.cpu_budget, runtime.ort_threads, runtime.tokio_threads, runtime.rayon_threads)}</Row>
              <Row label={SETTINGS_TEXT.onnxPool}>{runtime.ort_pool}</Row>
              <Row label={SETTINGS_TEXT.queryEmbedBatch}>{SETTINGS_TEXT.batch(runtime.embed_batch, runtime.embed_window_ms)}</Row>
              <Row label={SETTINGS_TEXT.latencyBudget}>{runtime.latency_budget_ms ? `${(runtime.latency_budget_ms / 1000).toFixed(0)} s` : SETTINGS_TEXT.off}</Row>
              <Row label={SETTINGS_TEXT.vectorCodes}>{SETTINGS_TEXT.vectorBits(runtime.vector_bits)}</Row>
              <Row label={SETTINGS_TEXT.verifier}>{quality.verifier}</Row>
              <Row label={SETTINGS_TEXT.rerankReader}>{quality.rerank ? `top ${quality.rerank_top_n}` : SETTINGS_TEXT.off} · {quality.reader ?? "off"}</Row>
            </div>
          )}
        </div>
        {developerTools && (
          <p className="text-xs text-faint">
            {SETTINGS_TEXT.biggerProfilesAddThreads}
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
        <CardTitle className="flex items-center gap-2"><Plug className="size-4" />{" "}{SETTINGS_TEXT.aiServices}</CardTitle>
        {developerTools && <span className="text-xs text-faint">{SETTINGS_TEXT.fromConfigsProvidersYaml}</span>}
      </CardHeader>
      <ul className="divide-y divide-line">
        {providers.filter((p) => developerTools || !p.named_only).map((p) => (
          <li key={p.name} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 py-3">
            <div className="flex items-center gap-2 text-sm font-medium">
              {p.name}
              {p.local ? <Badge tone="supported">{SETTINGS_TEXT.thisComputer2}</Badge> : <Badge tone="partial">{SETTINGS_TEXT.online}</Badge>}
            </div>
            <div className="ml-auto flex items-center gap-1.5">
              {developerTools && <Badge tone={breakerTone[p.breaker]}>{SETTINGS_TEXT.breaker(p.breaker.replace("_", " "))}</Badge>}
              {p.available ? <Badge tone="supported">{SETTINGS_TEXT.configured}</Badge> : <Badge tone="unsupported">{SETTINGS_TEXT.needsKey}</Badge>}
            </div>
            <div className="w-full break-all font-mono text-[0.6875rem] text-faint">
              {developerTools ? `${p.model} · ${p.base_url} · ${keyState(p)}` : keyState(p)}
            </div>
            {p.base_url === OPENAI_ADDRESS && <p className="w-full text-xs text-muted">{SETTINGS_TEXT.notYetTriedWith}</p>}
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
      <CardHeader><CardTitle className="flex items-center gap-2"><LifeBuoy className="size-4" />{" "}{SETTINGS_TEXT.helpAndStatus}</CardTitle></CardHeader>
      <CardBody className="flex items-center justify-between gap-4 text-sm">
        <span className="text-muted">{crashes === 0 ? SETTINGS_TEXT.versionSpaceUsedAnd : `${crashes} crash ${crashes === 1 ? "file" : "files"} saved.`}</span>
        <Link to="/help" className="underline underline-offset-4">{SETTINGS_TEXT.open}</Link>
      </CardBody>
    </Card>
  );
}

function SkillsLink() {
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><BookOpen className="size-4" />{" "}{SETTINGS_TEXT.skills}</CardTitle></CardHeader>
      <CardBody className="flex items-center justify-between gap-4 text-sm">
        <span className="text-muted">{SETTINGS_TEXT.readAndApproveThe}</span>
        <Link to="/skills" className="underline underline-offset-4">{SETTINGS_TEXT.open}</Link>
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
        <CardTitle className="flex items-center gap-2"><KeyRound className="size-4" />{" "}{SETTINGS_TEXT.apiKeys}</CardTitle>
        <span className="text-xs text-faint">{SETTINGS_TEXT.onceAnyKeyExists}</span>
      </CardHeader>
      <CardBody className="space-y-4">
        {unproven ? (
          <p className="text-xs text-muted">{SETTINGS_TEXT.toMakeTheFirst}{" "}<code className="font-mono">lumen key create &lt;name&gt;</code>{SETTINGS_TEXT.thenSaveTheKey}</p>
        ) : (
          <form onSubmit={submit} className="flex gap-2">
            <Input aria-label={SETTINGS_TEXT.keyName} placeholder={SETTINGS_TEXT.keyNameEG} value={name} onChange={(e) => setName(e.target.value)} disabled={readOnly} />
            <Button type="submit" disabled={readOnly || !name.trim() || create.isPending}>{SETTINGS_TEXT.create}</Button>
          </form>
        )}
        {created && (
          <div className="rounded-md border border-supported/40 bg-supported/10 p-3 text-sm">
            <p className="mb-2 text-xs text-muted">{SETTINGS_TEXT.copyThisKeyNow}</p>
            <div className="flex items-center gap-2">
              <code className="min-w-0 flex-1 select-all break-all font-mono text-xs">{created}</code>
              <Button size="sm" variant="ghost" onClick={() => void navigator.clipboard?.writeText(created)} aria-label={SETTINGS_TEXT.copyKey}><Copy /></Button>
            </div>
          </div>
        )}
        <ErrorNote error={create.error ?? revoke.error} />
        {signedInByApp() ? (
          <p className="text-xs text-muted">{SETTINGS_TEXT.thisAppSignsIn}</p>
        ) : (
          <div className="space-y-2">
            <p className="text-xs text-muted">{storedApiKey() ? SETTINGS_TEXT.thisBrowserSendsA : SETTINGS_TEXT.thisBrowserSendsNo}</p>
            <KeyForm label={SETTINGS_TEXT.saveKey} />
          </div>
        )}
        {list.data?.length ? (
          <ul className="divide-y divide-line border border-line">
            {list.data.map((k) => (
              <li key={k.id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <span className="flex-1">{k.name}</span>
                <span className="font-mono text-[0.6875rem] text-faint">{SETTINGS_TEXT.keyUse(k.prefix, timeAgo(k.created_at), k.last_used_at ? timeAgo(k.last_used_at) : null)}</span>
                {k.revoked ? (
                  <Badge tone="unsupported">{SETTINGS_TEXT.revoked}</Badge>
                ) : (
                  <Button size="sm" variant="ghost" onClick={() => revoke.mutate(k.id)} disabled={readOnly} aria-label={SETTINGS_TEXT.revoke(k.name)}><Trash2 /></Button>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-xs text-faint">{signedInByApp() ? SETTINGS_TEXT.noKeysOnlyThis : SETTINGS_TEXT.noKeysTheServer}</p>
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
        <CardTitle className="flex items-center gap-2"><Lock className="size-4" /> {SETTINGS_TEXT.privacyFor(collection.name)}</CardTitle>
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        <Select value={collection.llm_policy} onChange={(e) => update.mutate(e.target.value)} disabled={backend().mode === "replay"} aria-label={SETTINGS_TEXT.aiModelUse}>
          <option value="local_only">{SETTINGS_TEXT.thisComputerOnly}</option>
          <option value="remote_allowed">{SETTINGS_TEXT.onlineServicesAllowed}</option>
          {collection.llm_policy === "ask_each_time" && <option value="ask_each_time">{policyName("ask_each_time")}</option>}
          <option value="no_llm">{SETTINGS_TEXT.noAiWriting}</option>
        </Select>
        {developerTools ? (
          <p className="text-xs text-muted">
            {SETTINGS_TEXT.withThisComputerOnly}
          </p>
        ) : (
          <p className="text-xs text-muted">{POLICY_HELP[collection.llm_policy]}</p>
        )}
        <p className="text-xs"><HelpTopicLink topic="models">{SETTINGS_TEXT.onThisComputerOr}</HelpTopicLink></p>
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
      <CardHeader><CardTitle className="flex items-center gap-2"><ListChecks className="size-4" />{" "}{SETTINGS_TEXT.reviewBudget}</CardTitle></CardHeader>
      <CardBody className="space-y-3 text-sm">
        <form
          className="flex items-center gap-2"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            if (valid) save.mutate(parsed);
          }}
        >
          <label htmlFor="review-budget" className="text-muted">{SETTINGS_TEXT.claimsPerPersonPer}</label>
          <Input id="review-budget" type="number" min={0} max={s.max_daily_budget} className="w-24" value={shown} onChange={(e) => setDraft(e.target.value)} />
          <Button type="submit" size="sm" disabled={!valid || save.isPending || draft === null || parsed === s.daily_budget}>{SETTINGS_TEXT.save}</Button>
        </form>
        <p className="text-xs text-muted">
          {SETTINGS_TEXT.reviewerBudget(s.default_daily_budget)}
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
      <CardHeader><CardTitle className="flex items-center gap-2"><Wrench className="size-4" />{" "}{SETTINGS_TEXT.developerTools}</CardTitle></CardHeader>
      <CardBody className="flex items-center justify-between gap-4 text-sm">
        <p id="developer-tools-help" className="text-muted">
          {SETTINGS_TEXT.addsObservatoryLabCertify}
        </p>
        <Switch checked={developerTools} onCheckedChange={setDeveloperTools} aria-label={SETTINGS_TEXT.developerTools} aria-describedby="developer-tools-help" />
      </CardBody>
    </Card>
  );
}

export default function SettingsScreen() {
  const settings = useSettings();
  const system = useSystem();
  const { theme, toggleTheme, developerTools } = useApp();
  const s = settings.data;
  const replay = backend().mode === "replay";
  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="03" title={SETTINGS_TEXT.settings} caption={SETTINGS_TEXT.aiServicesAccessAnd}>
        {s && (
          <>
            <Stat label={SETTINGS_TEXT.version} value={s.version} />
            <Stat label={SETTINGS_TEXT.mode} value={backend().mode} hint={replay ? SETTINGS_TEXT.recordedDataReadOnly : SETTINGS_TEXT.connectedToTheServer} />
            <Stat label={SETTINGS_TEXT.access} value={s.auth_required ? SETTINGS_TEXT.required : SETTINGS_TEXT.openAccess} hint={signedInByApp() ? SETTINGS_TEXT.thisAppSignsIn2 : s.auth_required ? SETTINGS_TEXT.apiKeyNeeded : SETTINGS_TEXT.noKeysYet} />
            <Stat label={SETTINGS_TEXT.uptime} value={SETTINGS_TEXT.minutes(Math.round(s.uptime_s / 60))} />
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
              <CardHeader><CardTitle className="flex items-center gap-2"><Server className="size-4" />{" "}{SETTINGS_TEXT.defaultPipeline}</CardTitle></CardHeader>
              <CardBody>
                <Row label={SETTINGS_TEXT.name}>{s.pipeline.name}</Row>
                <Row label={SETTINGS_TEXT.chunker}>{SETTINGS_TEXT.chunkerShape(s.pipeline.chunker.kind, s.pipeline.chunker.max_tokens, s.pipeline.chunker.overlap_tokens)}</Row>
                <Row label={SETTINGS_TEXT.embedder}>{s.pipeline.embedder}</Row>
                <Row label={SETTINGS_TEXT.vectorBackend}>{s.vector_backend}</Row>
                <Row label={SETTINGS_TEXT.retrieval}>{SETTINGS_TEXT.retrievalShape(s.pipeline.retrieval.dense_k, s.pipeline.retrieval.keyword_k, s.pipeline.retrieval.fused_k)}</Row>
                <Row label={SETTINGS_TEXT.rerank}>{s.pipeline.rerank.enabled ? `${s.pipeline.rerank.model}, top ${s.pipeline.rerank.top_n}` : SETTINGS_TEXT.off}</Row>
                <Row label={SETTINGS_TEXT.contextBudget}>{SETTINGS_TEXT.tokenCount(s.pipeline.pack.budget_tokens)}</Row>
                <Row label={SETTINGS_TEXT.verifier}>{s.pipeline.verify.enabled ? s.pipeline.verify.model : SETTINGS_TEXT.off}</Row>
              </CardBody>
            </Card>}
            <CollectionPolicy />
            {backend().mode === "live" && <UsageCard />}
            {developerTools && <ReviewBudget />}
            <Card>
              <CardHeader><CardTitle className="flex items-center gap-2"><ShieldCheck className="size-4" />{" "}{SETTINGS_TEXT.whenLumenDeclinesTo}</CardTitle></CardHeader>
              <CardBody>
                {developerTools ? (
                  <>
                    <Row label={SETTINGS_TEXT.status}>{s.calibration.calibrated ? SETTINGS_TEXT.calibrated : SETTINGS_TEXT.uncalibratedDefaults}</Row>
                    <Row label={SETTINGS_TEXT.targetRisk}>{(s.calibration.target_risk * 100).toFixed(0)}% {riskShare(s.calibration.risk_kind)}</Row>
                    <Row label={SETTINGS_TEXT.threshold}>{s.calibration.threshold.toFixed(3)}</Row>
                    <Row label={SETTINGS_TEXT.source}>{s.calibration.source}</Row>
                  </>
                ) : (
                  <p className="text-sm text-muted">{SETTINGS_TEXT.whenYourDocumentsDo}</p>
                )}
              </CardBody>
            </Card>
            {backend().mode === "live" ? <ApiKeys /> : <Card><CardBody><Empty icon={<KeyRound />} title={SETTINGS_TEXT.keysAreManagedOn} /></CardBody></Card>}
            {backend().mode === "live" && <AgentSwitch />}
            {backend().mode === "live" && <BackupCard />}
            {backend().mode === "live" && <SkillsLink />}
            {backend().mode === "live" && <HelpLink />}
            <GoBackCard />
            <Card>
              <CardHeader><CardTitle>{SETTINGS_TEXT.appearance}</CardTitle></CardHeader>
              <CardBody className="flex items-center justify-between text-sm">
                <span className="text-muted">{SETTINGS_TEXT.theme}</span>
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
