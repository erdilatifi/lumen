import { useMutation, useQuery } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { useId, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { connect, KEY_PROVIDERS } from "@/lib/first-run";
import { said } from "@/lib/said";
import { CONNECT_MODEL_TEXT } from "@/text/connect-model";

const box = "space-y-3 border border-line bg-surface p-4";

function KeyForm({ onConnected }: { onConnected: (notice: string | null) => void }) {
  const id = useId();
  const [name, setName] = useState("openai");
  const [key, setKey] = useState("");
  const [model, setModel] = useState("");
  const provider = KEY_PROVIDERS.find((p) => p.name === name)!;
  const wantsModel = !provider.usual;
  const adding = useMutation({
    mutationFn: () => connect({ provider: name, label: provider.label, base_url: provider.base_url, model: model.trim() || undefined, key: key.trim() }),
    onSuccess: ({ notice }) => {
      setKey("");
      onConnected(notice ?? null);
    },
  });
  const ready = !!key.trim() && (!wantsModel || !!model.trim()) && !adding.isPending;
  return (
    <form
      aria-labelledby={`${id}-title`}
      className={box}
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        if (ready) adding.mutate();
      }}
    >
      <h3 id={`${id}-title`} className="text-sm font-medium">{CONNECT_MODEL_TEXT.useAKey}</h3>
      <p id={`${id}-notice`} className="text-xs leading-5 text-muted">{CONNECT_MODEL_TEXT.sentTo(provider.label)}</p>
      <label className="grid gap-1.5 text-xs text-muted">
        {CONNECT_MODEL_TEXT.provider}
        <Select value={name} onChange={(e) => (setName(e.target.value), setModel(""), adding.reset())}>
          {KEY_PROVIDERS.map((p) => <option key={p.name} value={p.name}>{p.label}</option>)}
        </Select>
      </label>
      <label className="grid gap-1.5 text-xs text-muted">
        {CONNECT_MODEL_TEXT.key}
        <Input type="password" value={key} onChange={(e) => setKey(e.target.value)} autoComplete="off" spellCheck={false} required aria-describedby={`${id}-notice`} />
      </label>
      <label className="grid gap-1.5 text-xs text-muted">
        {wantsModel ? CONNECT_MODEL_TEXT.model : CONNECT_MODEL_TEXT.modelNotNeeded}
        <Input value={model} onChange={(e) => setModel(e.target.value)} autoComplete="off" spellCheck={false} required={wantsModel} placeholder={provider.usual ?? CONNECT_MODEL_TEXT.modelNameFrom(provider.label)} />
      </label>
      <Button type="submit" disabled={!ready}>{adding.isPending ? CONNECT_MODEL_TEXT.testingTheKey : CONNECT_MODEL_TEXT.connect}</Button>
      <ErrorNote error={said(adding.error)} />
    </form>
  );
}

function LocalModels({ onConnected }: { onConnected: (notice: string | null) => void }) {
  const [chosen, setChosen] = useState("");
  const servers = useQuery({ queryKey: ["local-servers"], queryFn: () => backend().localServers(), retry: false });
  const choices = (servers.data ?? []).flatMap((s) => s.models.map((model) => ({ id: `${s.base_url} ${model}`, model, server: s })));
  const choice = choices.find((c) => c.id === chosen) ?? choices[0];
  const adding = useMutation({
    mutationFn: ({ server, model }: (typeof choices)[number]) => connect({ provider: "local", label: server.name, base_url: server.base_url, model }),
    onSuccess: ({ notice }) => onConnected(notice ?? null),
  });
  return (
    <section aria-label={CONNECT_MODEL_TEXT.useAModelOn} className={box}>
      <h3 className="text-sm font-medium">{CONNECT_MODEL_TEXT.useAModelOn}</h3>
      <p className="text-xs leading-5 text-muted">{CONNECT_MODEL_TEXT.nothingYouWriteLeaves}</p>
      {servers.isFetching ? (
        <p role="status" className="text-xs text-muted">{CONNECT_MODEL_TEXT.lookingForModels}</p>
      ) : choice ? (
        <>
          <label className="grid gap-1.5 text-xs text-muted">
            {CONNECT_MODEL_TEXT.model}
            <Select value={choice.id} onChange={(e) => (setChosen(e.target.value), adding.reset())}>
              {choices.map((c) => <option key={c.id} value={c.id}>{c.model} ({c.server.name})</option>)}
            </Select>
          </label>
          <Button disabled={adding.isPending} onClick={() => adding.mutate(choice)}>{adding.isPending ? CONNECT_MODEL_TEXT.testingTheModel : CONNECT_MODEL_TEXT.useThisModel}</Button>
        </>
      ) : (
        <>
          {!servers.error && <p className="text-xs leading-5 text-muted">{CONNECT_MODEL_TEXT.noModelWasFound}</p>}
          <Button variant="outline" onClick={() => void servers.refetch()}><RefreshCw />{" "}{CONNECT_MODEL_TEXT.lookAgain}</Button>
        </>
      )}
      <ErrorNote error={said(adding.error ?? servers.error)} />
    </section>
  );
}

export function ConnectModel({ onConnected }: { onConnected: (notice: string | null) => void }) {
  return (
    <div className="space-y-3">
      <div className="grid gap-3 md:grid-cols-2">
        <KeyForm onConnected={onConnected} />
        <LocalModels onConnected={onConnected} />
      </div>
      <p className="text-xs leading-5 text-muted">{CONNECT_MODEL_TEXT.signingInWithChatgpt}</p>
    </div>
  );
}
