import { Link } from "@tanstack/react-router";
import { MODE_EMPTY } from "@/text/observatory";

const TARGET = { replay: "/ask", eval: "/lab" } as const;

export function ModeEmpty({ mode }: { mode: keyof typeof TARGET }) {
  const { lead, action, tail } = MODE_EMPTY[mode];
  return (
    <p className="text-xs leading-5 text-muted">
      {lead}{" "}
      <Link to={TARGET[mode]} className="text-fg underline underline-offset-2">
        {action}
      </Link>{" "}
      {tail}
    </p>
  );
}
