import { Link } from "@tanstack/react-router";
import { useState, type FormEvent } from "react";
import { useAgentSettings, useProjectFolder, useSetProjectFolder } from "@/api/agent";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { REPOSITORIES } from "@/text/repository";

function Folder({ project }: { project: string }) {
  const folder = useProjectFolder(project);
  const change = useSetProjectFolder(project);
  const [path, setPath] = useState("");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (path.trim()) change.mutate(path.trim(), { onSuccess: () => setPath("") });
  };
  const current = folder.data?.path;
  return (
    <section aria-labelledby="project-folder" className="space-y-3">
      <SectionTitle>
        <span id="project-folder">Folder for agent tasks</span>
      </SectionTitle>
      <p className="break-all text-sm">{current ?? "No folder. Tasks in this project cannot read or write files."}</p>
      <form onSubmit={submit} className="flex flex-wrap gap-2">
        <Input aria-label="Folder path" className="min-w-0 flex-1" placeholder="Full path on the computer Lumen runs on" value={path} onChange={(e) => setPath(e.target.value)} />
        <Button type="submit" disabled={!path.trim() || change.isPending}>
          Use this folder
        </Button>
        {current && (
          <Button type="button" variant="ghost" disabled={change.isPending} onClick={() => change.mutate(null)}>
            Remove
          </Button>
        )}
      </form>
      <ErrorNote error={folder.error ?? change.error} />
    </section>
  );
}

function Code({ project }: { project: string }) {
  return (
    <section aria-labelledby="project-code" className="space-y-3">
      <SectionTitle>
        <span id="project-code">{REPOSITORIES.title}</span>
      </SectionTitle>
      <p className="text-xs text-muted">{REPOSITORIES.about}</p>
      <Button asChild variant="outline" size="sm">
        <Link to="/projects/$id/code" params={{ id: project }}>{REPOSITORIES.open}</Link>
      </Button>
    </section>
  );
}

export function AgentFolder({ project }: { project: string }) {
  const settings = useAgentSettings();
  if (!settings.data?.enabled) return null;
  return (
    <>
      <Folder project={project} />
      <Code project={project} />
    </>
  );
}
