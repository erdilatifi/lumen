import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Square } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { useKeepResult, useRefreshOutputs } from "@/api/outputs";
import { keys } from "@/api/queries";
import type { Project, Starter, StarterResult } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input, Select, Textarea } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { addFiles, addPages, fileKeys, pageAddresses, useProjectFiles } from "@/lib/project-files";
import { said } from "@/lib/said";
import { problemsWith } from "@/lib/use-attachments";
import { StarterFiles } from "./starter-files";

const AT_MOST_PAGES = 10;

function pageProblem(text: string): string | undefined {
  const { pages, wrong } = pageAddresses(text);
  if (wrong.length) return `“${wrong[0]}” is not a web address. Addresses start with https://.`;
  if (pages.length > AT_MOST_PAGES) return `Lumen reads at most ${AT_MOST_PAGES} pages at once.`;
}

export function StarterForm({
  starter,
  project,
  projects,
  onProject,
  onBack,
  onMade,
}: {
  starter: Starter;
  project: string;
  projects: Project[];
  onProject: (id: string) => void;
  onBack: () => void;
  onMade: (output: string) => void;
}) {
  const id = useId();
  const client = useQueryClient();
  const keep = useKeepResult();
  const refreshOutputs = useRefreshOutputs();
  const files = useProjectFiles(project);
  const [fields, setFields] = useState<Record<string, string>>({});
  const [chosen, setChosen] = useState<string[]>([]);
  const [links, setLinks] = useState("");
  const [step, setStep] = useState("");
  const controller = useRef(new AbortController());
  useEffect(() => {
    controller.current = new AbortController();
    return () => controller.current.abort();
  }, []);

  const refresh = () => {
    void client.invalidateQueries({ queryKey: fileKeys(project) });
    void client.invalidateQueries({ queryKey: keys.collections });
  };
  const adding = useMutation({
    mutationFn: (picked: File[]) => addFiles(project, picked, controller.current.signal),
    onSuccess: ({ documents }) => setChosen((ids) => [...new Set([...ids, ...documents.map((d) => d.id)])]),
    onSettled: refresh,
  });
  const running = useMutation({
    mutationFn: async (): Promise<StarterResult> => {
      controller.current = new AbortController();
      const { signal } = controller.current;
      let document_ids = starter.files === "required" ? [] : chosen;
      let unread = 0;
      if (starter.files === "links") {
        setStep("Reading the pages…");
        const { pages } = pageAddresses(links);
        document_ids = (await addPages(project, pages, signal)).map((d) => d.id);
        unread = pages.length - document_ids.length;
      }
      setStep("Writing… This can take a minute.");
      const made = await backend().runStarter(starter.id, { project_id: project, fields, document_ids }, signal);
      return unread > 0 ? { ...made, notes: [...made.notes, unread === 1 ? "One page could not be read." : `${unread} pages could not be read.`] } : made;
    },
    onSuccess: (made) => {
      keep(made);
      onMade(made.output.id);
    },
    onError: () => refreshOutputs(project),
    onSettled: () => {
      setStep("");
      if (starter.files === "links") refresh();
    },
  });

  const documents = files.data?.documents ?? [];
  const linkProblem = pageProblem(links);
  const waiting = running.isPending || adding.isPending;
  const missing =
    starter.fields.some((f) => f.required && !fields[f.name]?.trim()) ||
    (starter.files === "required" && !documents.length) ||
    (starter.files === "several" && chosen.length < 2) ||
    (starter.files === "links" && (!links.trim() || !!linkProblem));

  return (
    <form
      aria-labelledby={`${id}-title`}
      className="space-y-6"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        if (!missing && !waiting) running.mutate();
      }}
    >
      <Button type="button" size="sm" variant="ghost" className="-ml-2.5" onClick={onBack}><ArrowLeft /> Home</Button>
      <header>
        <h1 id={`${id}-title`} className="text-2xl font-semibold tracking-tight">{starter.title}</h1>
        <p className="mt-1 text-sm text-muted">{starter.summary}</p>
      </header>
      <fieldset disabled={running.isPending} className="min-w-0 space-y-6">
        <legend className="sr-only">What Lumen needs to know</legend>
        {starter.fields.map((field, i) => {
          const props = {
            id: `${id}-${field.name}`,
            autoFocus: i === 0,
            required: field.required,
            maxLength: 4000,
            placeholder: field.example ? `For example: ${field.example}` : undefined,
            value: fields[field.name] ?? "",
          };
          const change = (value: string) => setFields((now) => ({ ...now, [field.name]: value }));
          return (
            <div key={field.name} className="space-y-1.5">
              <label htmlFor={props.id} className="text-sm font-medium">
                {field.label} {!field.required && <span className="font-normal text-faint">(not needed)</span>}
              </label>
              {field.long ? <Textarea {...props} className="min-h-32 resize-y" onChange={(e) => change(e.target.value)} /> : <Input {...props} onChange={(e) => change(e.target.value)} />}
            </div>
          );
        })}
        {starter.files === "links" && (
          <div className="space-y-1.5">
            <label htmlFor={`${id}-links`} className="text-sm font-medium">Which web pages should be read?</label>
            <Textarea id={`${id}-links`} required aria-describedby={`${id}-links-hint`} aria-invalid={!!linkProblem} value={links} placeholder={"https://example.org/article"} className="resize-y font-mono text-xs" onChange={(e) => setLinks(e.target.value)} />
            <p id={`${id}-links-hint`} className="text-xs text-muted">{linkProblem ?? "One address on each line. Lumen does not search the web itself yet, so it reads only the pages you name. They are kept with your files."}</p>
          </div>
        )}
        {projects.length > 1 && (
          <div className="space-y-1.5">
            <label htmlFor={`${id}-project`} className="text-sm font-medium">Project</label>
            <Select id={`${id}-project`} value={project} onChange={(e) => (setChosen([]), onProject(e.target.value))}>
              {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </Select>
          </div>
        )}
        {starter.files !== "links" && <StarterFiles use={starter.files} documents={documents} chosen={chosen} busy={waiting} onChoose={setChosen} onAdd={(picked) => adding.mutate(picked)} />}
        {adding.data && problemsWith({ pictures: 0, unsupported: adding.data.unsupported, tooLarge: adding.data.tooLarge }).map((problem) => <p key={problem} className="text-xs text-muted">{problem}</p>)}
        <ErrorNote error={said(files.error ?? adding.error)} />
      </fieldset>
      <ErrorNote error={said(running.error)} />
      <div className="flex flex-wrap items-center gap-3">
        {running.isPending ? (
          <Button type="button" variant="subtle" onClick={() => controller.current.abort()}><Square /> Stop</Button>
        ) : (
          <Button type="submit" disabled={missing || waiting}>Start</Button>
        )}
        <p role="status" className="text-xs text-muted">{step || (adding.isPending ? "Reading your files…" : "")}</p>
      </div>
    </form>
  );
}
