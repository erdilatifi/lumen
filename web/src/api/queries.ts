import { keepPreviousData, useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useApp } from "@/state/app";
import { FOLDER_FILES } from "./backend";
import { backend } from "./backend-context";
import type { AnswerChoice, ConnectedFolder, FileState, Job, ProjectStatus } from "./types";

export const keys = {
  health: ["health"] as const,
  collections: ["collections"] as const,
  projects: ["projects"] as const,
  deletedProjects: ["deleted-projects"] as const,
  project: (id: string) => ["projects", id] as const,
  projectCollections: (id: string) => ["projects", id, "collections"] as const,
  projectConversations: (id: string, status: ProjectStatus) => ["projects", id, "conversations", status] as const,
  facts: ["facts"] as const,
  learned: (id: string) => ["projects", id, "learned"] as const,
  search: (query: string, project?: string) => ["search", query, project] as const,
  indexes: (c: string) => ["indexes", c] as const,
  documents: (c: string) => ["documents", c] as const,
  document: (id: string, index?: string) => ["document", id, index] as const,
  traces: (c?: string) => ["traces", c] as const,
  trace: (id: string) => ["trace", id] as const,
  gaps: (c: string) => ["gaps", c] as const,
  projection: (index: string, method?: string) => ["projection", index, method] as const,
  evalSets: (c?: string) => ["eval-sets", c] as const,
  evalCases: (id: string) => ["eval-cases", id] as const,
  experiments: ["experiments"] as const,
  experiment: (id: string) => ["experiment", id] as const,
  frontier: (id: string, metric: string) => ["frontier", id, metric] as const,
  settings: ["settings"] as const,
  system: ["system"] as const,
  help: ["help"] as const,
  calibration: (c?: string) => ["calibration", c] as const,
  keys: ["keys"] as const,
  jobs: ["jobs"] as const,
  folders: (c: string) => ["folders", c] as const,
  backgroundWork: ["background-work"] as const,
  folderFiles: (folder: ConnectedFolder, state: FileState) => ["folder-files", folder.id, state, folder.counts[state], folder.last_sync_at] as const,
  prompts: ["prompts"] as const,
  pipelines: ["pipelines"] as const,
  claimRefs: (trace: string) => ["claim-refs", trace] as const,
  lineage: (answer: string) => ["lineage", answer] as const,
  answerChanges: ["answer-changes"] as const,
  actions: ["actions"] as const,
  skills: ["skills"] as const,
  skillFile: (name: string, path: string, digest: string) => ["skills", name, path, digest] as const,
  reviewNext: ["review-next"] as const,
  shareClaims: ["share-claims"] as const,
  reviewSettings: ["review-settings"] as const,
  learnStatus: ["learn-status"] as const,
};

export const useHealth = () =>
  useQuery({ queryKey: keys.health, queryFn: () => backend().health(), refetchInterval: 15_000, retry: false });

export const useCollections = () => useQuery({ queryKey: keys.collections, queryFn: () => backend().collections() });

export function useCollection() {
  const name = useApp((s) => s.collection);
  const collections = useCollections();
  const list = collections.data ?? [];
  const current = list.find((c) => c.name === name || c.id === name) ?? list[0];
  return { collection: current, collections: list, isLoading: collections.isLoading, error: collections.error };
}

export const useProjects = () => useQuery({ queryKey: keys.projects, queryFn: () => backend().projects() });

export const useFacts = () => useQuery({ queryKey: keys.facts, queryFn: () => backend().facts() });

export function useRefreshFacts() {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: keys.facts });
}

export const useLearned = (id: string) =>
  useQuery({ queryKey: keys.learned(id), queryFn: () => backend().learned(id), enabled: backend().mode === "live", retry: false });

export const useProject = (id: string | undefined) =>
  useQuery({ queryKey: keys.project(id ?? ""), queryFn: () => backend().project(id!), enabled: !!id, retry: false });

export const useProjectCollections = (id: string) =>
  useQuery({ queryKey: keys.projectCollections(id), queryFn: () => backend().projectCollections(id) });

export const useSearchResults = (query: string, project?: string) =>
  useQuery({
    queryKey: keys.search(query, project),
    queryFn: () => backend().search(query, project),
    enabled: backend().mode === "live" && query !== "",
    staleTime: 0,
    gcTime: 0,
    retry: false,
  });

export const useProjectConversations = (id: string, status: ProjectStatus) =>
  useQuery({ queryKey: keys.projectConversations(id, status), queryFn: () => backend().projectConversations(id, status) });

export const useIndexes = (c?: string) =>
  useQuery({ queryKey: keys.indexes(c ?? ""), queryFn: () => backend().indexes(c!), enabled: !!c });

export const useDocuments = (c?: string) =>
  useQuery({ queryKey: keys.documents(c ?? ""), queryFn: () => backend().documents(c!), enabled: !!c });

export const useDocument = (id?: string, index?: string) =>
  useQuery({ queryKey: keys.document(id ?? "", index), queryFn: () => backend().document(id!, index), enabled: !!id });

export const useTraces = (c?: string) =>
  useQuery({ queryKey: keys.traces(c), queryFn: () => backend().traces(c), enabled: !!c });

export const useTrace = (id?: string | null) =>
  useQuery({ queryKey: keys.trace(id ?? ""), queryFn: () => backend().trace(id!), enabled: !!id });

export const useGaps = (c?: string) =>
  useQuery({ queryKey: keys.gaps(c ?? ""), queryFn: () => backend().gaps(c!), enabled: !!c });

export const useEvalSets = (c?: string) =>
  useQuery({ queryKey: keys.evalSets(c), queryFn: () => backend().evalSets(c), enabled: !!c });

export const useEvalCases = (id?: string) =>
  useQuery({ queryKey: keys.evalCases(id ?? ""), queryFn: () => backend().evalCases(id!), enabled: !!id });

export const useExperiments = () => useQuery({ queryKey: keys.experiments, queryFn: () => backend().experiments() });

export const useExperiment = (id?: string) =>
  useQuery({ queryKey: keys.experiment(id ?? ""), queryFn: () => backend().experiment(id!), enabled: !!id });

export const useFrontier = (id: string | undefined, metric: string) =>
  useQuery({ queryKey: keys.frontier(id ?? "", metric), queryFn: () => backend().frontier(id!, metric), enabled: !!id });

export const useSettings = () => useQuery({ queryKey: keys.settings, queryFn: () => backend().settings() });
export const useHelp = () => useQuery({ queryKey: keys.help, queryFn: () => backend().help() });
export const useSystem = () => useQuery({ queryKey: keys.system, queryFn: () => backend().system(), staleTime: Infinity });

export const useCalibration = (collection?: string) =>
  useQuery({ queryKey: keys.calibration(collection), queryFn: () => backend().calibration(collection) });

export const useKeys = () => useQuery({ queryKey: keys.keys, queryFn: () => backend().keys() });

const BUSY_JOBS_MS = 1000;
const IDLE_JOBS_MS = 10_000;

const jobsDueIn = (jobs: Job[] | undefined) =>
  jobs?.some((job) => job.status === "queued" || job.status === "running") ? BUSY_JOBS_MS : IDLE_JOBS_MS;

export const useJobs = (poll: boolean) =>
  useQuery({
    queryKey: keys.jobs,
    queryFn: () => backend().jobs(),
    refetchInterval: poll ? (query) => jobsDueIn(query.state.data) : false,
  });

const READING_MS = 1000;

export const useFolders = (c?: string) =>
  useQuery({
    queryKey: keys.folders(c ?? ""),
    queryFn: () => backend().folders(c!),
    enabled: !!c,
    refetchInterval: (query) => (query.state.data?.some((f) => f.state === "reading") ? READING_MS : false),
  });

export const useBackgroundWork = () =>
  useQuery({ queryKey: keys.backgroundWork, queryFn: () => backend().backgroundWork(), retry: false });

export const useFolderFiles = (folder: ConnectedFolder, state: FileState) =>
  useInfiniteQuery({
    queryKey: keys.folderFiles(folder, state),
    queryFn: ({ pageParam }) => backend().folderFiles(folder.id, state, pageParam),
    initialPageParam: 0,
    getNextPageParam: (page, pages) => (page.length < FOLDER_FILES ? undefined : pages.length * FOLDER_FILES),
    placeholderData: keepPreviousData,
  });

export const usePrompts = () => useQuery({ queryKey: keys.prompts, queryFn: () => backend().prompts() });

export const usePipelines = () => useQuery({ queryKey: keys.pipelines, queryFn: () => backend().pipelines() });

export const useClaimRefs = (traceId?: string | null) =>
  useQuery({
    queryKey: keys.claimRefs(traceId ?? ""),
    queryFn: () => backend().claimRefs(traceId!),
    enabled: !!traceId && backend().mode === "live",
    refetchInterval: (query) => (query.state.data?.length ? false : 1500),
  });

export const useLineage = (answerId?: string | null) =>
  useQuery({
    queryKey: keys.lineage(answerId ?? ""),
    queryFn: () => backend().lineage(answerId!),
    enabled: !!answerId && backend().mode === "live",
    staleTime: 0,
  });

export const useAnswerChanges = () =>
  useQuery({ queryKey: keys.answerChanges, queryFn: () => backend().answerChanges(), enabled: backend().mode === "live" });

export const useActions = () =>
  useQuery({ queryKey: keys.actions, queryFn: () => backend().actions(), enabled: backend().mode === "live", refetchInterval: 3000 });

export const useAnswerAction = () => {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, answer }: { id: string; answer: AnswerChoice }) => backend().answerAction(id, answer),
    onSettled: () => client.invalidateQueries({ queryKey: keys.actions }),
  });
};

export const useUndoAction = () => {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, seen }: { id: string; seen?: string }) => backend().undoAction(id, seen),
    onSettled: () => client.invalidateQueries({ queryKey: keys.actions }),
  });
};

export const useSkills = () =>
  useQuery({ queryKey: keys.skills, queryFn: () => backend().skills(), enabled: backend().mode === "live", staleTime: 0 });

export const useSkillFile = (name: string, path: string, digest: string) =>
  useQuery({ queryKey: keys.skillFile(name, path, digest), queryFn: () => backend().skillFile(name, path) });

export const useApproveSkill = () => {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ name, digest }: { name: string; digest: string }) => backend().approveSkill(name, digest),
    onSettled: () => client.invalidateQueries({ queryKey: keys.skills }),
  });
};

export const useForgetSkill = () => {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => backend().forgetSkill(name),
    onSettled: () => client.invalidateQueries({ queryKey: keys.skills }),
  });
};

export const useReviewNext = () =>
  useQuery({ queryKey: keys.reviewNext, queryFn: () => backend().reviewNext(), staleTime: Infinity, retry: false });

export const useReviewSettings = () =>
  useQuery({ queryKey: keys.reviewSettings, queryFn: () => backend().reviewSettings(), retry: false });

export const useLearnStatus = () =>
  useQuery({ queryKey: keys.learnStatus, queryFn: () => backend().learnStatus(), retry: false });

export const useShareClaims = (enabled: boolean) =>
  useQuery({ queryKey: keys.shareClaims, queryFn: () => backend().shareClaims(), enabled });
