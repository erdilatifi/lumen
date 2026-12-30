import { Hourglass } from "lucide-react";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";
import { PROGRAMS } from "@/text/programs";

export function OtherPrograms() {
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Hourglass className="size-4" /> {PROGRAMS.title}</CardTitle>
      </CardHeader>
      <ul className="divide-y divide-line">
        {PROGRAMS.waiting.map((program) => (
          <li key={program} className="px-4 py-3 text-sm">
            <div className="font-medium">{program}</div>
            <p className="text-muted">{PROGRAMS.off}</p>
          </li>
        ))}
      </ul>
    </Card>
  );
}
