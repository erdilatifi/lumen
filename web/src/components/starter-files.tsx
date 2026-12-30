import { Paperclip } from "lucide-react";
import { useRef } from "react";
import type { Document, FileUse } from "@/api/types";
import { Button } from "@/components/ui/button";
import { STARTER_FILES } from "@/text/starter";

export function StarterFiles({
  use,
  documents,
  chosen,
  busy,
  onChoose,
  onAdd,
}: {
  use: FileUse;
  documents: Document[];
  chosen: string[];
  busy: boolean;
  onChoose: (ids: string[]) => void;
  onAdd: (files: File[]) => void;
}) {
  const picker = useRef<HTMLInputElement>(null);
  return (
    <fieldset className="space-y-2">
      <legend className="text-sm font-medium">{STARTER_FILES.title}</legend>
      <p className="text-xs text-muted">
        {documents.length === 0 ? STARTER_FILES.none : use === "required" ? STARTER_FILES.lookedIn(documents.length) : STARTER_FILES.hints[use]}
      </p>
      {use !== "required" && documents.length > 0 && (
        <ul className="max-h-56 divide-y divide-line overflow-y-auto border border-line">
          {documents.map((d) => (
            <li key={d.id}>
              <label className="flex cursor-pointer items-center gap-3 px-3 py-2 text-sm hover:bg-raised/60">
                <input
                  type="checkbox"
                  className="size-4 shrink-0 accent-fg"
                  checked={chosen.includes(d.id)}
                  onChange={(e) => onChoose(e.target.checked ? [...chosen, d.id] : chosen.filter((id) => id !== d.id))}
                />
                <span className="min-w-0 break-words">{d.title || d.uri}</span>
              </label>
            </li>
          ))}
        </ul>
      )}
      <Button type="button" size="sm" variant="outline" disabled={busy} onClick={() => picker.current?.click()}><Paperclip /> {STARTER_FILES.add}</Button>
      <input
        ref={picker}
        type="file"
        multiple
        hidden
        aria-label={STARTER_FILES.toAdd}
        onChange={(e) => {
          if (e.target.files?.length) onAdd(Array.from(e.target.files));
          e.target.value = "";
        }}
      />
    </fieldset>
  );
}
