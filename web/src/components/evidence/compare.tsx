import type { LinkedPlace } from "@/api/types";
import { COMPARE } from "@/text/evidence";

function Side({ label, text, missing }: { label: string; text?: string | null; missing: string }) {
  return (
    <div className="min-w-0 bg-bg p-3">
      <dt className="label-mono">{label}</dt>
      <dd className="mt-2 whitespace-pre-wrap break-words text-xs leading-5">{text ?? <span className="text-muted">{missing}</span>}</dd>
    </div>
  );
}

export function Compare({ place }: { place: LinkedPlace }) {
  return (
    <figure className="min-w-0">
      <figcaption className="truncate text-xs text-muted">{place.title || place.uri}</figcaption>
      <dl className="mt-1.5 grid gap-px border border-line bg-line sm:grid-cols-2">
        <Side label={COMPARE.then} text={place.text} missing={COMPARE.oldGone} />
        <Side label={COMPARE.now} text={place.current?.text} missing={COMPARE.passageGone} />
      </dl>
    </figure>
  );
}
