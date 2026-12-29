import { Hourglass } from "lucide-react";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";

const waiting = ["Claude Code", "Antigravity", "Grok"];

export function OtherPrograms() {
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Hourglass className="size-4" /> Other programs</CardTitle>
      </CardHeader>
      <ul className="divide-y divide-line">
        {waiting.map((program) => (
          <li key={program} className="px-4 py-3 text-sm">
            <div className="font-medium">{program}</div>
            <p className="text-muted">Off until its maker gives permission</p>
          </li>
        ))}
      </ul>
    </Card>
  );
}
