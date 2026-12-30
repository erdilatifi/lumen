import { useMutation, useQuery } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { useId, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { connect, KEY_PROVIDERS } from "@/lib/first-run";
import { said } from "@/lib/said";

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
      <h3 id={`${id}-title`} className="text-sm font-medium">Use a key</h3>
      <p id={`${id}-notice`} className="text-xs leading-5 text-muted">What you write is sent to {provider.label} to get an answer, and its rules for keeping text apply. Your use is paid through your account there.</p>
      <label className="grid gap-1.5 text-xs text-muted">
        Provider
        <Select value={name} onChange={(e) => (setName(e.target.value), setModel(""), adding.reset())}>
          {KEY_PROVIDERS.map((p) => <option key={p.name} value={p.name}>{p.label}</option>)}
        </Select>
      </label>
      <label className="grid gap-1.5 text-xs text-muted">
        Key
        <Input type="password" value={key} onChange={(e) => setKey(e.target.value)} autoComplete="off" spellCheck={false} required aria-describedby={`${id}-notice`} />
      </label>
      <label className="grid gap-1.5 text-xs text-muted">
        {wantsModel ? "Model" : "Model (not needed)"}
        <Input value={model} onChange={(e) => setModel(e.target.value)} autoComplete="off" spellCheck={false} required={wantsModel} placeholder={provider.usual ?? `The model name from ${provider.label}`} />
      </label>
      <Button type="submit" disabled={!ready}>{adding.isPending ? "Testing the key…" : "Connect"}</Button>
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
    <section aria-label="Use a model on this computer" className={box}>
      <h3 className="text-sm font-medium">Use a model on this computer</h3>
      <p className="text-xs leading-5 text-muted">Nothing you write leaves this computer.</p>
      {servers.isFetching ? (
        <p role="status" className="text-xs text-muted">Looking for models…</p>
      ) : choice ? (
        <>
          <label className="grid gap-1.5 text-xs text-muted">
            Model
            <Select value={choice.id} onChange={(e) => (setChosen(e.target.value), adding.reset())}>
              {choices.map((c) => <option key={c.id} value={c.id}>{c.model} ({c.server.name})</option>)}
            </Select>
          </label>
          <Button disabled={adding.isPending} onClick={() => adding.mutate(choice)}>{adding.isPending ? "Testing the model…" : "Use this model"}</Button>
        </>
      ) : (
        <>
          {!servers.error && <p className="text-xs leading-5 text-muted">No model was found. Start a program such as Ollama or LM Studio, load a model in it, and look again.</p>}
          <Button variant="outline" onClick={() => void servers.refetch()}><RefreshCw /> Look again</Button>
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
      <p className="text-xs leading-5 text-muted">Signing in with ChatGPT or Copilot: waiting for the provider's permission. Until then, use a key.</p>
    </div>
  );
}
