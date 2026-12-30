import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { backend } from "./backend-context";
import { announce } from "./conversations";
import { keys } from "./queries";
import type { AgentTaskView, StartAgentTask } from "./types";

const TASKS = "agent-tasks";
const SETTINGS = "agent-settings";
const FOLDER = "project-folder";
const REPOSITORIES = "repositories";
const COPIES = "task-copies";
const FOLLOW_MS = 1000;

const live = () => backend().mode === "live";

export const useAgentSettings = () => useQuery({ queryKey: [SETTINGS], queryFn: () => backend().agentSettings(), enabled: live() });

export function useSwitchAgent() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (enabled: boolean) => backend().setAgentSettings(enabled),
    onSuccess: (saved) => client.setQueryData([SETTINGS], saved),
  });
}

export const useAgentOffer = (conversation: string, repository?: string) =>
  useQuery({
    queryKey: [TASKS, "offer", conversation, repository],
    queryFn: () => backend().agentOffer(conversation, repository),
    retry: false,
    staleTime: 0,
  });

export const useRepositories = (project: string) =>
  useQuery({ queryKey: [REPOSITORIES, project], queryFn: () => backend().repositories(project), enabled: live(), retry: false });

export const useTaskCopies = (project: string) =>
  useQuery({ queryKey: [COPIES, project], queryFn: () => backend().taskCopies(project), enabled: live(), retry: false });

export function useRemoveTaskCopy(project: string, task: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (withWork: boolean) => backend().removeTaskCopy(project, task, withWork),
    onSettled: () => client.invalidateQueries({ queryKey: [COPIES, project] }),
  });
}

export function useAgentTasks(conversation: string | undefined) {
  const client = useQueryClient();
  const tasks = useQuery({
    queryKey: [TASKS, conversation],
    queryFn: () => backend().agentTasks(conversation!),
    enabled: live() && !!conversation,
    refetchInterval: (query) => (query.state.data?.some((t) => t.state === "running") ? FOLLOW_MS : false),
  });
  const seen = tasks.data?.map((t) => `${t.id}:${t.state}`).join();
  useEffect(() => {
    if (conversation && seen) announce(client, conversation);
  }, [client, conversation, seen]);
  return tasks;
}

export function useStartAgentTask(conversation: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: StartAgentTask) => backend().startAgentTask(conversation, body),
    onSuccess: (task: AgentTaskView) => {
      announce(client, conversation);
      return client.invalidateQueries({ queryKey: [TASKS, task.conversation_id] });
    },
    onError: () => client.invalidateQueries({ queryKey: [TASKS, "offer", conversation] }),
  });
}

export function useStopAgentTask() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => backend().stopAgentTask(id),
    onSettled: () => Promise.all([client.invalidateQueries({ queryKey: [TASKS] }), client.invalidateQueries({ queryKey: keys.actions })]),
  });
}

export const useProjectFolder = (project: string) =>
  useQuery({ queryKey: [FOLDER, project], queryFn: () => backend().projectFolder(project), enabled: live(), retry: false });

export function useSetProjectFolder(project: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (path: string | null) => (path === null ? backend().removeProjectFolder(project) : backend().setProjectFolder(project, path)),
    onSuccess: () => client.invalidateQueries({ queryKey: [FOLDER, project] }),
  });
}
