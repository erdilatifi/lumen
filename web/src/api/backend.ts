import { readSse } from "@/lib/sse";
import { verifiedText } from "@/lib/verified";
import type {
  ApiKey,
  BackupStatus,
  Assignment,
  Calibration,
  ClaimRef,
  Collection,
  BackgroundWork,
  ConnectedFolder,
  Comparison,
  Conversation,
  ConversationMessage,
  ConnectionView,
  ConversationStatus,
  CorrectFact,
  DocumentDetail,
  Document,
  EvalCase,
  EvalSet,
  Experiment,
  ExperimentDetail,
  Fact,
  FactExport,
  ForgottenFacts,
  FileState,
  FolderEstimate,
  FolderFile,
  FrontierPoint,
  GapReport,
  IndexInfo,
  InlineJudgementBody,
  InlineJudgementResult,
  Job,
  Labels,
  LocalServer,
  ModelOffer,
  NewConnection,
  Output,
  OutputText,
  OutputVersion,
  CreateOutput,
  Preview,
  Passage,
  Problem,
  Project,
  ProjectStart,
  DeletedProject,
  ErasePreview,
  EraseProject,
  ProjectErased,
  ProjectCollection,
  ProjectCollections,
  SearchResults,
  ProjectStatus,
  ProjectionMeta,
  Prompt,
  QueryEvent,
  ReviewLabelBody,
  ReviewLabelled,
  ReviewNext,
  ReviewSettings,
  Connection,
  LimitBody,
  Period,
  UsageSummary,
  UsageView,
  ShareConsentBody,
  ShareItem,
  ShareList,
  SharePreviewBody,
  LearnStatus,
  Settings,
  SystemInfo,
  HelpInfo,
  TraceDetail,
  TraceRecord,
  Starter,
  StarterResult,
  StarterRun,
  TraceSummary,
  UpdateConversation,
  UpdateProject,
  ActionView,
  AgentOffer,
  AgentSettings,
  AgentTaskView,
  ProjectFolderView,
  PushedChanges,
  RefuseChange,
  Repository,
  RepositoryDetail,
  StartAgentTask,
  TaskCopies,
  TaskChanges,
  TaskCopyRemoval,
  TaskFileParts,
  SkillFile,
  SkillsView,
  AnswerChanges,
  AnswerChoice,
  UndoOutcome,
  AnswerLineage,
  AppEvent,
} from "./types";

export const FOLDER_FILES = 50;

type UploadFile = { name: string; text: string } | { name: string; base64: string };

export interface AskRequest {
  collection: string;
  query: string;
  index_id?: string;
  rerank?: boolean;
  dense?: boolean;
  keyword?: boolean;
  verify?: boolean;
  provider?: string;
  conversation_id?: string;
  project_id?: string;
  parent_id?: string | null;
  mode?: "auto" | "sources" | "chat";
}

export interface ConversationFilter {
  project_id?: string;
  q?: string;
  status: ConversationStatus;
}

export type SourceSignalKind = "open_source" | "copy_span";

export interface Backend {
  readonly mode: "live" | "replay";
  health(): Promise<boolean>;
  collections(): Promise<Collection[]>;
  createCollection(name: string, llmPolicy: string): Promise<Collection>;
  updateCollection(id: string, patch: { llm_policy?: string; default_index_id?: string }): Promise<Collection>;
  projects(): Promise<Project[]>;
  project(id: string): Promise<Project>;
  createProject(name: string, start?: ProjectStart): Promise<Project>;
  updateProject(id: string, patch: UpdateProject): Promise<Project>;
  deleteProject(id: string): Promise<void>;
  deleteCollection(id: string): Promise<void>;
  projectModels(id: string): Promise<ModelOffer[]>;
  addConnection(wanted: NewConnection): Promise<ConnectionView>;
  removeConnection(id: string): Promise<void>;
  deletedProjects(): Promise<DeletedProject[]>;
  erasePreview(id: string): Promise<ErasePreview>;
  eraseProject(id: string, body: EraseProject): Promise<ProjectErased>;
  projectCollections(id: string): Promise<ProjectCollections>;
  projectConversations(id: string, status: ProjectStatus): Promise<Conversation[]>;
  search(query: string, project?: string): Promise<SearchResults>;
  linkCollection(project: string, collection: string): Promise<void>;
  unlinkCollection(project: string, collection: string): Promise<void>;
  unlinkHiddenCollections(project: string): Promise<void>;
  facts(): Promise<Fact[]>;
  createFact(statement: string, kind: Fact["kind"]): Promise<{ fact: Fact; known: boolean }>;
  correctFact(id: string, patch: CorrectFact): Promise<Fact>;
  confirmFact(id: string): Promise<Fact>;
  forgetFact(id: string): Promise<ForgottenFacts>;
  exportFacts(): Promise<FactExport>;
  indexes(collection: string): Promise<IndexInfo[]>;
  documents(collection: string): Promise<Document[]>;
  document(id: string, indexId?: string): Promise<DocumentDetail>;
  passage(documentId: string, start: number, end: number, context?: number): Promise<Passage>;
  ingest(collection: string, body: { source?: string; urls?: string[]; pipeline?: string }): Promise<Job>;
  upload(collection: string, files: UploadFile[], pipeline?: string): Promise<Job>;
  jobs(): Promise<Job[]>;
  job(id: string): Promise<Job>;
  folders(collection: string): Promise<ConnectedFolder[]>;
  estimateFolder(collection: string, location: string): Promise<FolderEstimate>;
  addFolder(collection: string, location: string): Promise<ConnectedFolder>;
  syncFolder(id: string, path?: string): Promise<ConnectedFolder>;
  removeFolder(id: string): Promise<void>;
  backgroundWork(): Promise<BackgroundWork>;
  pauseBackgroundWork(paused: boolean): Promise<BackgroundWork>;
  folderFiles(id: string, state: FileState, offset: number): Promise<FolderFile[]>;
  ask(req: AskRequest, signal?: AbortSignal): AsyncGenerator<QueryEvent>;
  traces(collection?: string): Promise<TraceSummary[]>;
  trace(id: string): Promise<TraceRecord & Partial<TraceDetail>>;
  provenance(id: string): Promise<unknown>;
  feedback(traceId: string, verdict: string, note?: string): Promise<void>;
  signal(traceId: string, kind: SourceSignalKind, source: string): Promise<void>;
  gaps(collection: string): Promise<GapReport>;
  projectionMeta(indexId: string, method?: string): Promise<ProjectionMeta>;
  projection(indexId: string, method?: string): Promise<ArrayBuffer>;
  evalSets(collection?: string): Promise<EvalSet[]>;
  evalCases(setId: string): Promise<EvalCase[]>;
  patchCase(id: string, patch: Partial<Pick<EvalCase, "review" | "gold_spans" | "question">>): Promise<EvalCase>;
  promote(traceId: string, evalSet: string): Promise<EvalCase>;
  experiments(): Promise<Experiment[]>;
  experiment(id: string): Promise<ExperimentDetail>;
  frontier(id: string, metric?: string): Promise<FrontierPoint[]>;
  settings(): Promise<Settings>;
  system(): Promise<SystemInfo | null>;
  help(): Promise<HelpInfo | null>;
  calibration(collection?: string): Promise<Calibration>;
  keys(): Promise<ApiKey[]>;
  createKey(name: string): Promise<ApiKey & { key: string }>;
  revokeKey(id: string): Promise<void>;
  backupStatus(): Promise<BackupStatus>;
  exportAll(folder: string): Promise<{ path: string }>;
  prepareRestore(folder: string): Promise<void>;
  cancelRestore(): Promise<void>;
  prompts(): Promise<Prompt[]>;
  pipelines(): Promise<string[]>;
  certifyItems(reviewer: string): Promise<Assignment>;
  saveLabels(labels: Labels): Promise<void>;
  claimRefs(traceId: string): Promise<ClaimRef[]>;
  lineage(answerId: string): Promise<AnswerLineage>;
  answerChanges(): Promise<AnswerChanges[]>;
  actions(): Promise<ActionView[]>;
  answerAction(id: string, answer: AnswerChoice): Promise<void>;
  skills(): Promise<SkillsView>;
  skillFile(name: string, path: string): Promise<SkillFile>;
  approveSkill(name: string, digest: string): Promise<void>;
  forgetSkill(name: string): Promise<void>;
  undoAction(id: string, seen?: string): Promise<UndoOutcome>;
  events(signal: AbortSignal): AsyncGenerator<AppEvent>;
  agentSettings(): Promise<AgentSettings>;
  setAgentSettings(enabled: boolean): Promise<AgentSettings>;
  agentOffer(conversation: string, repository?: string): Promise<AgentOffer>;
  repositories(project: string): Promise<Repository[]>;
  addRepository(project: string, path: string): Promise<Repository>;
  repository(id: string): Promise<RepositoryDetail>;
  removeRepository(id: string): Promise<void>;
  confirmCommand(repository: string, argv: string[]): Promise<void>;
  withdrawCommand(repository: string, command: string): Promise<void>;
  taskChanges(task: string): Promise<TaskChanges>;
  taskFile(task: string, path: string): Promise<TaskFileParts>;
  refuseChange(task: string, change: RefuseChange): Promise<{ action_id: string }>;
  commitTask(task: string, content: string, message: string): Promise<{ commit: string }>;
  pushTask(task: string, commit: string, address: string): Promise<PushedChanges>;
  taskCopies(project: string): Promise<TaskCopies>;
  removeTaskCopy(project: string, task: string, withWork: boolean): Promise<TaskCopyRemoval>;
  startAgentTask(conversation: string, body: StartAgentTask): Promise<AgentTaskView>;
  agentTasks(conversation: string): Promise<AgentTaskView[]>;
  stopAgentTask(id: string): Promise<AgentTaskView>;
  projectFolder(project: string): Promise<ProjectFolderView>;
  setProjectFolder(project: string, path: string): Promise<ProjectFolderView>;
  removeProjectFolder(project: string): Promise<ProjectFolderView>;
  judgeClaim(claimId: string, body: InlineJudgementBody): Promise<InlineJudgementResult>;
  reviewNext(): Promise<ReviewNext>;
  reviewLabel(item: string, body: ReviewLabelBody): Promise<ReviewLabelled>;
  reviewSettings(): Promise<ReviewSettings>;
  learnStatus(): Promise<LearnStatus>;
  setReviewBudget(dailyBudget: number): Promise<ReviewSettings>;
  connections(): Promise<Connection[]>;
  usage(): Promise<UsageView>;
  usageSummary(): Promise<UsageSummary>;
  setLimit(connectionId: string, period: Period, limit: LimitBody): Promise<void>;
  removeLimit(connectionId: string, period: Period): Promise<void>;
  shareClaims(): Promise<ShareList>;
  sharePreview(claimId: string, body: SharePreviewBody): Promise<ShareItem>;
  shareConsent(claimId: string, body: ShareConsentBody): Promise<ShareItem>;
  shareWithdraw(claimId: string): Promise<void>;
  conversations(filter: ConversationFilter): Promise<Conversation[]>;
  conversation(id: string): Promise<Conversation>;
  createConversation(title: string, projectId?: string): Promise<Conversation>;
  updateConversation(id: string, change: UpdateConversation): Promise<Conversation>;
  deleteConversation(id: string): Promise<void>;
  messages(conversationId: string): Promise<ConversationMessage[]>;
  createProjectCollection(id: string, displayName: string): Promise<ProjectCollection>;
  localServers(): Promise<LocalServer[]>;
  starters(): Promise<Starter[]>;
  runStarter(id: string, run: StarterRun, signal: AbortSignal): Promise<StarterResult>;
  outputs(project: string): Promise<Output[]>;
  output(id: string, version?: string): Promise<OutputText>;
  outputVersions(id: string): Promise<OutputVersion[]>;
  createOutput(body: CreateOutput): Promise<OutputText>;
  addOutputVersion(id: string, after: string, content: string): Promise<OutputText>;
  addAnswerVersion(id: string, after: string, messageId: string): Promise<OutputText>;
  previewOutput(id: string, messageId: string): Promise<Preview>;
  reviseOutput(id: string, after: string, request: string, signal: AbortSignal): Promise<OutputText>;
  restoreOutput(id: string, version: string): Promise<OutputText>;
  compareOutput(id: string, from: string, to: string): Promise<Comparison>;
  exportOutput(id: string, version: string, format: "markdown" | "word" | "csv"): Promise<{ name: string; file: Blob }>;
  deleteOutput(id: string): Promise<void>;
}

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly problem: Partial<Problem>,
  ) {
    super(problem.detail ?? problem.title ?? `HTTP ${status}`);
  }
}

export class Unreachable extends Error {
  constructor() {
    super("Lumen is not answering. Check that it is still running, then try again.");
  }
}

async function reach(url: string, init?: RequestInit): Promise<Response> {
  try {
    return await fetch(url, init);
  } catch (error) {
    throw error instanceof TypeError ? new Unreachable() : error;
  }
}

class ReadOnlyError extends Error {
  constructor() {
    super("Replay mode is read-only. Run the server to make changes.");
  }
}

function qs(params: Record<string, string | number | undefined>) {
  const entries = Object.entries(params).filter((e): e is [string, string | number] => e[1] !== undefined);
  return entries.length ? `?${new URLSearchParams(entries.map(([k, v]) => [k, String(v)]))}` : "";
}

export class LiveBackend implements Backend {
  readonly mode = "live" as const;

  constructor(
    private readonly base = "",
    private readonly apiKey?: string,
    private readonly startSecret?: Promise<string>,
  ) {}

  private async headers(extra?: HeadersInit): Promise<HeadersInit> {
    const token = (await this.startSecret) ?? this.apiKey;
    return { "content-type": "application/json", ...(token ? { authorization: `Bearer ${token}` } : {}), ...extra };
  }

  private async send(method: string, path: string, body?: unknown, signal?: AbortSignal) {
    const response = await reach(`${this.base}${path}`, {
      method,
      headers: await this.headers(),
      body: body === undefined ? undefined : JSON.stringify(body),
      signal,
    });
    if (!response.ok) {
      const problem = await response.json().catch(() => ({ title: response.statusText }));
      throw new ApiError(response.status, problem as Partial<Problem>);
    }
    return response;
  }

  private async request<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    const response = await this.send(method, path, body, signal);
    return response.status === 204 || response.headers.get("content-length") === "0"
      ? (undefined as T)
      : ((await response.json()) as T);
  }

  async health() {
    try {
      return (await reach(`${this.base}/health`)).ok;
    } catch {
      return false;
    }
  }

  collections = () => this.request<Collection[]>("GET", "/v1/collections");
  createCollection = (name: string, llm_policy: string) =>
    this.request<Collection>("POST", "/v1/collections", { name, llm_policy });
  updateCollection = (id: string, patch: { llm_policy?: string; default_index_id?: string }) =>
    this.request<Collection>("PATCH", `/v1/collections/${id}`, patch);
  projects = () => this.request<Project[]>("GET", "/v1/projects");
  project = (id: string) => this.request<Project>("GET", `/v1/projects/${encodeURIComponent(id)}`);
  createProject = (name: string, start?: ProjectStart) => this.request<Project>("POST", "/v1/projects", { name, ...start });
  updateProject = (id: string, patch: UpdateProject) =>
    this.request<Project>("PATCH", `/v1/projects/${encodeURIComponent(id)}`, patch);
  deletedProjects = () => this.request<DeletedProject[]>("GET", "/v1/deleted-projects");
  erasePreview = (id: string) => this.request<ErasePreview>("GET", `/v1/projects/${encodeURIComponent(id)}/erase-preview`);
  eraseProject = (id: string, body: EraseProject) =>
    this.request<ProjectErased>("POST", `/v1/projects/${encodeURIComponent(id)}/erase`, body);
  projectCollections = (id: string) =>
    this.request<ProjectCollections>("GET", `/v1/projects/${encodeURIComponent(id)}/collections`);
  projectConversations = (id: string, status: ProjectStatus) =>
    this.request<Conversation[]>("GET", `/v1/conversations${qs({ project_id: id, status })}`);
  search = (q: string, project_id?: string) => this.request<SearchResults>("GET", `/v1/search${qs({ q, project_id })}`);
  linkCollection = (project: string, collection: string) =>
    this.request<undefined>("PUT", `/v1/projects/${encodeURIComponent(project)}/collections/${collection}`, { access: "read" });
  unlinkCollection = (project: string, collection: string) =>
    this.request<undefined>("DELETE", `/v1/projects/${encodeURIComponent(project)}/collections/${collection}`);
  unlinkHiddenCollections = (project: string) =>
    this.request<undefined>("DELETE", `/v1/projects/${encodeURIComponent(project)}/hidden-collections`);
  facts = () => this.request<Fact[]>("GET", "/v1/facts");
  createFact = async (statement: string, kind: Fact["kind"]) => {
    const response = await this.send("POST", "/v1/facts", { statement, kind });
    return { fact: (await response.json()) as Fact, known: response.status === 200 };
  };
  correctFact = (id: string, patch: CorrectFact) => this.request<Fact>("PATCH", `/v1/facts/${encodeURIComponent(id)}`, patch);
  confirmFact = (id: string) => this.request<Fact>("POST", `/v1/facts/${encodeURIComponent(id)}/confirm`);
  forgetFact = (id: string) => this.request<ForgottenFacts>("DELETE", `/v1/facts/${encodeURIComponent(id)}`);
  exportFacts = () => this.request<FactExport>("GET", "/v1/facts/export");
  indexes = (c: string) => this.request<IndexInfo[]>("GET", `/v1/collections/${c}/indexes`);
  documents = (c: string) => this.request<Document[]>("GET", `/v1/collections/${c}/documents`);
  document = (id: string, indexId?: string) =>
    this.request<DocumentDetail>("GET", `/v1/documents/${id}${qs({ index_id: indexId })}`);
  passage = (id: string, start: number, end: number, context = 400) =>
    this.request<Passage>("GET", `/v1/documents/${id}/source${qs({ start, end, context })}`);
  ingest = (c: string, body: { source?: string; urls?: string[]; pipeline?: string }) =>
    this.request<Job>("POST", `/v1/collections/${c}/ingest`, body);
  upload = (c: string, files: UploadFile[], pipeline?: string) =>
    this.request<Job>("POST", `/v1/collections/${c}/upload`, { files, pipeline });
  jobs = () => this.request<Job[]>("GET", "/v1/jobs");
  job = (id: string) => this.request<Job>("GET", `/v1/jobs/${id}`);
  folders = (collection: string) => this.request<ConnectedFolder[]>("GET", `/v1/sources${qs({ collection })}`);
  estimateFolder = (collection: string, location: string) =>
    this.request<FolderEstimate>("POST", "/v1/sources/estimate", { collection, location });
  addFolder = (collection: string, location: string) =>
    this.request<ConnectedFolder>("POST", "/v1/sources", { collection, location });
  syncFolder = (id: string, path?: string) =>
    this.request<ConnectedFolder>("POST", `/v1/sources/${id}/sync${qs({ path })}`);
  removeFolder = (id: string) => this.request<undefined>("DELETE", `/v1/sources/${id}`);
  backgroundWork = () => this.request<BackgroundWork>("GET", "/v1/background");
  pauseBackgroundWork = (paused: boolean) => this.request<BackgroundWork>("PUT", "/v1/background", { paused });
  folderFiles = (id: string, state: FileState, offset: number) =>
    this.request<FolderFile[]>("GET", `/v1/sources/${id}/files${qs({ state, offset, limit: FOLDER_FILES })}`);

  async *ask(req: AskRequest, signal?: AbortSignal): AsyncGenerator<QueryEvent> {
    const response = await reach(`${this.base}/v1/query`, {
      method: "POST",
      headers: await this.headers({ accept: "text/event-stream" }),
      body: JSON.stringify({ ...req, stream: true }),
      signal,
    });
    if (!response.ok || !response.body) {
      const problem = await response.json().catch(() => ({ title: response.statusText }));
      throw new ApiError(response.status, problem as Partial<Problem>);
    }
    yield* readSse<QueryEvent>(response.body, signal);
  }

  traces = (collection?: string) => this.request<TraceSummary[]>("GET", `/v1/traces${qs({ collection, limit: 200 })}`);
  trace = (id: string) => this.request<TraceDetail>("GET", `/v1/traces/${id}`);
  provenance = (id: string) => this.request<unknown>("GET", `/v1/traces/${id}/provenance`);
  feedback = (trace_id: string, verdict: string, note?: string) =>
    this.request<undefined>("POST", "/v1/feedback", { trace_id, verdict, note });

  signal = async (trace_id: string, kind: SourceSignalKind, source: string) => {
    await this.request<unknown>("POST", "/v1/feedback/signals", { trace_id, kind, source });
  };
  gaps = (c: string) => this.request<GapReport>("GET", `/v1/collections/${c}/gaps`);
  projectionMeta = (id: string, method?: string) =>
    this.request<ProjectionMeta>("GET", `/v1/indexes/${id}/projection/meta${qs({ method })}`);

  async projection(id: string, method?: string) {
    const response = await reach(`${this.base}/v1/indexes/${id}/projection${qs({ method })}`, { headers: await this.headers() });
    if (!response.ok) throw new ApiError(response.status, { title: "projection unavailable" });
    return response.arrayBuffer();
  }

  evalSets = (collection?: string) => this.request<EvalSet[]>("GET", `/v1/eval-sets${qs({ collection })}`);
  evalCases = (id: string) => this.request<EvalCase[]>("GET", `/v1/eval-sets/${id}/cases`);
  patchCase = (id: string, patch: Partial<Pick<EvalCase, "review" | "gold_spans" | "question">>) =>
    this.request<EvalCase>("PATCH", `/v1/eval-cases/${id}`, patch);
  promote = (traceId: string, eval_set: string) =>
    this.request<EvalCase>("POST", `/v1/traces/${traceId}/promote`, { eval_set });
  experiments = () => this.request<Experiment[]>("GET", "/v1/experiments");
  experiment = (id: string) => this.request<ExperimentDetail>("GET", `/v1/experiments/${id}`);
  frontier = (id: string, metric?: string) =>
    this.request<FrontierPoint[]>("GET", `/v1/experiments/${id}/frontier${qs({ metric })}`);
  settings = () => this.request<Settings>("GET", "/v1/settings");
  system = () => this.request<SystemInfo>("GET", "/v1/system");
  help = () => this.request<HelpInfo>("GET", "/v1/help");
  calibration = (collection?: string) => this.request<Calibration>("GET", `/v1/calibration${qs({ collection })}`);
  keys = () => this.request<ApiKey[]>("GET", "/v1/keys");
  createKey = (name: string) => this.request<ApiKey & { key: string }>("POST", "/v1/keys", { name });
  revokeKey = (id: string) => this.request<undefined>("DELETE", `/v1/keys/${id}`);
  backupStatus = () => this.request<BackupStatus>("GET", "/v1/backup");
  exportAll = (folder: string) => this.request<{ path: string }>("POST", "/v1/backup/export", { folder });
  prepareRestore = (folder: string) => this.request<undefined>("POST", "/v1/backup/restore", { folder });
  cancelRestore = () => this.request<undefined>("DELETE", "/v1/backup/restore");
  certifyItems = (reviewer: string) => this.request<Assignment>("GET", `/v1/certify/items${qs({ reviewer })}`);
  claimRefs = (traceId: string) => this.request<ClaimRef[]>("GET", `/v1/traces/${traceId}/claims`);
  lineage = (answerId: string) => this.request<AnswerLineage>("GET", `/v1/answers/${encodeURIComponent(answerId)}/lineage`);
  answerChanges = () => this.request<AnswerChanges[]>("GET", `/v1/answers/changed${qs({ limit: 200 })}`);
  actions = () => this.request<ActionView[]>("GET", "/v1/actions");
  agentSettings = () => this.request<AgentSettings>("GET", "/v1/agent/settings");
  setAgentSettings = (enabled: boolean) => this.request<AgentSettings>("PUT", "/v1/agent/settings", { enabled });
  agentOffer = (conversation: string, repository?: string) =>
    this.request<AgentOffer>("GET", `/v1/conversations/${encodeURIComponent(conversation)}/agent-offer${qs({ repository_id: repository })}`);
  repositories = (project: string) => this.request<Repository[]>("GET", `/v1/projects/${encodeURIComponent(project)}/repositories`);
  addRepository = (project: string, path: string) => this.request<Repository>("POST", `/v1/projects/${encodeURIComponent(project)}/repositories`, { path });
  repository = (id: string) => this.request<RepositoryDetail>("GET", `/v1/repositories/${encodeURIComponent(id)}`);
  removeRepository = (id: string) => this.request<void>("DELETE", `/v1/repositories/${encodeURIComponent(id)}`);
  confirmCommand = (repository: string, argv: string[]) => this.request<void>("POST", `/v1/repositories/${encodeURIComponent(repository)}/commands`, { argv });
  withdrawCommand = (repository: string, command: string) =>
    this.request<void>("DELETE", `/v1/repositories/${encodeURIComponent(repository)}/commands/${encodeURIComponent(command)}`);
  taskChanges = (task: string) => this.request<TaskChanges>("GET", `/v1/agent-tasks/${encodeURIComponent(task)}/changes`);
  taskFile = (task: string, path: string) => this.request<TaskFileParts>("GET", `/v1/agent-tasks/${encodeURIComponent(task)}/changes/file${qs({ path })}`);
  refuseChange = (task: string, change: RefuseChange) =>
    this.request<{ action_id: string }>("POST", `/v1/agent-tasks/${encodeURIComponent(task)}/changes/refuse`, change);
  commitTask = (task: string, content: string, message: string) =>
    this.request<{ commit: string }>("POST", `/v1/agent-tasks/${encodeURIComponent(task)}/commit`, { content, message });
  pushTask = (task: string, commit: string, address: string) =>
    this.request<PushedChanges>("POST", `/v1/agent-tasks/${encodeURIComponent(task)}/push`, { commit, address });
  taskCopies = (project: string) => this.request<TaskCopies>("GET", `/v1/projects/${encodeURIComponent(project)}/task-copies`);
  removeTaskCopy = (project: string, task: string, withWork: boolean) =>
    this.request<TaskCopyRemoval>("DELETE", `/v1/projects/${encodeURIComponent(project)}/task-copies/${encodeURIComponent(task)}?with_work=${withWork}`);
  startAgentTask = (conversation: string, body: StartAgentTask) =>
    this.request<AgentTaskView>("POST", `/v1/conversations/${encodeURIComponent(conversation)}/agent-tasks`, body);
  agentTasks = (conversation: string) => this.request<AgentTaskView[]>("GET", `/v1/conversations/${encodeURIComponent(conversation)}/agent-tasks`);
  stopAgentTask = (id: string) => this.request<AgentTaskView>("POST", `/v1/agent-tasks/${encodeURIComponent(id)}/stop`);
  projectFolder = (project: string) => this.request<ProjectFolderView>("GET", `/v1/projects/${encodeURIComponent(project)}/folder`);
  setProjectFolder = (project: string, path: string) =>
    this.request<ProjectFolderView>("PUT", `/v1/projects/${encodeURIComponent(project)}/folder`, { path });
  removeProjectFolder = (project: string) => this.request<ProjectFolderView>("DELETE", `/v1/projects/${encodeURIComponent(project)}/folder`);
  skills = () => this.request<SkillsView>("GET", "/v1/skills");
  skillFile = (name: string, path: string) =>
    this.request<SkillFile>("GET", `/v1/skills/${encodeURIComponent(name)}/file${qs({ path })}`);
  approveSkill = async (name: string, digest: string) => {
    await this.request("PUT", `/v1/skills/${encodeURIComponent(name)}/approval`, { digest });
  };
  forgetSkill = async (name: string) => {
    await this.request("DELETE", `/v1/skills/${encodeURIComponent(name)}/approval`);
  };
  answerAction = async (id: string, answer: AnswerChoice) => {
    await this.request("POST", `/v1/actions/${encodeURIComponent(id)}/answer`, { answer });
  };
  undoAction = (id: string, seen?: string) => this.request<UndoOutcome>("POST", `/v1/actions/${encodeURIComponent(id)}/undo`, { seen });

  async *events(signal: AbortSignal): AsyncGenerator<AppEvent> {
    const response = await reach(`${this.base}/v1/events`, { headers: await this.headers({ accept: "text/event-stream" }), signal });
    if (!response.ok || !response.body) throw new ApiError(response.status, { title: response.statusText });
    yield* readSse<AppEvent>(response.body, signal);
  }

  judgeClaim = (claimId: string, body: InlineJudgementBody) =>
    this.request<InlineJudgementResult>("POST", `/v1/claims/${claimId}/judgements`, body);
  reviewNext = () => this.request<ReviewNext>("GET", "/v1/review/next");
  reviewLabel = (item: string, body: ReviewLabelBody) =>
    this.request<ReviewLabelled>("POST", `/v1/review/${item}/label`, body);
  reviewSettings = () => this.request<ReviewSettings>("GET", "/v1/review/settings");
  learnStatus = () => this.request<LearnStatus>("GET", "/v1/learn");
  connections = () => this.request<Connection[]>("GET", "/v1/connections");
  usage = () => this.request<UsageView>("GET", "/v1/usage");
  usageSummary = () => this.request<UsageSummary>("GET", "/v1/usage/summary");
  setLimit = async (connectionId: string, period: Period, limit: LimitBody) => {
    await this.request<undefined>("PUT", `/v1/connections/${connectionId}/limits/${period}`, limit);
  };
  removeLimit = async (connectionId: string, period: Period) => {
    await this.request<undefined>("DELETE", `/v1/connections/${connectionId}/limits/${period}`);
  };
  setReviewBudget = (daily_budget: number) =>
    this.request<ReviewSettings>("PUT", "/v1/review/settings", { daily_budget });
  shareClaims = () => this.request<ShareList>("GET", "/v1/share/claims");
  sharePreview = (claimId: string, body: SharePreviewBody) =>
    this.request<ShareItem>("POST", `/v1/claims/${claimId}/share`, body);
  shareConsent = (claimId: string, body: ShareConsentBody) =>
    this.request<ShareItem>("PUT", `/v1/claims/${claimId}/consent`, body);
  shareWithdraw = async (claimId: string) => {
    await this.request<undefined>("DELETE", `/v1/claims/${claimId}/consent`);
  };
  conversations = (filter: ConversationFilter) =>
    this.request<Conversation[]>("GET", `/v1/conversations${qs({ ...filter, limit: 200 })}`);
  conversation = (id: string) => this.request<Conversation>("GET", `/v1/conversations/${id}`);
  createConversation = (title: string, project_id?: string) =>
    this.request<Conversation>("POST", "/v1/conversations", { title, project_id });
  updateConversation = (id: string, change: UpdateConversation) =>
    this.request<Conversation>("PATCH", `/v1/conversations/${id}`, change);
  deleteConversation = async (id: string) => {
    await this.request<undefined>("DELETE", `/v1/conversations/${id}`);
  };
  messages = (id: string) => this.request<ConversationMessage[]>("GET", `/v1/conversations/${id}/messages`);
  createProjectCollection = (id: string, display_name: string) =>
    this.request<ProjectCollection>("POST", `/v1/projects/${id}/collections`, { display_name });
  localServers = () => this.request<LocalServer[]>("GET", "/v1/local-servers");
  deleteProject = (id: string) => this.request<undefined>("DELETE", `/v1/projects/${encodeURIComponent(id)}`);
  deleteCollection = (id: string) => this.request<undefined>("DELETE", `/v1/collections/${encodeURIComponent(id)}`);
  projectModels = (id: string) => this.request<ModelOffer[]>("GET", `/v1/projects/${encodeURIComponent(id)}/models`);
  addConnection = (wanted: NewConnection) => this.request<ConnectionView>("POST", "/v1/connections", wanted);
  removeConnection = async (id: string) => {
    await this.request("DELETE", `/v1/connections/${encodeURIComponent(id)}`);
  };
  starters = () => this.request<Starter[]>("GET", "/v1/starters");
  runStarter = (id: string, run: StarterRun, signal: AbortSignal) =>
    this.request<StarterResult>("POST", `/v1/starters/${encodeURIComponent(id)}/run`, run, signal);
  outputs = (project_id: string) => this.request<Output[]>("GET", `/v1/outputs${qs({ project_id })}`);
  output = (id: string, version?: string) =>
    this.request<OutputText>("GET", `/v1/outputs/${encodeURIComponent(id)}${version ? `/versions/${encodeURIComponent(version)}` : ""}`);
  outputVersions = (id: string) => this.request<OutputVersion[]>("GET", `/v1/outputs/${encodeURIComponent(id)}/versions`);
  createOutput = (body: CreateOutput) => this.request<OutputText>("POST", "/v1/outputs", body);
  addAnswerVersion = (id: string, after: string, message_id: string) =>
    this.request<OutputText>("POST", `/v1/outputs/${id}/versions`, { after, message_id });
  previewOutput = (id: string, message_id: string) => this.request<Preview>("POST", `/v1/outputs/${id}/preview`, { message_id });
  addOutputVersion = (id: string, after: string, content: string) =>
    this.request<OutputText>("POST", `/v1/outputs/${id}/versions`, { after, content });
  reviseOutput = (id: string, after: string, request: string, signal: AbortSignal) =>
    this.request<OutputText>("POST", `/v1/outputs/${id}/revise`, { after, request }, signal);
  restoreOutput = (id: string, version: string) => this.request<OutputText>("POST", `/v1/outputs/${id}/versions/${version}/restore`);
  compareOutput = (id: string, from: string, to: string) =>
    this.request<Comparison>("GET", `/v1/outputs/${id}/compare${qs({ from, to })}`);
  deleteOutput = async (id: string) => {
    await this.request<undefined>("DELETE", `/v1/outputs/${id}`);
  };

  async exportOutput(id: string, version: string, format: "markdown" | "word" | "csv") {
    const response = await reach(`${this.base}/v1/outputs/${id}/export${qs({ version, format })}`, { headers: await this.headers() });
    if (!response.ok) throw new ApiError(response.status, { title: "The file could not be made." });
    const name = /filename="([^"]+)"/.exec(response.headers.get("content-disposition") ?? "")?.[1];
    return { name: name ?? "result", file: await response.blob() };
  }

  saveLabels = (labels: Labels) => this.request<undefined>("PUT", `/v1/certify/labels/${encodeURIComponent(labels.reviewer)}`, labels);
  prompts = () => this.request<Prompt[]>("GET", "/v1/prompts");
  pipelines = () => this.request<string[]>("GET", "/v1/pipelines");
}

interface ReplayManifest {
  recorded_at: number;
  collections: Collection[];
  indexes: Record<string, IndexInfo[]>;
  documents: Record<string, Document[]>;
  traces: TraceSummary[];
  experiments: Experiment[];
  eval_sets: EvalSet[];
  settings: Settings;
  system?: SystemInfo;
  projections: Record<string, string[]>;
  prompts?: Prompt[];
}

const words = (s: string) => new Set(s.toLowerCase().match(/\w+/g) ?? []);

function similarity(a: string, b: string) {
  const wa = words(a);
  const wb = words(b);
  let shared = 0;
  wa.forEach((w) => wb.has(w) && shared++);
  return shared / Math.max(1, Math.max(wa.size, wb.size));
}

const refused = async (): Promise<never> => {
  throw new ReadOnlyError();
};

const sleep = (ms: number, signal?: AbortSignal) =>
  new Promise<void>((resolve) => {
    const t = setTimeout(resolve, ms);
    signal?.addEventListener("abort", () => (clearTimeout(t), resolve()));
  });

export function eventsFromTrace(t: TraceRecord): QueryEvent[] {
  const events: QueryEvent[] = [
    {
      type: "retrieval",
      trace_id: t.id,
      query: t.query,
      index_id: t.index_id ?? "",
      hits: t.hits,
      sources: t.sources,
      signals: { top_score: t.top_score ?? 0, gap: 0, coverage: t.coverage ?? null },
      timings: t.timings,
    },
  ];
  const abstain = t.abstain as { reason?: string; stage?: string; message?: string } | null;
  if (t.abstained && abstain?.stage !== "generation" && abstain?.stage !== "verification") {
    events.push({
      type: "abstain",
      reason: (abstain?.reason ?? "weak_retrieval") as never,
      confidence: t.confidence ?? 0,
      message: abstain?.message ?? "The retrieved evidence is too weak to answer.",
    });
  } else {
    const answer = t.answer ?? "";
    const claims = [...t.claims].sort((a, b) => a.end - b.end);
    let cursor = 0;
    for (const piece of answer.match(/\S+\s*/g) ?? []) {
      events.push({ type: "token", text: piece });
      cursor += piece.length;
      while (claims[0] && claims[0].end <= cursor) {
        const c = claims.shift()!;
        events.push({ type: "citation", sentence_index: c.sentence_index, source_tags: c.cited });
        events.push({ type: "claim_check", ...c });
      }
    }
    claims.forEach((c) => events.push({ type: "claim_check", ...c }));
    if (t.abstained) {
      events.push({
        type: "abstain",
        reason: (abstain?.reason ?? "unsupported_answer") as never,
        confidence: t.confidence ?? 0,
        message: abstain?.message ?? "Most of this answer is not supported by the retrieved evidence.",
      });
    }
  }
  events.push({
    type: "done",
    trace_id: t.id,
    answer: t.answer ?? "",
    verified_answer: t.abstained ? null : verifiedText(t.answer ?? "", t.claims, t.repairs),
    repairs: t.repairs,
    status: t.status ?? (t.abstained ? "abstained" : t.claims.length ? "verified" : "provisional"),
    abstained: t.abstained,
    confidence: t.confidence ?? 0,
    coverage: t.coverage ?? null,
    generator: `${t.generator ?? "recorded"} (replay)`,
    timings: t.timings,
  });
  return events;
}

export class ReplayBackend implements Backend {
  readonly mode = "replay" as const;
  private cache = new Map<string, Promise<unknown>>();

  constructor(private readonly root = `${import.meta.env.BASE_URL}replay`) {}

  private file<T>(path: string): Promise<T> {
    if (!this.cache.has(path)) {
      const request = reach(`${this.root}/${path}`).then((r) => {
        if (!r.ok) throw new ApiError(r.status, { title: `Not in the recording: ${path}` });
        return r.json();
      });
      request.catch(() => this.cache.delete(path));
      this.cache.set(path, request);
    }
    return this.cache.get(path) as Promise<T>;
  }

  manifest() {
    return this.file<ReplayManifest>("manifest.json");
  }

  private async collectionId(nameOrId: string) {
    const m = await this.manifest();
    return m.collections.find((c) => c.id === nameOrId || c.name === nameOrId)?.id ?? nameOrId;
  }

  async health() {
    return this.manifest().then(
      () => true,
      () => false,
    );
  }

  collections = async () => (await this.manifest()).collections;
  createCollection = async (): Promise<Collection> => {
    throw new ReadOnlyError();
  };
  updateCollection = async (): Promise<Collection> => {
    throw new ReadOnlyError();
  };
  projects = async () => [] as Project[];
  project = async (): Promise<Project> => {
    throw new ReadOnlyError();
  };
  createProject = async (): Promise<Project> => {
    throw new ReadOnlyError();
  };
  updateProject = async (): Promise<Project> => {
    throw new ReadOnlyError();
  };
  deletedProjects = async (): Promise<DeletedProject[]> => [];
  erasePreview = async (): Promise<ErasePreview> => {
    throw new ReadOnlyError();
  };
  eraseProject = async (): Promise<ProjectErased> => {
    throw new ReadOnlyError();
  };
  search = async (): Promise<SearchResults> => ({ files: [], conversations: [], results: [], words_only: [], not_searched: [] });
  projectCollections = async (): Promise<ProjectCollections> => ({ collections: [], hidden: 0 });
  projectConversations = async () => [] as Conversation[];
  facts = async () => [] as Fact[];
  createFact = async (): Promise<{ fact: Fact; known: boolean }> => {
    throw new ReadOnlyError();
  };
  correctFact = async (): Promise<Fact> => {
    throw new ReadOnlyError();
  };
  confirmFact = async (): Promise<Fact> => {
    throw new ReadOnlyError();
  };
  forgetFact = async (): Promise<ForgottenFacts> => {
    throw new ReadOnlyError();
  };
  exportFacts = async (): Promise<FactExport> => {
    throw new ReadOnlyError();
  };
  linkCollection = async () => {
    throw new ReadOnlyError();
  };
  unlinkCollection = async () => {
    throw new ReadOnlyError();
  };
  unlinkHiddenCollections = async () => {
    throw new ReadOnlyError();
  };
  indexes = async (c: string) => (await this.manifest()).indexes[await this.collectionId(c)] ?? [];
  documents = async (c: string) => (await this.manifest()).documents[await this.collectionId(c)] ?? [];
  document = (id: string) => this.file<DocumentDetail>(`documents/${id}.json`);

  async passage(id: string, start: number, end: number, context = 400): Promise<Passage> {
    const d = await this.document(id);
    const chars = Array.from(d.text);
    const revision = d.document.revision ?? 1;
    return {
      document_id: id,
      revision,
      current_revision: revision,
      uri: d.document.uri,
      start,
      end,
      before: chars.slice(Math.max(0, start - context), start).join(""),
      text: chars.slice(start, end).join(""),
      after: chars.slice(end, end + context).join(""),
    };
  }

  ingest = async (): Promise<Job> => {
    throw new ReadOnlyError();
  };
  upload = async (): Promise<Job> => {
    throw new ReadOnlyError();
  };
  jobs = async () => [] as Job[];
  job = async (): Promise<Job> => {
    throw new ReadOnlyError();
  };
  folders = async () => [] as ConnectedFolder[];
  estimateFolder = async (): Promise<FolderEstimate> => {
    throw new ReadOnlyError();
  };
  addFolder = async (): Promise<ConnectedFolder> => {
    throw new ReadOnlyError();
  };
  syncFolder = async (): Promise<ConnectedFolder> => {
    throw new ReadOnlyError();
  };
  removeFolder = async () => {
    throw new ReadOnlyError();
  };
  backgroundWork = async (): Promise<BackgroundWork> => {
    throw new ReadOnlyError();
  };
  pauseBackgroundWork = async (): Promise<BackgroundWork> => {
    throw new ReadOnlyError();
  };
  folderFiles = async () => [] as FolderFile[];

  async *ask(req: AskRequest, signal?: AbortSignal): AsyncGenerator<QueryEvent> {
    const m = await this.manifest();
    const collection = await this.collectionId(req.collection);
    const answered = m.traces.filter((t) => t.kind === "answer" && (!t.collection_id || t.collection_id === collection));
    const best = answered
      .map((t) => ({ t, s: similarity(req.query, t.query) }))
      .sort((a, b) => b.s - a.s)[0];
    if (!best || best.s < 0.5) {
      const examples = answered.slice(0, 3).map((t) => `“${t.query}”`).join(", ");
      yield { type: "error", message: `Replay mode answers recorded questions only. Try ${examples || "a recorded question"}.` };
      return;
    }
    const trace = await this.trace(best.t.id);
    const events = eventsFromTrace(trace);
    const perToken = Math.max(12, Math.min(45, (trace.timings.generate_ms || 600) / Math.max(1, events.length)));
    for (const event of events) {
      if (signal?.aborted) return;
      await sleep(event.type === "retrieval" ? Math.min(400, trace.timings.total_ms - trace.timings.generate_ms) : perToken, signal);
      yield event;
    }
  }

  traces = async (collection?: string) => {
    const m = await this.manifest();
    const id = collection ? await this.collectionId(collection) : undefined;
    return m.traces.filter((t) => !id || t.collection_id === id);
  };
  trace = (id: string) => this.file<TraceRecord & Partial<TraceDetail>>(`traces/${id}.json`);
  provenance = async (): Promise<unknown> => {
    throw new ReadOnlyError();
  };
  feedback = async () => {
    throw new ReadOnlyError();
  };
  signal = async () => {};
  gaps = async (c: string) => this.file<GapReport>(`gaps/${await this.collectionId(c)}.json`);
  projectionMeta = async (id: string, method?: string) => {
    const methods = (await this.manifest()).projections[id] ?? [];
    return this.file<ProjectionMeta>(`projections/${id}.${method ?? methods[0] ?? "pca"}.json`);
  };

  async projection(id: string, method?: string) {
    const methods = (await this.manifest()).projections[id] ?? [];
    const r = await reach(`${this.root}/projections/${id}.${method ?? methods[0] ?? "pca"}.bin`);
    if (!r.ok) throw new ApiError(r.status, { title: "projection not in the recording" });
    return r.arrayBuffer();
  }

  evalSets = async (collection?: string) => {
    const m = await this.manifest();
    const id = collection ? await this.collectionId(collection) : undefined;
    return m.eval_sets.filter((s) => !id || s.collection_id === id);
  };
  evalCases = (id: string) => this.file<EvalCase[]>(`eval/${id}.json`);
  patchCase = async (): Promise<EvalCase> => {
    throw new ReadOnlyError();
  };
  promote = async (): Promise<EvalCase> => {
    throw new ReadOnlyError();
  };
  experiments = async () => (await this.manifest()).experiments;
  experiment = (id: string) => this.file<ExperimentDetail>(`experiments/${id}.json`);
  frontier = (id: string) => this.file<FrontierPoint[]>(`experiments/${id}.frontier.json`);
  settings = async () => (await this.manifest()).settings;
  system = async () => (await this.manifest()).system ?? null;
  help = async () => null;
  calibration = async () => (await this.manifest()).settings.calibration;
  keys = async () => [] as ApiKey[];
  createKey = async (): Promise<ApiKey & { key: string }> => {
    throw new ReadOnlyError();
  };
  revokeKey = async () => {
    throw new ReadOnlyError();
  };
  backupStatus = async (): Promise<BackupStatus> => {
    throw new ReadOnlyError();
  };
  exportAll = async (): Promise<{ path: string }> => {
    throw new ReadOnlyError();
  };
  prepareRestore = async () => {
    throw new ReadOnlyError();
  };
  cancelRestore = async () => {
    throw new ReadOnlyError();
  };
  prompts = async () => (await this.manifest()).prompts ?? [];
  pipelines = async () => [] as string[];
  certifyItems = async (): Promise<Assignment> => {
    throw new ReadOnlyError();
  };
  saveLabels = async () => {
    throw new ReadOnlyError();
  };
  claimRefs = async () => [] as ClaimRef[];
  lineage = async (answerId: string): Promise<AnswerLineage> => ({ answer_id: answerId, in_chat: false, sentences: [] });
  answerChanges = async () => [] as AnswerChanges[];
  actions = async () => [] as ActionView[];
  agentSettings = async (): Promise<AgentSettings> => ({ enabled: false });
  setAgentSettings = async (): Promise<AgentSettings> => {
    throw new ReadOnlyError();
  };
  agentOffer = async (): Promise<AgentOffer> => {
    throw new ReadOnlyError();
  };
  repositories = async () => [] as Repository[];
  addRepository = async (): Promise<Repository> => {
    throw new ReadOnlyError();
  };
  repository = async (): Promise<RepositoryDetail> => {
    throw new ReadOnlyError();
  };
  removeRepository = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  confirmCommand = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  withdrawCommand = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  taskChanges = async (): Promise<TaskChanges> => {
    throw new ReadOnlyError();
  };
  taskFile = async (): Promise<TaskFileParts> => {
    throw new ReadOnlyError();
  };
  refuseChange = async (): Promise<{ action_id: string }> => {
    throw new ReadOnlyError();
  };
  commitTask = async (): Promise<{ commit: string }> => {
    throw new ReadOnlyError();
  };
  pushTask = async (): Promise<PushedChanges> => {
    throw new ReadOnlyError();
  };
  taskCopies = async (): Promise<TaskCopies> => ({ copies: [], bytes: 0 });
  removeTaskCopy = async (): Promise<TaskCopyRemoval> => {
    throw new ReadOnlyError();
  };
  startAgentTask = async (): Promise<AgentTaskView> => {
    throw new ReadOnlyError();
  };
  agentTasks = async () => [] as AgentTaskView[];
  stopAgentTask = async (): Promise<AgentTaskView> => {
    throw new ReadOnlyError();
  };
  projectFolder = async (): Promise<ProjectFolderView> => ({ path: null });
  setProjectFolder = async (): Promise<ProjectFolderView> => {
    throw new ReadOnlyError();
  };
  removeProjectFolder = async (): Promise<ProjectFolderView> => {
    throw new ReadOnlyError();
  };
  skills = async (): Promise<SkillsView> => ({ folder: "", skills: [], refused: [] });
  skillFile = async (): Promise<SkillFile> => {
    throw new ReadOnlyError();
  };
  approveSkill = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  forgetSkill = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  answerAction = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  undoAction = async (): Promise<UndoOutcome> => {
    throw new ReadOnlyError();
  };
  async *events(): AsyncGenerator<AppEvent> {}
  judgeClaim = async (): Promise<InlineJudgementResult> => {
    throw new ReadOnlyError();
  };
  reviewNext = async (): Promise<ReviewNext> => {
    throw new ReadOnlyError();
  };
  reviewLabel = async (): Promise<ReviewLabelled> => {
    throw new ReadOnlyError();
  };
  reviewSettings = async (): Promise<ReviewSettings> => {
    throw new ReadOnlyError();
  };
  learnStatus = async (): Promise<LearnStatus> => {
    throw new ReadOnlyError();
  };
  setReviewBudget = async (): Promise<ReviewSettings> => {
    throw new ReadOnlyError();
  };
  connections = async (): Promise<Connection[]> => {
    throw new ReadOnlyError();
  };
  usage = async (): Promise<UsageView> => {
    throw new ReadOnlyError();
  };
  usageSummary = async (): Promise<UsageSummary> => {
    throw new ReadOnlyError();
  };
  setLimit = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  removeLimit = async (): Promise<void> => {
    throw new ReadOnlyError();
  };
  shareClaims = async (): Promise<ShareList> => {
    throw new ReadOnlyError();
  };
  sharePreview = async (): Promise<ShareItem> => {
    throw new ReadOnlyError();
  };
  shareConsent = async (): Promise<ShareItem> => {
    throw new ReadOnlyError();
  };
  shareWithdraw = async () => {
    throw new ReadOnlyError();
  };
  conversations = async () => [] as Conversation[];
  conversation = async (): Promise<Conversation> => {
    throw new ReadOnlyError();
  };
  createConversation = async (): Promise<Conversation> => {
    throw new ReadOnlyError();
  };
  updateConversation = async (): Promise<Conversation> => {
    throw new ReadOnlyError();
  };
  deleteConversation = async () => {
    throw new ReadOnlyError();
  };
  messages = async () => [] as ConversationMessage[];
  createProjectCollection = async (): Promise<ProjectCollection> => {
    throw new ReadOnlyError();
  };
  localServers = async () => [] as LocalServer[];
  deleteProject = refused;
  deleteCollection = refused;
  projectModels = async () => [] as ModelOffer[];
  addConnection = refused;
  removeConnection = refused;
  starters = async () => [] as Starter[];
  runStarter = refused;
  outputs = async () => [] as Output[];
  output = refused;
  outputVersions = refused;
  addOutputVersion = refused;
  reviseOutput = refused;
  restoreOutput = refused;
  createOutput = refused;
  addAnswerVersion = refused;
  previewOutput = refused;
  compareOutput = refused;
  exportOutput = refused;
  deleteOutput = refused;
}
