import { BookOpen } from "lucide-react";
import { useState } from "react";
import { backend, signedInByApp, storedApiKey } from "@/api/backend-context";
import { useApproveSkill, useForgetSkill, useSkillFile, useSkills } from "@/api/queries";
import type { SkillsView, SkillView } from "@/api/types";
import { Exact } from "@/components/exact";
import { KeyForm } from "@/components/key-prompt";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";

const STANDING = {
  new: { tone: "neutral", word: "not approved" },
  changed: { tone: "partial", word: "changed since you approved" },
  approved: { tone: "supported", word: "approved" },
} as const;

function Text({ label, text }: { label: string; text: string }) {
  return (
    <pre tabIndex={0} aria-label={label} className="max-h-80 overflow-auto whitespace-pre-wrap break-all border border-line p-2 text-xs">
      <Exact text={text} />
    </pre>
  );
}

function FileText({ name, path, digest }: { name: string; path: string; digest: string }) {
  const file = useSkillFile(name, path, digest);
  if (file.isLoading) return <Skeleton className="h-20" />;
  if (!file.data) return <ErrorNote error={file.error} />;
  return <Text label={`${path} of ${name}`} text={file.data.text} />;
}

function Facts({ skill }: { skill: SkillView }) {
  const facts = [
    ["Licence", skill.license],
    ["Needs", skill.compatibility],
    ["Asks for", skill.asks_for],
  ].filter((fact): fact is [string, string] => !!fact[1]);
  if (!facts.length && !skill.leaves_out_git) return null;
  return (
    <ul className="space-y-1 text-xs text-muted">
      {facts.map(([label, value]) => (
        <li key={label} className="break-all">
          {label}: <Exact text={value} />
        </li>
      ))}
      {skill.leaves_out_git && <li>Its .git folder is left out.</li>}
    </ul>
  );
}

function Contents({ skill }: { skill: SkillView }) {
  const [path, setPath] = useState<string | null>(null);
  return (
    <div className="space-y-3">
      <Facts skill={skill} />
      <Text label={`Instructions of ${skill.name}`} text={skill.instructions} />
      {skill.files.length > 0 && (
        <ul className="flex flex-wrap gap-2" aria-label={`Files of ${skill.name}`}>
          {skill.files.map((file) => (
            <li key={file} className="max-w-full">
              <Button className="h-auto min-h-7 max-w-full whitespace-normal break-all py-1 text-left" size="sm" variant={file === path ? "subtle" : "outline"} aria-pressed={file === path} onClick={() => setPath(file === path ? null : file)}>
                <Exact text={file} />
              </Button>
            </li>
          ))}
        </ul>
      )}
      {path && <FileText name={skill.name} path={path} digest={skill.digest} />}
    </div>
  );
}

function Skill({ skill, unproven }: { skill: SkillView; unproven: boolean }) {
  const [open, setOpen] = useState(false);
  const approve = useApproveSkill();
  const forget = useForgetSkill();
  const readOnly = backend().mode === "replay";
  const busy = approve.isPending || forget.isPending;
  const { tone, word } = STANDING[skill.standing];
  return (
    <li className="space-y-3 px-4 py-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
        <span className="min-w-0 flex-1 basis-60">
          <span className="block break-all text-sm font-medium">{skill.name}</span>
          <span className="mt-1 block text-xs text-muted">
            <Exact text={skill.description} />
          </span>
        </span>
        <Badge tone={tone}>{word}</Badge>
        <Button size="sm" variant="outline" aria-expanded={open} aria-label={`Read ${skill.name}`} onClick={() => setOpen(!open)}>
          {open ? "Close" : "Read"}
        </Button>
        {open && skill.standing !== "approved" && (
          <Button size="sm" aria-label={`Approve ${skill.name}`} disabled={readOnly || unproven || busy} onClick={() => approve.mutate({ name: skill.name, digest: skill.digest })}>
            Approve
          </Button>
        )}
        {skill.standing !== "new" && (
          <Button size="sm" variant="ghost" aria-label={`Take back ${skill.name}`} disabled={readOnly || busy} onClick={() => forget.mutate(skill.name)}>
            Take back
          </Button>
        )}
      </div>
      <ErrorNote error={approve.error ?? forget.error} />
      {open && <Contents skill={skill} />}
    </li>
  );
}

function Lists({ view }: { view: SkillsView }) {
  const unproven = backend().mode === "live" && !signedInByApp() && !storedApiKey();
  return (
    <>
      <p className="text-sm text-muted">
        A skill is a folder with instructions in <code className="break-all font-mono text-xs">{view.folder}</code>. Lumen uses one only after you approve it, and asks again when anything in it changes.
      </p>
      {unproven && view.skills.length > 0 && (
        <div className="space-y-2">
          <p className="text-xs text-muted">
            To approve a skill, this browser needs a key. Run <code className="font-mono">lumen key create &lt;name&gt;</code> on the computer the server runs on and enter the key here.
          </p>
          <KeyForm />
        </div>
      )}
      {view.skills.length > 0 ? (
        <ul className="brackets panel divide-y divide-line">
          {view.skills.map((skill) => (
            <Skill key={`${skill.name} ${skill.digest}`} skill={skill} unproven={unproven} />
          ))}
        </ul>
      ) : (
        <Empty icon={<BookOpen />} title="No skills in that folder" />
      )}
      {view.refused.length > 0 && (
        <Card>
          <CardHeader>
            <CardTitle>Refused</CardTitle>
          </CardHeader>
          <ul className="divide-y divide-line">
            {view.refused.map((skill) => (
              <li key={skill.folder} className="space-y-1 px-4 py-3">
                <p className="break-all font-mono text-xs">
                  <Exact text={skill.folder} />
                </p>
                <p className="break-all text-xs text-muted">
                  <Exact text={skill.reason} />
                </p>
              </li>
            ))}
          </ul>
        </Card>
      )}
    </>
  );
}

export default function SkillsScreen() {
  const skills = useSkills();
  const view = skills.data;
  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="03" title="Skills" caption="Instructions Lumen may follow once you approve them.">
        {view && <Stat label="Approved" value={view.skills.filter((skill) => skill.standing === "approved").length} />}
      </ScreenHeader>
      {backend().mode !== "live" ? (
        <Card>
          <CardBody>
            <Empty icon={<BookOpen />} title="Skills are managed on a running server" />
          </CardBody>
        </Card>
      ) : view ? (
        <>
          <ErrorNote error={skills.error} />
          <Lists view={view} />
        </>
      ) : skills.isLoading ? (
        <Skeleton className="h-40" />
      ) : (
        <ErrorNote error={skills.error} />
      )}
    </div>
  );
}
