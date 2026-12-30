import type { components } from "./schema";

type Schemas = components["schemas"];

export type Chunk = Schemas["Chunk"];
export type Hit = Schemas["Hit"];
export type Source = Schemas["Source"];
export type StageTimings = Schemas["StageTimings"];
export type ClaimCheck = Schemas["ClaimCheck"];
export type CheckedClaim = Schemas["CheckedClaim"];
export type Verdict = Schemas["Verdict"];
export type RepairRecord = Schemas["RepairRecord"];
export type Calibration = Schemas["Calibration"];
export type RiskContract = Schemas["RiskContract"];
export type QueryEvent = Schemas["QueryEvent"];
export type Problem = Schemas["Problem"];
export type Collection = Schemas["Collection"];
export type Project = Schemas["Project"];
export type DeletedProject = Schemas["DeletedProject"];
export type ErasePreview = Schemas["ErasePreview"];
export type EraseProject = Schemas["EraseProject"];
export type ProjectErased = Schemas["ProjectErased"];
export type Conversation = Schemas["Conversation"];
export type ProjectCollections = Schemas["ProjectCollections"];
export type SearchResults = Schemas["SearchResults"];
export type Found = Schemas["Found"];
export type ProjectStatus = Schemas["ProjectStatus"];
export type UpdateProject = Schemas["UpdateProject"];
export type ProjectStart = Pick<Schemas["CreateProject"], "goal" | "llm_policy">;
export type Fact = Schemas["Fact"];
export type FactExport = Schemas["FactExport"];
export type ForgottenFacts = Schemas["ForgottenFacts"];
export type CorrectFact = Schemas["CorrectFact"];
export type LlmPolicy = Schemas["LlmPolicy"];
export type IndexInfo = Schemas["IndexInfo"];
export type Document = Schemas["Document"];
export type DocumentDetail = Schemas["DocumentDetail"];
export type ConversationStatus = Schemas["ConversationStatus"];
export type ConversationMessage = Schemas["ConversationMessage"];
export type FileDate = Schemas["FileDate"];
export type FileOrigin = Schemas["FileOrigin"];
export type FileStatement = Schemas["FileStatement"];
export type Provenance = Schemas["Provenance"];
export type UpdateConversation = Schemas["UpdateConversation"];
export type ProjectCollection = Schemas["ProjectCollection"];
export type LocalServer = Schemas["LocalServer"];
export type ConnectionView = Schemas["ConnectionView"];
export type NewConnection = Schemas["NewConnectionBody"];
export type ModelOffer = Schemas["ModelOffer"];
export type Output = Schemas["Output"];
export type OutputKind = Schemas["OutputKind"];
export type OutputText = Schemas["OutputText"];
export type OutputVersion = Schemas["OutputVersion"];
export type CreateOutput = Schemas["CreateOutput"];
export type ComparedLine = Schemas["ComparedLine"];
export type Preview = Schemas["Preview"];
export type Comparison = Schemas["Comparison"];
export type FileUse = Schemas["FileUse"];
export type Starter = Schemas["Starter"];
export type StarterRun = Schemas["StarterRun"];
export type StarterResult = Schemas["StarterResult"];
export type Job = Schemas["Job"];
export type BackgroundWork = Schemas["BackgroundWork"];
export type ConnectedFolder = Schemas["ConnectedFolder"];
export type FolderEstimate = Schemas["FolderEstimate"];
export type FolderFile = Schemas["FolderFile"];
export type FileState = Schemas["FileState"];
export type TraceRecord = Schemas["TraceRecord"];
export type TraceDetail = Schemas["TraceDetail"];
export type Calibrated = Schemas["Calibrated"];
export type DisplayStatus = Schemas["DisplayStatus"];
export type TraceSummary = Schemas["TraceSummary"];
export type GapReport = Schemas["GapReport"];
export type ProjectionMeta = Schemas["ProjectionMeta"];
export type Settings = Schemas["Settings"];
export type SystemInfo = Schemas["SystemInfo"];
export type HelpInfo = Schemas["HelpInfo"];
export type ClaimRef = Schemas["ClaimRef"];
export type AppEvent = Schemas["AppEvent"];
export type AnswerChanges = Schemas["AnswerChanges"];
export type ActionView = Schemas["ActionView"];
export type QuestionView = Schemas["QuestionView"];
export type AgentSettings = Schemas["AgentSettings"];
export type AgentOffer = Schemas["AgentOffer"];
export type AgentLimits = Schemas["AgentLimits"];
export type AgentTaskView = Schemas["AgentTaskView"];
export type StartAgentTask = Schemas["StartAgentTask"];
export type ProjectFolderView = Schemas["ProjectFolderView"];
export type Repository = Schemas["Repository"];
export type TaskCopies = Schemas["TaskCopies"];
export type TaskCopy = Schemas["TaskCopy"];
export type TaskCopyRemoval = Schemas["TaskCopyRemoval"];
export type RepositoryDetail = Schemas["RepositoryDetail"];
export type TaskChanges = Schemas["TaskChanges"];
export type TaskFile = Schemas["TaskFile"];
export type TaskFileParts = Schemas["TaskFileParts"];
export type TaskFilePart = Schemas["TaskFilePart"];
export type RefuseChange = Schemas["RefuseChange"];
export type PushedChanges = Schemas["PushedChanges"];
export type Shown = Schemas["Shown"];
export type AnswerChoice = Schemas["AnswerChoice"];
export type UndoOutcome = Schemas["UndoOutcome"];
export type AnswerLineage = Schemas["AnswerLineage"];
export type SentenceLineage = Schemas["SentenceLineage"];
export type SentenceState = Schemas["SentenceState"];
export type StateReason = Schemas["StateReason"];
export type LinkedPlace = Schemas["LinkedPlace"];
export type InlineJudgementBody = Schemas["InlineJudgementBody"];
export type InlineJudgementResult = Schemas["InlineJudgementResult"];
export type JudgementReason = Schemas["JudgementReason"];
export type Stance = Schemas["Stance"];
export type ReviewItem = Schemas["ReviewItem"];
export type ReviewNext = Schemas["ReviewNext"];
export type ReviewProgress = Schemas["ReviewProgress"];
export type ReviewLabel = Schemas["ReviewLabel"];
export type ReviewLabelBody = Schemas["ReviewLabelBody"];
export type ReviewLabelled = Schemas["ReviewLabelled"];
export type ReviewSettings = Schemas["ReviewSettings"];
export type Connection = Schemas["ConnectionView"];
export type LimitBody = Schemas["LimitBody"];
export type LimitView = Schemas["LimitView"];
export type Period = Schemas["Period"];
export type UsageSummary = Schemas["UsageSummary"];
export type UsageTotal = Schemas["UsageTotal"];
export type UsageView = Schemas["UsageView"];
export type BackupStatus = Schemas["BackupStatus"];
export type ShareConsentBody = Schemas["ShareConsentBody"];
export type ShareItem = Schemas["ShareItem"];
export type ShareLicence = Schemas["ShareLicence"];
export type ShareList = Schemas["ShareList"];
export type SharePreviewBody = Schemas["SharePreviewBody"];
export type LearnStatus = Schemas["LearnStatus"];
export type ScopeStatus = Schemas["ScopeStatus"];
export type LearnInterval = Schemas["Interval"];
export type ReviewSpan = Schemas["ReviewSpan"];
export type EvidenceShown = Schemas["EvidenceShown"];
export type Assignment = Schemas["Assignment"];
export type Labels = Schemas["Labels"];
export type EvalSet = Schemas["EvalSet"];
export type EvalCase = Schemas["EvalCase"];
export type Experiment = Schemas["Experiment"];
export type ApiKey = Schemas["ApiKey"];
export type Passage = Schemas["Passage"];
export type FrontierPoint = Schemas["FrontierPoint"];

export type CurvePoint = Schemas["CurvePoint"];

export interface Prompt {
  name: string;
  version: number;
  body: string;
  content_hash: string;
  created_at: number;
}

export type EventOf<T extends QueryEvent["type"]> = Extract<QueryEvent, { type: T }>;

export interface ProviderStatus {
  named_only: boolean;
  name: string;
  base_url: string;
  model: string;
  local: boolean;
  has_key: boolean;
  available: boolean;
  breaker: "closed" | "open" | "half_open";
}

interface Interval {
  low: number;
  high: number;
  n: number;
}

export interface CaseRow {
  case_id: string;
  kind: string;
  split: string;
  latency_ms: number;
  recall_at_budget?: number;
  context_precision?: number;
  mrr?: number;
  ndcg_at_10?: number;
}

export type RunResult = Omit<Schemas["RunResult"], "metrics" | "intervals" | "per_case" | "config"> & {
  config: Record<string, unknown>;
  metrics: Record<string, number>;
  intervals: Record<string, Interval>;
  per_case?: CaseRow[] | null;
};

export interface ExperimentDetail {
  experiment: Experiment;
  results: RunResult[];
}
export type SkillsView = Schemas["SkillsView"];
export type SkillView = Schemas["SkillView"];
export type SkillFile = Schemas["SkillFile"];
