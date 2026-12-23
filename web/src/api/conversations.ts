import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { backend } from "./backend-context";
import type { Conversation } from "./types";

const LIST = "conversations";
const MESSAGES = "messages";
const CHANNEL = "lumen.conversations";
const FOLLOW_MS = 1000;

const live = () => backend().mode === "live";

export const useConversations = (project: string | undefined, title: string) =>
  useQuery({
    queryKey: [LIST, project, title],
    queryFn: () => backend().conversations({ project_id: project, q: title || undefined }),
    placeholderData: keepPreviousData,
    enabled: live(),
  });

export const useConversation = (id: string | undefined) =>
  useQuery({ queryKey: [LIST, "one", id], queryFn: () => backend().conversation(id!), enabled: live() && !!id, retry: false });

export const useMessages = (id: string | undefined, writingHere: boolean) =>
  useQuery({
    queryKey: [MESSAGES, id],
    queryFn: () => backend().messages(id!),
    enabled: live() && !!id,
    refetchInterval: (query) => (!writingHere && query.state.data?.some((m) => m.status === "streaming") ? FOLLOW_MS : false),
  });

export const useProject = (id: string | undefined) =>
  useQuery({ queryKey: ["project", id], queryFn: () => backend().project(id!), enabled: live() && !!id, retry: false });

function refresh(client: QueryClient, conversation?: string) {
  void client.invalidateQueries({ queryKey: [LIST] });
  void client.invalidateQueries({ queryKey: conversation ? [MESSAGES, conversation] : [MESSAGES] });
}

let channel: BroadcastChannel | undefined;

const others = () => (typeof BroadcastChannel === "undefined" ? undefined : (channel ??= new BroadcastChannel(CHANNEL)));

export function announce(client: QueryClient, conversation: string) {
  refresh(client, conversation);
  others()?.postMessage(conversation);
}

export function useConversationSync() {
  const client = useQueryClient();
  useEffect(() => {
    const heard = (e: MessageEvent<string>) => refresh(client, e.data);
    const looked = () => refresh(client);
    const from = others();
    from?.addEventListener("message", heard);
    window.addEventListener("focus", looked);
    return () => {
      from?.removeEventListener("message", heard);
      window.removeEventListener("focus", looked);
    };
  }, [client]);
}

export function useRename() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, title }: { id: string; title: string }) => backend().updateConversation(id, { title }),
    onSuccess: (c: Conversation) => announce(client, c.id),
  });
}

export function useDelete() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => backend().deleteConversation(id),
    onSuccess: (_, id) => announce(client, id),
  });
}
