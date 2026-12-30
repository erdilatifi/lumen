import { useState, type FormEvent } from "react";
import { useAgentSettings, useProjectFolder, useSetProjectFolder } from "@/api/agent";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { AGENT_FOLDER_TEXT } from "@/text/agent-folder";
import { AGENT_FOLDER_WORDS } from "@/text/agent-folder";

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
        <span id="project-folder">{AGENT_FOLDER_TEXT.folderForAgentTasks}</span>
      </SectionTitle>
      <p className="break-all text-sm">{current ?? AGENT_FOLDER_WORDS.noFolderTasksIn}</p>
      <form onSubmit={submit} className="flex flex-wrap gap-2">
        <Input aria-label={AGENT_FOLDER_TEXT.folderPath} className="min-w-0 flex-1" placeholder={AGENT_FOLDER_TEXT.fullPathOnThe} value={path} onChange={(e) => setPath(e.target.value)} />
        <Button type="submit" disabled={!path.trim() || change.isPending}>
          {AGENT_FOLDER_TEXT.useThisFolder}
        </Button>
        {current && (
          <Button type="button" variant="ghost" disabled={change.isPending} onClick={() => change.mutate(null)}>
            {AGENT_FOLDER_TEXT.remove}
          </Button>
        )}
      </form>
      <ErrorNote error={folder.error ?? change.error} />
    </section>
  );
}

export function AgentFolder({ project }: { project: string }) {
  const settings = useAgentSettings();
  return settings.data?.enabled ? <Folder project={project} /> : null;
}
