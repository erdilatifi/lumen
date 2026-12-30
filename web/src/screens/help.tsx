import { Bug, Download, HardDrive, Info, Stethoscope } from "lucide-react";
import { useHelp } from "@/api/queries";
import type { HelpInfo } from "@/api/types";
import { HelpAnswers } from "@/components/help-answers";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Empty, ErrorNote, ScreenHeader, Skeleton } from "@/components/ui/misc";
import { fileSize } from "@/lib/utils";
import { HELP_TEXT } from "@/text/help";
import { HELP_WORDS } from "@/text/help";

const STATUS = {
  ok: { tone: "supported", word: HELP_WORDS.fine },
  warn: { tone: "partial", word: HELP_WORDS.lookAtThis },
  fail: { tone: "unsupported", word: HELP_WORDS.problem },
} as const;

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-line/60 py-2 text-sm last:border-0">
      <span className="label-mono">{label}</span>
      <span className="min-w-0 break-all text-right font-mono text-xs">{value}</span>
    </div>
  );
}

function save(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  URL.revokeObjectURL(url);
}

function Crashes({ crashes }: { crashes: HelpInfo["crashes"] }) {
  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Bug className="size-4" />{" "}{HELP_TEXT.crashFiles}</CardTitle>
        <span className="text-xs text-faint">{HELP_TEXT.nothingIsSentBy}</span>
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        {crashes.length === 0 ? (
          <Empty icon={<Bug />} title={HELP_TEXT.noCrashFiles} />
        ) : (
          <>
            <p className="text-muted">
              {HELP_TEXT.aCrashFileSays}
            </p>
            <ul className="divide-y divide-line border border-line">
              {crashes.map((crash) => (
                <li key={crash.file} className="px-3 py-2">
                  <details>
                    <summary className="cursor-pointer font-mono text-xs">{new Date(crash.at_ms).toLocaleString()}</summary>
                    <pre className="mt-2 whitespace-pre-wrap break-all font-mono text-[0.6875rem] text-muted">{crash.text}</pre>
                    <Button size="sm" variant="ghost" onClick={() => save(crash.file, crash.text)}>
                      <Download />{" "}{HELP_TEXT.saveACopy}
                    </Button>
                  </details>
                </li>
              ))}
            </ul>
          </>
        )}
      </CardBody>
    </Card>
  );
}

function Status({ help }: { help: HelpInfo }) {
  return (
    <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
      <Card>
        <CardHeader><CardTitle className="flex items-center gap-2"><Info className="size-4" />{" "}{HELP_TEXT.thisLumen}</CardTitle></CardHeader>
        <CardBody>
          <Row label={HELP_TEXT.version} value={help.version} />
          <Row label={HELP_TEXT.channel} value={help.channel} />
          <Row label={HELP_TEXT.dataFolder} value={help.data_folder} />
          <Row label={HELP_TEXT.logs} value={help.has_log_files ? HELP_WORDS.inTheDataFolder : HELP_WORDS.inTheWindowThat} />
        </CardBody>
      </Card>
      <Card>
        <CardHeader><CardTitle className="flex items-center gap-2"><HardDrive className="size-4" />{" "}{HELP_TEXT.spaceUsed}</CardTitle></CardHeader>
        <CardBody>
          {help.parts.map((part) => <Row key={part.name} label={part.name} value={fileSize(part.bytes)} />)}
        </CardBody>
      </Card>
      <Card className="lg:col-span-2">
        <CardHeader><CardTitle className="flex items-center gap-2"><Stethoscope className="size-4" />{" "}{HELP_TEXT.checks}</CardTitle></CardHeader>
        <ul className="divide-y divide-line">
          {help.checks.map((check) => {
            const { tone, word } = STATUS[check.status as keyof typeof STATUS];
            return (
              <li key={check.name} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 py-3 text-sm">
                <span>{check.summary}</span>
                <Badge tone={tone}>{word}</Badge>
                {check.fix ? <p className="w-full text-xs text-muted">{HELP_TEXT.whatToDo}{" "}<code className="font-mono">{check.fix}</code></p> : null}
              </li>
            );
          })}
        </ul>
      </Card>
      <Crashes crashes={help.crashes} />
    </div>
  );
}

export default function HelpScreen() {
  const help = useHelp();
  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="03" title={HELP_TEXT.helpAndStatus} caption={HELP_TEXT.commonQuestionsVersionSpace} />
      <HelpAnswers />
      {help.isLoading ? (
        <Skeleton className="h-40" />
      ) : help.data ? (
        <Status help={help.data} />
      ) : help.error ? (
        <ErrorNote error={help.error} />
      ) : (
        <Empty icon={<Info />} title={HELP_TEXT.statusIsShownOn} />
      )}
    </div>
  );
}
