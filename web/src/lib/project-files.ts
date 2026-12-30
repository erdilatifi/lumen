import { useQuery } from "@tanstack/react-query";
import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import type { Document, Job, ProjectCollection } from "@/api/types";
import { sendFiles } from "./send-files";
import { placeFor } from "./use-attachments";
import { PROJECT_FILES_WORDS } from "@/text/project-files";

const POLL_MS = 500;
const NO_PAGE = PROJECT_FILES_WORDS.noneOfThesePages;

const unread = (detail: string) => new ApiError(422, { detail });

export const fileKeys = (project: string) => ["project-files", project] as const;

export interface ProjectFiles {
  collections: ProjectCollection[];
  documents: Document[];
}

async function projectFiles(project: string): Promise<ProjectFiles> {
  const { collections } = await backend().projectCollections(project);
  const documents = await Promise.all(collections.map((c) => backend().documents(c.collection.id)));
  return { collections, documents: documents.flat().sort((a, b) => b.updated_at - a.updated_at) };
}

export const useProjectFiles = (project: string) => useQuery({ queryKey: fileKeys(project), queryFn: () => projectFiles(project) });

const writable = async (project: string) =>
  (placeFor((await backend().projectCollections(project)).collections, undefined) ?? (await backend().createProjectCollection(project, "Files"))).collection.id;

const busy = (job: Job) => job.status === "queued" || job.status === "running";

export async function finished(ids: string[], signal: AbortSignal): Promise<Job[]> {
  for (;;) {
    signal.throwIfAborted();
    const jobs = (await backend().jobs()).filter((job) => ids.includes(job.id));
    if (jobs.length === ids.length && !jobs.some(busy)) return jobs;
    await new Promise((resolve) => setTimeout(resolve, POLL_MS));
  }
}

export interface Added {
  documents: Document[];
  unsupported: number;
  tooLarge: number;
}

export async function addFiles(project: string, files: File[], signal: AbortSignal): Promise<Added> {
  const place = await writable(project);
  const known = new Map((await backend().documents(place)).map((d) => [d.id, d.updated_at]));
  const sent = await sendFiles(place, undefined, files);
  const jobs = await finished(sent.jobs, signal);
  const failed = jobs.find((job) => job.status !== "succeeded");
  if (failed) throw unread(failed.message || PROJECT_FILES_WORDS.theFilesCouldNot);
  const documents = (await backend().documents(place)).filter((d) => known.get(d.id) !== d.updated_at || sent.names.includes(d.uri));
  return { documents, unsupported: sent.unsupported, tooLarge: sent.tooLarge };
}

export function pageAddresses(text: string): { pages: string[]; wrong: string[] } {
  const pages = new Set<string>();
  const wrong: string[] = [];
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const url = URL.canParse(word) ? new URL(word) : null;
    if (url?.protocol === "https:" || url?.protocol === "http:") {
      url.hash = "";
      pages.add(url.href);
    } else wrong.push(word);
  }
  return { pages: [...pages], wrong };
}

export async function addPages(project: string, pages: string[], signal: AbortSignal): Promise<Document[]> {
  const place = await writable(project);
  const job = await backend().ingest(place, { urls: pages });
  await finished([job.id], signal);
  const documents = (await backend().documents(place)).filter((d) => pages.includes(d.uri) || d.updated_at >= job.created_at);
  if (!documents.length) throw unread(NO_PAGE);
  return documents;
}
