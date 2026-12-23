import { Link } from "@tanstack/react-router";

const COPY = {
  replay: { lead: "No recorded questions for this collection yet.", to: "/ask", action: "Ask one", tail: "to replay it here." },
  eval: { lead: "No experiments for this collection yet.", to: "/lab", action: "Run one in the Lab", tail: "to overlay its gold evidence here." },
} as const;

export function ModeEmpty({ mode }: { mode: keyof typeof COPY }) {
  const { lead, to, action, tail } = COPY[mode];
  return (
    <p className="text-xs leading-5 text-muted">
      {lead}{" "}
      <Link to={to} className="text-fg underline underline-offset-2">
        {action}
      </Link>{" "}
      {tail}
    </p>
  );
}
