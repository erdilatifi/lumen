import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import { Folder, Plus } from "lucide-react";
import { useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys, useProjects } from "@/api/queries";
import type { Project } from "@/api/types";
import { DeletedProjects } from "@/components/erase-project";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, SectionTitle, Skeleton } from "@/components/ui/misc";
import { NAME_LIMIT, privacyLabel } from "@/lib/project";
import { PROJECTS_TEXT } from "@/text/projects";

function NewProject() {
  const client = useQueryClient();
  const navigate = useNavigate();
  const [name, setName] = useState("");
  const create = useMutation({
    mutationFn: () => backend().createProject(name.trim()),
    onSuccess: (project) => {
      client.setQueryData(keys.project(project.id), project);
      void client.invalidateQueries({ queryKey: keys.projects, exact: true });
      return navigate({ to: "/projects/$id", params: { id: project.id } });
    },
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (name.trim() && !create.isPending) create.mutate();
  };
  return (
    <form onSubmit={submit} className="space-y-3">
      <div className="flex flex-wrap items-end gap-2">
        <label className="grid min-w-0 flex-1 gap-1.5 text-xs text-muted sm:max-w-sm">
          {PROJECTS_TEXT.newProject}
          <Input value={name} onChange={(e) => setName(e.target.value)} maxLength={NAME_LIMIT} placeholder={PROJECTS_TEXT.name} autoComplete="off" />
        </label>
        <Button type="submit" disabled={!name.trim() || create.isPending}>
          <Plus />{" "}{PROJECTS_TEXT.create}
        </Button>
      </div>
      <p className="text-xs text-muted">{PROJECTS_TEXT.aNameIsEnough}</p>
      <ErrorNote error={create.error} />
    </form>
  );
}

function ProjectList({ projects, label }: { projects: Project[]; label: string }) {
  return (
    <ul aria-label={label} className="border-t border-line">
      {projects.map((p) => (
        <li key={p.id} className="border-b border-line">
          <Link
            to="/projects/$id"
            params={{ id: p.id }}
            className="grid gap-x-6 gap-y-1 px-3 py-3.5 transition-colors hover:bg-raised focus-visible:-outline-offset-1 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center"
          >
            <span className="min-w-0">
              <span className="block truncate text-[0.9375rem]">{p.name}</span>
              {p.goal && <span className="mt-0.5 block truncate text-[0.8125rem] text-muted">{p.goal}</span>}
            </span>
            <span className="text-xs text-muted">{privacyLabel(p.llm_policy)}</span>
          </Link>
        </li>
      ))}
    </ul>
  );
}

export default function ProjectsScreen() {
  const projects = useProjects();
  const [showArchived, setShowArchived] = useState(false);
  const live = backend().mode === "live";
  const active = (projects.data ?? []).filter((p) => p.status === "active");
  const archived = (projects.data ?? []).filter((p) => p.status === "archived");
  return (
    <div className="mx-auto max-w-[960px] space-y-8 px-4 py-6 sm:px-6">
      <ScreenHeader index="04" title={PROJECTS_TEXT.projects} caption={PROJECTS_TEXT.keepTheGoalInstructions} />
      {!live ? (
        <Empty icon={<Folder />} title={PROJECTS_TEXT.noProjectsInThe}>{PROJECTS_TEXT.projectsAreKeptBy}</Empty>
      ) : (
        <>
          <NewProject />
          <section aria-labelledby="your-projects" className="space-y-3">
            <SectionTitle><span id="your-projects">{PROJECTS_TEXT.yourProjects}</span></SectionTitle>
            <ErrorNote error={projects.error} />
            {projects.isPending ? (
              <Skeleton className="h-32" />
            ) : active.length > 0 ? (
              <ProjectList projects={active} label={PROJECTS_TEXT.projects} />
            ) : (
              !projects.error && <p className="text-sm text-muted">{PROJECTS_TEXT.noProjectsYetGive}</p>
            )}
          </section>
          {archived.length > 0 && (
            <section className="space-y-3">
              <Button variant="ghost" size="sm" aria-expanded={showArchived} onClick={() => setShowArchived((shown) => !shown)}>
                {PROJECTS_TEXT.archivedToggle(showArchived ? PROJECTS_TEXT.hide : PROJECTS_TEXT.show, archived.length)}
              </Button>
              {showArchived && <ProjectList projects={archived} label={PROJECTS_TEXT.archivedProjects} />}
            </section>
          )}
          <DeletedProjects />
        </>
      )}
    </div>
  );
}
