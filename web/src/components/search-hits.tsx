import { useNavigate } from "@tanstack/react-router";
import { Command } from "cmdk";
import { FileText, MessagesSquare, NotebookText } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useSearchResults } from "@/api/queries";
import type { Found } from "@/api/types";
import { useApp } from "@/state/app";
import { plainError } from "@/text/errors";
import { SEARCH_HITS_TEXT } from "@/text/search-hits";
import { SEARCH_HITS_WORDS } from "@/text/search-hits";

const PAUSE_MS = 250;
export const item =
  "flex cursor-pointer items-center gap-3 rounded-md px-3 py-2 text-sm text-muted data-[selected=true]:bg-raised data-[selected=true]:text-fg [&_svg]:size-4";
const heading = "text-[0.6875rem] text-faint [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:py-1.5";

function useSettled(value: string) {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), PAUSE_MS);
    return () => clearTimeout(timer);
  }, [value]);
  return settled;
}

function Hit({ value, icon, name, place, text, onSelect }: { value: string; icon: ReactNode; name: string; place: string; text: string; onSelect: () => void }) {
  return (
    <Command.Item value={value} onSelect={onSelect} className={item}>
      {icon}
      <span className="min-w-0 flex-1">
        <span className="flex gap-3">
          <span className="min-w-0 flex-1 truncate">{name}</span>
          <span className="max-w-[40%] shrink-0 truncate text-[0.6875rem] text-faint">{place}</span>
        </span>
        <span className="line-clamp-2 break-words text-xs text-faint">{text}</span>
      </span>
    </Command.Item>
  );
}

const Note = ({ children }: { children: ReactNode }) => <p className="px-3 py-1.5 text-xs text-muted">{children}</p>;

export function SearchHits({ typed, project, onOpen }: { typed: string; project: string | undefined; onOpen: (go: () => void) => void }) {
  const query = typed.trim();
  const settled = useSettled(query);
  const navigate = useNavigate();
  const setCollection = useApp((s) => s.setCollection);
  const { data, error } = useSearchResults(query === settled ? query : "", project);
  if (!query) return null;
  const count = data ? data.files.length + data.conversations.length + data.results.length : 0;
  const why = error ? plainError(error) : "";
  const status = error ? SEARCH_HITS_WORDS.theSearchDidNot(why.charAt(0).toUpperCase(), why.slice(1)) : !data ? "Searching…" : count ? `${count} found` : SEARCH_HITS_WORDS.nothingFoundInYour;
  const inProject = (found: Found) => () => onOpen(() => void navigate({ to: "/projects/$id", params: { id: found.project_id } }));
  return (
    <>
      <p role="status" className="px-3 py-1.5 text-xs text-muted">{status}</p>
      {!!data?.files.length && (
        <Command.Group forceMount heading="Files" className={heading}>
          {data.files.map((f) => (
            <Hit
              key={f.document_id}
              value={`file ${f.document_id}`}
              icon={<FileText />}
              name={f.name}
              place={f.by_word ? f.collection_name : `${f.collection_name} · similar`}
              text={f.text}
              onSelect={() =>
                onOpen(() => {
                  setCollection(f.collection_id);
                  void navigate({ to: "/corpus", search: { document: f.document_id } });
                })
              }
            />
          ))}
        </Command.Group>
      )}
      {!!data?.conversations.length && (
        <Command.Group forceMount heading="Conversations" className={heading}>
          {data.conversations.map((c) => (
            <Hit key={c.id} value={`conversation ${c.id}`} icon={<MessagesSquare />} name={c.title || "Untitled"} place={c.project_name} text={c.text} onSelect={inProject(c)} />
          ))}
        </Command.Group>
      )}
      {!!data?.results.length && (
        <Command.Group forceMount heading="Results" className={heading}>
          {data.results.map((r) => (
            <Hit key={r.id} value={`result ${r.id}`} icon={<NotebookText />} name={r.title} place={r.project_name} text={r.text} onSelect={inProject(r)} />
          ))}
        </Command.Group>
      )}
      {!!data?.words_only.length && <Note>{SEARCH_HITS_TEXT.wordsOnly(data.words_only.join(", "))}</Note>}
      {!!data?.not_searched.length && <Note>{SEARCH_HITS_TEXT.notSearched(data.not_searched.join(", "))}</Note>}
    </>
  );
}
