import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import type { Job, ProjectCollection } from "@/api/types";
import { DEFAULT_PROJECT } from "./project";
import { sendFiles } from "./send-files";
import { USE_ATTACHMENTS_WORDS } from "@/text/use-attachments";

const POLL_MS = 1000;
const PICTURE = /\.(png|jpe?g|gif|webp|bmp|svg|heic|heif|avif|tiff?)$/i;

export const isPicture = (file: { name: string; type?: string }) => !!file.type?.startsWith("image/") || PICTURE.test(file.name);

export function placeFor(linked: ProjectCollection[], selected: string | undefined): ProjectCollection | undefined {
  const open = linked.filter((l) => l.access === "write");
  return open.find((l) => l.collection.id === selected) ?? open[0];
}

export interface Attached {
  names: string[];
  jobs: string[];
  place: string;
  problems: string[];
}

export function problemsWith(files: { pictures: number; unsupported: number; tooLarge: number }): string[] {
  const out: string[] = [];
  if (files.pictures) out.push(USE_ATTACHMENTS_WORDS.picturesCannotBeAdded);
  if (files.unsupported) out.push(USE_ATTACHMENTS_WORDS.someFilesWereLeft);
  if (files.tooLarge) out.push(USE_ATTACHMENTS_WORDS.someFilesWereLeft2);
  return out;
}

async function attach(files: File[], project: string, selected: string | undefined): Promise<Attached> {
  const readable = files.filter((f) => !isPicture(f));
  const pictures = files.length - readable.length;
  if (!readable.length) return { names: [], jobs: [], place: "", problems: problemsWith({ pictures, unsupported: 0, tooLarge: 0 }) };
  const place = placeFor((await backend().projectCollections(project)).collections, selected) ?? (await backend().createProjectCollection(project, "Files"));
  const sent = await sendFiles(place.collection.id, undefined, readable);
  return { names: sent.names, jobs: sent.jobs, place: place.display_name, problems: problemsWith({ pictures, ...sent }) };
}

type Status = Pick<Job, "status">;

export const reading = (jobs: Status[]) => jobs.some((j) => j.status === "queued" || j.status === "running");
export const unread = (jobs: Status[]) => jobs.some((j) => j.status !== "succeeded" && !reading([j]));

export function useAttachments(project: string | undefined, selected: string | undefined) {
  const client = useQueryClient();
  const sending = useMutation({
    mutationFn: (files: File[]) => attach(files, project ?? DEFAULT_PROJECT, selected),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.jobs });
      void client.invalidateQueries({ queryKey: keys.collections });
    },
  });
  const ids = sending.data?.jobs ?? [];
  const jobs = useQuery({
    queryKey: ["attached", ...ids],
    queryFn: () => Promise.all(ids.map((id) => backend().job(id))),
    enabled: ids.length > 0,
    refetchInterval: (query) => (!query.state.data || reading(query.state.data) ? POLL_MS : false),
  });
  const waiting = sending.isPending || (ids.length > 0 && !jobs.isError && (!jobs.data || reading(jobs.data)));
  const failed = !!jobs.data && unread(jobs.data);
  return { attached: sending.data, add: sending.mutate, clear: sending.reset, waiting, failed, error: sending.error ?? jobs.error };
}
