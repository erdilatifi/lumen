import { Pencil, Plus, Search, Trash2 } from "lucide-react";
import { useRef, useState, type FormEvent, type KeyboardEvent, type MouseEvent } from "react";
import { flushSync } from "react-dom";
import { useDelete, useRename } from "@/api/conversations";
import type { Conversation } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { cn, timeAgo } from "@/lib/utils";
import { LIST_TEXT } from "@/text/list";
import { LIST_WORDS } from "@/text/list";

const nameOf = (c: Conversation) => c.title || LIST_WORDS.untitledChat;

const onEscape = (close: () => void) => (e: KeyboardEvent) => {
  if (e.key !== "Escape") return;
  e.preventDefault();
  close();
};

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
        aria-label={LIST_TEXT.newName}
        maxLength={200}
        value={title}
        onFocus={(e) => e.target.select()}
        onChange={(e) => setTitle(e.target.value)}
        onKeyDown={onEscape(onClose)}
      />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={!title.trim() || rename.isPending}>{LIST_TEXT.save}</Button>
        <Button type="button" size="sm" variant="ghost" onClick={onClose}>{LIST_TEXT.cancel}</Button>
      </div>
      <ErrorNote error={rename.error} />
    </form>
  );
}

function Remove({ conversation, onClose, onDeleted }: { conversation: Conversation; onClose: () => void; onDeleted: () => void }) {
  const remove = useDelete();
  return (
    <div role="group" aria-label={LIST_TEXT.deleteNamed(nameOf(conversation))} className="space-y-2 p-2" onKeyDown={onEscape(onClose)}>
      <p className="break-words text-xs text-muted">{LIST_TEXT.deleteAsk(nameOf(conversation))}</p>
      <div className="flex gap-2">
        <Button size="sm" variant="danger" disabled={remove.isPending} onClick={() => remove.mutate(conversation.id, { onSuccess: onDeleted })}>{LIST_TEXT.delete}</Button>
        <Button autoFocus size="sm" variant="ghost" onClick={onClose}>{LIST_TEXT.keep}</Button>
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
  const opener = useRef<HTMLButtonElement>(null);
  const first = useRef<HTMLButtonElement>(null);
  const change = (id: string, how: "rename" | "delete") => (e: MouseEvent<HTMLButtonElement>) => {
    opener.current = e.currentTarget;
    setChanging({ id, how });
  };
  const close = () => {
    flushSync(() => setChanging(null));
    opener.current?.focus();
  };
  const deleted = (id: string) => {
    setChanging(null);
    first.current?.focus();
    onDeleted(id);
  };
  return (
    <nav aria-label={LIST_TEXT.chats} className="flex h-full min-h-0 flex-col gap-3 p-3">
      <Button ref={first} variant="outline" size="sm" onClick={onNew} className="justify-start"><Plus />{" "}{LIST_TEXT.newChat}</Button>
      <div className="relative">
        <Search aria-hidden className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-faint" />
        <Input type="search" aria-label={LIST_TEXT.searchChatsByName} placeholder={LIST_TEXT.searchByName} value={title} onChange={(e) => onTitle(e.target.value)} className="h-8 pl-8 text-xs" />
      </div>
      <ErrorNote error={error} />
      {!error && !loading && conversations.length === 0 && (
        <p className="px-1 text-xs text-faint">{title ? LIST_TEXT.noChatHasThis : LIST_TEXT.yourChatsAppearHere}</p>
      )}
      <ul className="-mx-1 min-h-0 flex-1 space-y-px overflow-y-auto px-1">
        {conversations.map((c) => (
          <li key={c.id} className={cn("group border-l", c.id === active ? "border-fg bg-raised/70" : "border-transparent hover:bg-raised/50")}>
            {changing?.id === c.id && changing.how === "rename" && <Rename conversation={c} onClose={close} />}
            {changing?.id === c.id && changing.how === "delete" && <Remove conversation={c} onClose={close} onDeleted={() => deleted(c.id)} />}
            <div hidden={changing?.id === c.id} className="flex items-center">
              <button type="button" aria-current={c.id === active ? "true" : undefined} onClick={() => onOpen(c.id)} className="min-w-0 flex-1 px-2.5 py-2 text-left">
                <span className="block truncate text-[0.8125rem]">{nameOf(c)}</span>
                <span className="block font-mono text-[0.625rem] text-faint">{timeAgo(c.updated_at)}</span>
              </button>
              <span className={cn("flex pr-1 focus-within:opacity-100 group-hover:opacity-100", c.id !== active && "opacity-0 pointer-coarse:opacity-100")}>
                <Button size="icon" variant="ghost" className="size-7" aria-label={LIST_TEXT.renameNamed(nameOf(c))} onClick={change(c.id, "rename")}><Pencil className="!size-3.5" /></Button>
                <Button size="icon" variant="ghost" className="size-7" aria-label={LIST_TEXT.deleteNamed(nameOf(c))} onClick={change(c.id, "delete")}><Trash2 className="!size-3.5" /></Button>
              </span>
            </div>
          </li>
        ))}
      </ul>
    </nav>
  );
}
