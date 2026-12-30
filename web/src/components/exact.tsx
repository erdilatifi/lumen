import { visible } from "@/lib/visible";

export function Exact({ text }: { text: string }) {
  return visible(text).map((piece, i) =>
    piece.hidden ? (
      <mark key={i} title="A character you cannot see" className="mx-px rounded-sm bg-unsupported/20 px-0.5 text-unsupported">
        {piece.text}
      </mark>
    ) : (
      piece.text
    ),
  );
}
