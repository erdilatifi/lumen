import { useLocation } from "@tanstack/react-router";
import { CircleHelp } from "lucide-react";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";
import { HELP } from "@/text/help";

export function HelpAnswers() {
  const asked = useLocation({ select: (location) => location.hash });
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><CircleHelp className="size-4" /> {HELP.title}</CardTitle>
      </CardHeader>
      <div className="divide-y divide-line">
        {HELP.answers.map(({ topic, question, paragraphs, list, after }) => (
          <details
            key={`${topic}${asked === topic ? " asked" : ""}`}
            id={topic}
            open={asked === topic}
            ref={asked === topic ? (node) => node?.scrollIntoView?.({ block: "nearest" }) : undefined}
          >
            <summary className="cursor-pointer px-4 py-3 text-sm">{question}</summary>
            <div className="max-w-prose space-y-2 px-4 pb-4 text-sm leading-6 text-muted">
              {paragraphs.map((text) => <p key={text}>{text}</p>)}
              {list && <ul className="list-disc pl-5">{list.map((text) => <li key={text}>{text}</li>)}</ul>}
              {after && <p>{after}</p>}
            </div>
          </details>
        ))}
      </div>
    </Card>
  );
}
