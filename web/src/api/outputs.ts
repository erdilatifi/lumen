import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { backend } from "./backend-context";
import type { OutputText, StarterResult } from "./types";

const LIST = "outputs";
const ONE = "output";
const NOTES = "output-notes";

const live = () => backend().mode === "live";

export const useStarters = () => useQuery({ queryKey: ["starters"], queryFn: () => backend().starters(), staleTime: Infinity });

export const useProjects = () => useQuery({ queryKey: ["projects"], queryFn: () => backend().projects() });

export const useOutputs = (project: string) => useQuery({ queryKey: [LIST, project], queryFn: () => backend().outputs(project) });

export const useOutput = (id: string, version?: string) =>
  useQuery({ queryKey: [ONE, id, version ?? "newest"], queryFn: () => backend().output(id, version), enabled: live(), retry: false });

export const useVersions = (id: string) =>
  useQuery({ queryKey: [ONE, id, "versions"], queryFn: () => backend().outputVersions(id), enabled: live() });

export const useComparison = (id: string, from: string | undefined, to: string) =>
  useQuery({ queryKey: [ONE, id, "compare", from, to], queryFn: () => backend().compareOutput(id, from!, to), enabled: !!from, staleTime: Infinity });

export const useNotes = (id: string) =>
  useQuery<string[]>({ queryKey: [NOTES, id], queryFn: () => [], staleTime: Infinity, gcTime: Infinity }).data ?? [];

export function useRefreshOutputs() {
  const client = useQueryClient();
  return (project: string) => client.invalidateQueries({ queryKey: [LIST, project] });
}

export function useKeepResult() {
  const client = useQueryClient();
  const refresh = useRefreshOutputs();
  return (made: OutputText | StarterResult) => {
    const { id, project_id } = made.output;
    client.setQueryData([NOTES, id], "notes" in made ? made.notes : []);
    client.setQueryData([ONE, id, "newest"], made);
    void refresh(project_id);
    void client.invalidateQueries({ queryKey: [ONE, id, "versions"] });
  };
}

export function useChange<T>(change: (input: T) => Promise<OutputText>, onDone: (made: OutputText) => void) {
  const keep = useKeepResult();
  return useMutation({
    mutationFn: change,
    onSuccess: (made) => {
      keep(made);
      onDone(made);
    },
  });
}

export function useDeleteOutput(onDone: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => backend().deleteOutput(id),
    onSuccess: (_, id) => {
      client.removeQueries({ queryKey: ["output-draft", id] });
      onDone();
      void client.invalidateQueries({ queryKey: [LIST] });
    },
  });
}
