import { Hourglass } from "lucide-react";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";

const waiting = [
  { name: "Claude Code", instead: "Use an Anthropic API key instead (ANTHROPIC_API_KEY)." },
  { name: "Antigravity", instead: "Use a Google Gemini API key instead (GEMINI_API_KEY)." },
  { name: "Grok", instead: "Lumen has no xAI API key entry yet." },
];

export function OtherPrograms() {
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Hourglass className="size-4" /> Other programs</CardTitle>
      </CardHeader>
      <ul className="divide-y divide-line">
        {waiting.map((program) => (
          <li key={program.name} className="px-4 py-3 text-sm">
            <div className="font-medium">{program.name}</div>
            <p className="text-muted">Waiting for permission from its maker. {program.instead}</p>
          </li>
        ))}
      </ul>
    </Card>
  );
}
