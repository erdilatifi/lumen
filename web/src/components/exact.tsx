import { visible } from "@/lib/visible";
import { EXACT_TEXT } from "@/text/exact";

export function Exact({ text }: { text: string }) {
  return visible(text).map((piece, i) =>
    piece.hidden ? (
      <mark key={i} title={EXACT_TEXT.aCharacterYouCannot} className="mx-px rounded-sm bg-unsupported/20 px-0.5 text-unsupported">
        {piece.text}
      </mark>
    ) : (
      piece.text
    ),
  );
}
