import { Link } from "@tanstack/react-router";
import { useLearned } from "@/api/queries";
import type { Learned } from "@/api/types";
import { LEARNED } from "@/text/learned";
import { day } from "@/lib/utils";

export function LearningAlarm({ alarm }: { alarm: NonNullable<Learned["alarm"]> }) {
  return (
    <p role="alert" className="border border-line-strong p-3 text-sm">
      {LEARNED.alarm(day(alarm.at))} {alarm.order_id ? LEARNED.alarmUndone : LEARNED.alarmNothing}
    </p>
  );
}

export function ProjectAlarm({ project }: { project: string }) {
  const { data } = useLearned(project);
  if (!data?.alarm) return null;
  return (
    <div className="space-y-2">
      <LearningAlarm alarm={data.alarm} />
      <Link to="/memory" search={{ project }} className="text-xs underline">{LEARNED.see}</Link>
    </div>
  );
}
