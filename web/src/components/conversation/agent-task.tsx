import { Bot, Square } from "lucide-react";
import { useRef, useState, type FormEvent } from "react";
import { useAgentOffer, useStartAgentTask, useStopAgentTask } from "@/api/agent";
import { backend, signedInByApp, storedApiKey } from "@/api/backend-context";
import type { AgentLimits, AgentOffer, AgentTaskView } from "@/api/types";
import { Question } from "@/components/actions-list";
import { KeyForm } from "@/components/key-prompt";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { AGENT_TASK_TEXT } from "@/text/agent-task";
import { AGENT_TASK_WORDS } from "@/text/agent-task";

const LIMITS: { key: keyof AgentLimits; label: string }[] = [
  { key: "steps", label: AGENT_TASK_WORDS.steps },
  { key: "seconds", label: AGENT_TASK_WORDS.seconds },
  { key: "tokens", label: AGENT_TASK_WORDS.modelTokens },
];

const ENDINGS: Record<string, string> = {
  answered: AGENT_TASK_WORDS.theTaskFinished,
  stopped: AGENT_TASK_WORDS.youStoppedTheTask,
  step_limit: AGENT_TASK_WORDS.theTaskStoppedAt,
  time_limit: AGENT_TASK_WORDS.theTaskStoppedAt2,
  cost_limit: AGENT_TASK_WORDS.theTaskStoppedAt3,
  model_failed: AGENT_TASK_WORDS.theModelFailedSo,
  failed: AGENT_TASK_WORDS.theTaskFailed,
  changed: AGENT_TASK_WORDS.somethingTheTaskRelied,
  interrupted: AGENT_TASK_WORDS.lumenWasClosedOr,
};

const newRequestId = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");

const lacksProof = () => backend().mode === "live" && !signedInByApp() && !storedApiKey();

function Offered({ offer }: { offer: AgentOffer }) {
  return (
    <dl className="grid gap-x-4 gap-y-1 text-xs sm:grid-cols-[auto_1fr]">
      <dt className="text-muted">{AGENT_TASK_TEXT.model}</dt>
      <dd className="break-all">
        {offer.model}, {offer.local ? AGENT_TASK_TEXT.onThisComputer : AGENT_TASK_WORDS.runBy(offer.provider, offer.host ? ` at ${offer.host}` : "")}
      </dd>
      <dt className="text-muted">{AGENT_TASK_TEXT.sentToIt}</dt>
      <dd>{offer.sends.join(", ")}</dd>
      <dt className="text-muted">{AGENT_TASK_TEXT.folder}</dt>
      <dd className="break-all">{offer.folder ?? "None. The task cannot read or write files."}</dd>
      <dt className="text-muted">{AGENT_TASK_TEXT.itCanUse}</dt>
      <dd className="break-words">{offer.tools.join(", ")}</dd>
      {!offer.local && !offer.price_known && (
        <>
          <dt className="text-muted">{AGENT_TASK_TEXT.price}</dt>
          <dd>{AGENT_TASK_TEXT.notKnownYourProvider}</dd>
        </>
      )}
    </dl>
  );
}

export function AgentStart({ conversation, text, onStarted, onClose }: { conversation: string; text: string; onStarted: () => void; onClose: () => void }) {
  const offer = useAgentOffer(conversation);
  const start = useStartAgentTask(conversation);
  const request = useRef({ sent: "", id: "" });
  const [wanted, setWanted] = useState<Partial<Record<keyof AgentLimits, string>>>({});
  const unproven = lacksProof();
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!offer.data) return;
    const limits = Object.fromEntries(LIMITS.map(({ key }) => [key, Number(wanted[key] ?? offer.data.limits[key])]));
    const sent = JSON.stringify([text, limits]);
    if (request.current.sent !== sent) request.current = { sent, id: newRequestId() };
    const { connection_id, model, host, folder } = offer.data;
    start.mutate({ request_id: request.current.id, text, limits, shown: { connection_id, model, host, folder } }, { onSuccess: onStarted });
  };
  return (
    <form aria-label={AGENT_TASK_TEXT.startAnAgentTask} onSubmit={submit} className="mb-2 space-y-3 border border-line-strong bg-bg p-3">
      <p className="text-sm">{AGENT_TASK_TEXT.lumenWorksOnYour}</p>
      {offer.isLoading && <Skeleton className="h-16" />}
      <ErrorNote error={offer.error} />
      {offer.data && (
        <>
          <Offered offer={offer.data} />
          <fieldset className="grid gap-2 sm:grid-cols-3">
            <legend className="mb-1 text-xs text-muted">{AGENT_TASK_TEXT.limits}</legend>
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
            {AGENT_TASK_TEXT.toStartATask}{" "}<code className="font-mono">lumen key create &lt;name&gt;</code>{" "}{AGENT_TASK_TEXT.onTheComputerThe}
          </p>
          <KeyForm />
        </div>
      )}
      <ErrorNote error={start.error} />
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" size="sm" disabled={!offer.data || !text || unproven || start.isPending}>
          <Bot />{" "}{AGENT_TASK_TEXT.startTask}
        </Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>
          {AGENT_TASK_TEXT.cancel}
        </Button>
        {!text && <span className="text-xs text-muted">{AGENT_TASK_TEXT.writeWhatTheTask}</span>}
      </div>
    </form>
  );
}

export function AgentTaskCard({ task }: { task: AgentTaskView }) {
  const stop = useStopAgentTask();
  const running = task.state === "running";
  const ending = ENDINGS[task.ending ?? task.state];
  return (
    <section aria-label={AGENT_TASK_TEXT.agentTask} className="space-y-3 border border-line bg-surface p-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="label-mono min-w-0 flex-1 text-muted">{AGENT_TASK_TEXT.title(task.model)}</span>
        <Badge tone={running ? "partial" : "neutral"}>{task.waiting.length ? AGENT_TASK_TEXT.waitingForYou : task.state}</Badge>
        {running && (
          <Button size="sm" variant="subtle" disabled={task.stop_requested || stop.isPending} onClick={() => stop.mutate(task.id)}>
            <Square /> {task.stop_requested ? AGENT_TASK_TEXT.stopping : AGENT_TASK_TEXT.stopTask}
          </Button>
        )}
      </div>
      <p className="tabular text-xs text-muted">
        {AGENT_TASK_TEXT.used(task.steps, task.limits.steps, task.input_tokens + task.output_tokens, task.limits.tokens)}
      </p>
      {running && <p className="text-xs text-muted">{AGENT_TASK_TEXT.closingThisWindowDoes}</p>}
      {!running && ending && <p className="text-sm">{ending}</p>}
      {task.note && <p className="whitespace-pre-wrap break-words text-xs text-muted">{task.note}</p>}
      {!running && <p className="text-xs text-muted">{task.checked ? AGENT_TASK_TEXT.partsOfTheAnswer : AGENT_TASK_TEXT.theAnswerWasNot}</p>}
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
        <ul aria-label={AGENT_TASK_TEXT.whatTheTaskDid} className="divide-y divide-line border-t border-line">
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
