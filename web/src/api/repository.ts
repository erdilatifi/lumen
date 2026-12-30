import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { backend } from "./backend-context";
import { keys } from "./queries";
import type { RefuseChange, TaskFile } from "./types";

const REPOSITORIES = "repositories";
const REPOSITORY = "repository";
const CHANGES = "task-changes";
const FOLLOW_MS = 2000;

export const useRepository = (id: string) => useQuery({ queryKey: [REPOSITORY, id], queryFn: () => backend().repository(id), retry: false });

export function useAddRepository(project: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (path: string) => backend().addRepository(project, path),
    onSuccess: () => client.invalidateQueries({ queryKey: [REPOSITORIES, project] }),
  });
}

export function useRemoveRepository(project: string, id: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => backend().removeRepository(id),
    onSuccess: () => client.invalidateQueries({ queryKey: [REPOSITORIES, project] }),
  });
}

export function useChangeCommands(repository: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (change: { confirm: string[] } | { withdraw: string }) =>
      "confirm" in change ? backend().confirmCommand(repository, change.confirm) : backend().withdrawCommand(repository, change.withdraw),
    onSettled: () => client.invalidateQueries({ queryKey: [REPOSITORY, repository] }),
  });
}

export const useTaskChanges = (task: string) =>
  useQuery({
    queryKey: [CHANGES, task],
    queryFn: () => backend().taskChanges(task),
    retry: false,
    staleTime: 0,
    refetchInterval: (query) => (query.state.data?.running ? FOLLOW_MS : false),
  });

export const useTaskFile = (task: string, content: string, file: TaskFile, open: boolean) =>
  useQuery({
    queryKey: [CHANGES, task, content, file.path],
    queryFn: () => backend().taskFile(task, file.path),
    enabled: open,
    retry: false,
  });

function useDecision<Wanted, Done>(task: string, decide: (wanted: Wanted) => Promise<Done>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: decide,
    onSettled: () => Promise.all([client.invalidateQueries({ queryKey: [CHANGES, task] }), client.invalidateQueries({ queryKey: keys.actions })]),
  });
}

export const useRefuse = (task: string) => useDecision(task, (change: RefuseChange) => backend().refuseChange(task, change));

export const useTakeBack = (task: string) => useDecision(task, (action: string) => backend().undoAction(action));

export const useCommit = (task: string) => useDecision(task, ({ content, message }: { content: string; message: string }) => backend().commitTask(task, content, message));

export const usePush = (task: string) => useDecision(task, ({ commit, address }: { commit: string; address: string }) => backend().pushTask(task, commit, address));
