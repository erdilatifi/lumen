import { Link } from "@tanstack/react-router";
import { Bot, Square } from "lucide-react";
import { useRef, useState, type FormEvent } from "react";
import { useAgentOffer, useRepositories, useStartAgentTask, useStopAgentTask } from "@/api/agent";
import { lacksProof } from "@/api/backend-context";
import type { AgentLimits, AgentOffer, AgentTaskView } from "@/api/types";
import { Question } from "@/components/actions-list";
import { KeyForm } from "@/components/key-prompt";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/input";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { REVIEW } from "@/text/repository";

const LIMITS: { key: keyof AgentLimits; label: string }[] = [
  { key: "steps", label: "Steps" },
  { key: "seconds", label: "Seconds" },
  { key: "tokens", label: "Model tokens" },
];

const ENDINGS: Record<string, string> = {
  answered: "The task finished.",
  stopped: "You stopped the task.",
  step_limit: "The task stopped at its limit of steps.",
  time_limit: "The task stopped at its time limit.",
  cost_limit: "The task stopped at its limit of model tokens.",
  model_failed: "The model failed, so the task stopped.",
  failed: "The task failed.",
  changed: "Something the task relied on changed, so it stopped.",
  interrupted: "Lumen was closed or restarted, so the task stopped. It does not resume by itself.",
};

const newRequestId = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");

function Offered({ offer }: { offer: AgentOffer }) {
  return (
    <dl className="grid gap-x-4 gap-y-1 text-xs sm:grid-cols-[auto_1fr]">
      <dt className="text-muted">Model</dt>
      <dd className="break-all">
        {offer.model}, {offer.local ? "on this computer" : `run by ${offer.provider}${offer.host ? ` at ${offer.host}` : ""}`}
      </dd>
      <dt className="text-muted">Sent to it</dt>
      <dd>{offer.sends.join(", ")}</dd>
      <dt className="text-muted">Folder</dt>
      <dd className="break-all">{offer.folder ?? "None. The task cannot read or write files."}</dd>
      <dt className="text-muted">It can use</dt>
      <dd className="break-words">{offer.tools.join(", ")}</dd>
      {!offer.local && !offer.price_known && (
        <>
          <dt className="text-muted">Price</dt>
          <dd>Not known. Your provider may charge for it.</dd>
        </>
      )}
    </dl>
  );
}

interface AgentStartProps {
  conversation: string;
  project: string;
  text: string;
  onStarted: () => void;
  onClose: () => void;
}

export function AgentStart({ conversation, project, text, onStarted, onClose }: AgentStartProps) {
  const repositories = useRepositories(project);
  const [repository, setRepository] = useState<string>();
  const offer = useAgentOffer(conversation, repository);
  const start = useStartAgentTask(conversation);
  const request = useRef({ sent: "", id: "" });
  const [wanted, setWanted] = useState<Partial<Record<keyof AgentLimits, string>>>({});
  const unproven = lacksProof();
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!offer.data) return;
    const limits = Object.fromEntries(LIMITS.map(({ key }) => [key, Number(wanted[key] ?? offer.data.limits[key])]));
    const sent = JSON.stringify([text, limits, repository]);
    if (request.current.sent !== sent) request.current = { sent, id: newRequestId() };
    const { connection_id, model, host, folder, repository_id } = offer.data;
    const shown = { connection_id, model, host, folder, repository_id };
    start.mutate({ request_id: request.current.id, text, limits, repository_id, shown }, { onSuccess: onStarted });
  };
  return (
    <form aria-label="Start an agent task" onSubmit={submit} className="mb-2 space-y-3 border border-line-strong bg-bg p-3">
      <p className="text-sm">Lumen works on your text step by step and asks before it changes anything.</p>
      {!!repositories.data?.length && (
        <label className="grid gap-1 text-xs text-muted">
          Code repository
          <Select value={repository ?? ""} onChange={(e) => setRepository(e.target.value || undefined)}>
            <option value="">None</option>
            {repositories.data.map(({ id, path }) => (
              <option key={id} value={id}>
                {path}
              </option>
            ))}
          </Select>
          {repository && <span>The task works in a copy of its own on a new branch. Your files stay as they are.</span>}
        </label>
      )}
      {offer.isLoading && <Skeleton className="h-16" />}
      <ErrorNote error={offer.error} />
      {offer.data && (
        <>
          <Offered offer={offer.data} />
          <fieldset className="grid gap-2 sm:grid-cols-3">
            <legend className="mb-1 text-xs text-muted">Limits</legend>
            {LIMITS.map(({ key, label }) => (
              <label key={key} className="grid gap-1 text-xs text-muted">
                {label}
                <Input
                  type="number"
                  min={1}
                  max={offer.data.most_limits[key]}
                  value={wanted[key] ?? String(offer.data.limits[key])}
                  onChange={(e) => setWanted({ ...wanted, [key]: e.target.value })}
                  required
                />
              </label>
            ))}
          </fieldset>
        </>
      )}
      {unproven && (
        <div className="space-y-2">
          <p className="text-xs text-muted">
            To start a task this browser needs a key. Run <code className="font-mono">lumen key create &lt;name&gt;</code> on the computer the server runs on and enter the key here.
          </p>
          <KeyForm />
        </div>
      )}
      <ErrorNote error={start.error} />
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" size="sm" disabled={!offer.data || !text || unproven || start.isPending}>
          <Bot /> Start task
        </Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        {!text && <span className="text-xs text-muted">Write what the task should do in the box below.</span>}
      </div>
    </form>
  );
}

export function AgentTaskCard({ task }: { task: AgentTaskView }) {
  const stop = useStopAgentTask();
  const running = task.state === "running";
  const ending = ENDINGS[task.ending ?? task.state];
  return (
    <section aria-label="Agent task" className="space-y-3 border border-line bg-surface p-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="label-mono min-w-0 flex-1 text-muted">Agent task · {task.model}</span>
        <Badge tone={running ? "partial" : "neutral"}>{task.waiting.length ? "waiting for you" : task.state}</Badge>
        {running && (
          <Button size="sm" variant="subtle" disabled={task.stop_requested || stop.isPending} onClick={() => stop.mutate(task.id)}>
            <Square /> {task.stop_requested ? "Stopping…" : "Stop task"}
          </Button>
        )}
      </div>
      <p className="tabular text-xs text-muted">
        {task.steps} of {task.limits.steps} steps · {task.input_tokens + task.output_tokens} of {task.limits.tokens} model tokens
      </p>
      {running && <p className="text-xs text-muted">Closing this window does not stop the task.</p>}
      {!running && ending && <p className="text-sm">{ending}</p>}
      {task.note && <p className="whitespace-pre-wrap break-words text-xs text-muted">{task.note}</p>}
      {!running && <p className="text-xs text-muted">{task.checked ? "Parts of the answer were checked against what the task read." : "The answer was not checked against what the task read."}</p>}
      {task.repository_id && !running && (
        <Button asChild size="sm" variant="outline">
          <Link to="/tasks/$id/changes" params={{ id: task.id }}>{REVIEW.open}</Link>
        </Button>
      )}
      <ErrorNote error={stop.error} />
      {task.waiting.map((waiting) => (
        <div key={waiting.action_id} className="space-y-2 border border-line-strong bg-bg p-3">
          <p className="break-all text-sm">
            {waiting.tool}: {waiting.target}
          </p>
          <Question id={waiting.action_id} question={waiting.question} unproven={lacksProof()} />
        </div>
      ))}
      {task.actions.length > 0 && (
        <ul aria-label="What the task did" className="divide-y divide-line border-t border-line">
          {task.actions.map((action) => (
            <li key={action.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2">
              <span className="min-w-0 flex-1 basis-60 break-all text-xs">
                {action.tool}: {action.target}
              </span>
              <Badge tone={action.state === "done" ? "supported" : action.state === "waiting" ? "partial" : "neutral"}>{action.state}</Badge>
              {action.note && <p className="basis-full whitespace-pre-wrap break-all text-xs text-muted">{action.note}</p>}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
