import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { backend } from "./backend-context";
import type { AddVersion, CreateOutput, OutputText } from "./types";

const OUTPUTS = "outputs";
const live = () => backend().mode === "live";

export const useOutputs = (project: string | undefined, enabled = true) =>
  useQuery({ queryKey: [OUTPUTS, "list", project], queryFn: () => backend().outputs(project), enabled: live() && enabled });

export const useOutput = (id: string | undefined, version?: string) =>
  useQuery({ queryKey: [OUTPUTS, "one", id, version ?? "newest"], queryFn: () => backend().output(id!, version), enabled: live() && !!id, retry: false });

export const useOutputVersions = (id: string, enabled: boolean) =>
  useQuery({ queryKey: [OUTPUTS, "versions", id], queryFn: () => backend().outputVersions(id), enabled: live() && enabled });

export const useComparison = (id: string, from: string | undefined, to: string) =>
  useQuery({ queryKey: [OUTPUTS, "compare", id, from, to], queryFn: () => backend().compareOutput(id, from!, to), enabled: live() && !!from });

export function refreshOutputs(client: QueryClient, saved?: OutputText) {
  if (saved) client.setQueryData([OUTPUTS, "one", saved.output.id, "newest"], saved);
  return client.invalidateQueries({ queryKey: [OUTPUTS] });
}

export function useCreateOutput() {
  const client = useQueryClient();
  return useMutation({ mutationFn: (body: CreateOutput) => backend().createOutput(body), onSuccess: (saved) => refreshOutputs(client, saved) });
}

export function useAddVersion(id: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: AddVersion) => backend().addOutputVersion(id, body),
    onSuccess: (saved) => refreshOutputs(client, saved),
    onError: () => refreshOutputs(client),
  });
}

export function useRestoreVersion(id: string) {
  const client = useQueryClient();
  return useMutation({ mutationFn: (version: string) => backend().restoreOutput(id, version), onSuccess: (saved) => refreshOutputs(client, saved) });
}

export function useDeleteOutput() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => backend().deleteOutput(id),
    onSuccess: (_, id) => {
      client.removeQueries({ queryKey: [OUTPUTS, "one", id] });
      return client.invalidateQueries({ queryKey: [OUTPUTS, "list"] });
    },
  });
}
