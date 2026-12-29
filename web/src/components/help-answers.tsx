import { useLocation } from "@tanstack/react-router";
import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";
import type { HelpTopic } from "@/components/help-topic-link";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";

const ANSWERS: { topic: HelpTopic; question: string; answer: ReactNode }[] = [
  {
    topic: "connect",
    question: "How do I connect a folder?",
    answer: (
      <p>
        Open Knowledge. If there is no collection yet, create one. Type the full path of a folder, or use Choose folder where the button is shown, then Look at folder. Lumen first shows what it would read. It reads nothing until you choose Start reading, and it changes nothing in the folder.
      </p>
    ),
  },
  {
    topic: "marks",
    question: "What do the marks on an answer mean?",
    answer: (
      <>
        <p>Lumen compares each sentence with the passages it cites and marks it:</p>
        <ul className="list-disc pl-5">
          <li>Supported: the passages say this.</li>
          <li>Partly supported: the passages say only part of it.</li>
          <li>Unsupported: the passages do not say this.</li>
          <li>Contradicted: the cited source says something different.</li>
          <li>A dashed line: the source changed or is out of date.</li>
        </ul>
        <p>The check can be wrong, and it does not tell you that your document is right. Open the source when it matters.</p>
      </>
    ),
  },
  {
    topic: "not-found",
    question: "Why does Lumen say it found no answer?",
    answer: (
      <p>
        Your documents do not mention what you asked about, or do not say enough to support an answer. Lumen says so instead of guessing. Check that the folder is connected to the collection you are asking, look for files it could not read under Knowledge, and try the words your documents use.
      </p>
    ),
  },
  {
    topic: "models",
    question: "Is the AI model on this computer or online?",
    answer: (
      <p>
        A new collection is set to “this computer only”: no online AI service reads it. If you choose “online services allowed” under Privacy in Settings and an online service is set up, that service can see your question and passages from your documents. “No AI writing” keeps every AI model from writing answers.
      </p>
    ),
  },
  {
    topic: "data",
    question: "Where is my data, and how do I remove it?",
    answer: (
      <>
        <p>
          Your data is in the data folder shown under This Lumen on this page. Downloaded models are kept in .cache/lumen/models in your home folder, unless that place was changed.
        </p>
        <p>
          Removing a folder takes its files out of search, but Lumen keeps the text it has read. Your own files are never deleted. To delete everything, quit Lumen, then delete the data folder and the models folder. Keys for AI services are in your computer's password store, and backups you exported stay where you put them.
        </p>
      </>
    ),
  },
  {
    topic: "backup",
    question: "How do I make a backup?",
    answer: (
      <p>
        Open Settings. Under Backup and restore, give the full path of a folder and choose Export everything. Keys are not part of the backup. To go back to a backup, give its folder under the same heading and choose Restore.
      </p>
    ),
  },
];

export function HelpAnswers() {
  const asked = useLocation({ select: (location) => location.hash });
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><CircleHelp className="size-4" /> Common questions</CardTitle>
      </CardHeader>
      <div className="divide-y divide-line">
        {ANSWERS.map(({ topic, question, answer }) => (
          <details
            key={`${topic}${asked === topic ? " asked" : ""}`}
            id={topic}
            open={asked === topic}
            ref={asked === topic ? (node) => node?.scrollIntoView?.({ block: "nearest" }) : undefined}
          >
            <summary className="cursor-pointer px-4 py-3 text-sm">{question}</summary>
            <div className="max-w-prose space-y-2 px-4 pb-4 text-sm leading-6 text-muted">{answer}</div>
          </details>
        ))}
      </div>
    </Card>
  );
}
