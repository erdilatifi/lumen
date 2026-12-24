import { Pencil, Plus, Search, Trash2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useDelete, useRename } from "@/api/conversations";
import type { Conversation } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { cn, timeAgo } from "@/lib/utils";

const nameOf = (c: Conversation) => c.title || "Untitled chat";

function Rename({ conversation, onClose }: { conversation: Conversation; onClose: () => void }) {
  const rename = useRename();
  const [title, setTitle] = useState(conversation.title);
  const save = (e: FormEvent) => {
    e.preventDefault();
    if (title.trim()) rename.mutate({ id: conversation.id, title: title.trim() }, { onSuccess: onClose });
  };
  return (
    <form onSubmit={save} className="space-y-2 p-2">
      <Input
        autoFocus
        aria-label="New name"
        maxLength={200}
        value={title}
        onFocus={(e) => e.target.select()}
        onChange={(e) => setTitle(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
      />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={!title.trim() || rename.isPending}>Save</Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>Cancel</Button>
      </div>
      <ErrorNote error={rename.error} />
    </form>
  );
}

function Remove({ conversation, onClose, onDeleted }: { conversation: Conversation; onClose: () => void; onDeleted: () => void }) {
  const remove = useDelete();
  return (
    <div role="group" aria-label={`Delete ${nameOf(conversation)}`} className="space-y-2 p-2" onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <p className="break-words text-xs text-muted">Delete “{nameOf(conversation)}”? Your files stay.</p>
      <div className="flex gap-2">
        <Button size="sm" variant="danger" disabled={remove.isPending} onClick={() => remove.mutate(conversation.id, { onSuccess: onDeleted })}>Delete</Button>
        <Button autoFocus size="sm" variant="ghost" onClick={onClose}>Keep</Button>
      </div>
      <ErrorNote error={remove.error} />
    </div>
  );
}

export function ConversationList({
  conversations,
  loading,
  error,
  active,
  title,
  onTitle,
  onOpen,
  onNew,
  onDeleted,
}: {
  conversations: Conversation[];
  loading: boolean;
  error: unknown;
  active: string | undefined;
  title: string;
  onTitle: (title: string) => void;
  onOpen: (id: string) => void;
  onNew: () => void;
  onDeleted: (id: string) => void;
}) {
  const [changing, setChanging] = useState<{ id: string; how: "rename" | "delete" } | null>(null);
  const close = () => setChanging(null);
  return (
    <nav aria-label="Chats" className="flex h-full min-h-0 flex-col gap-3 p-3">
      <Button variant="outline" size="sm" onClick={onNew} className="justify-start"><Plus /> New chat</Button>
      <div className="relative">
        <Search aria-hidden className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-faint" />
        <Input type="search" aria-label="Search chats by name" placeholder="Search by name" value={title} onChange={(e) => onTitle(e.target.value)} className="h-8 pl-8 text-xs" />
      </div>
      <ErrorNote error={error} />
      {!error && !loading && conversations.length === 0 && (
        <p className="px-1 text-xs text-faint">{title ? "No chat has this in its name." : "Your chats appear here."}</p>
      )}
      <ul className="-mx-1 min-h-0 flex-1 space-y-px overflow-y-auto px-1">
        {conversations.map((c) => (
          <li key={c.id} className={cn("group border-l", c.id === active ? "border-fg bg-raised/70" : "border-transparent hover:bg-raised/50")}>
            {changing?.id === c.id && changing.how === "rename" ? (
              <Rename conversation={c} onClose={close} />
            ) : changing?.id === c.id ? (
              <Remove conversation={c} onClose={close} onDeleted={() => (close(), onDeleted(c.id))} />
            ) : (
              <div className="flex items-center">
                <button type="button" aria-current={c.id === active ? "true" : undefined} onClick={() => onOpen(c.id)} className="min-w-0 flex-1 px-2.5 py-2 text-left">
                  <span className="block truncate text-[13px]">{nameOf(c)}</span>
                  <span className="block font-mono text-[10px] text-faint">{timeAgo(c.updated_at)}</span>
                </button>
                <span className={cn("flex pr-1 focus-within:opacity-100 group-hover:opacity-100", c.id !== active && "opacity-0 pointer-coarse:opacity-100")}>
                  <Button size="icon" variant="ghost" className="size-7" aria-label={`Rename ${nameOf(c)}`} onClick={() => setChanging({ id: c.id, how: "rename" })}><Pencil className="!size-3.5" /></Button>
                  <Button size="icon" variant="ghost" className="size-7" aria-label={`Delete ${nameOf(c)}`} onClick={() => setChanging({ id: c.id, how: "delete" })}><Trash2 className="!size-3.5" /></Button>
                </span>
              </div>
            )}
          </li>
        ))}
      </ul>
    </nav>
  );
}
