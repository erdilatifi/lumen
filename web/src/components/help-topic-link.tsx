import { Link } from "@tanstack/react-router";

export type HelpTopic = "connect" | "marks" | "not-found" | "models" | "data" | "backup";

export function HelpTopicLink({ topic, children }: { topic: HelpTopic; children: string }) {
  return (
    <Link to="/help" hash={topic} className="underline underline-offset-4">
      {children}
    </Link>
  );
}
