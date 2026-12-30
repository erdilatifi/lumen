mod action;
mod adapter;
mod agent_task;
mod alive;
mod artefacts;
mod background;
mod claim_feedback;
mod connection;
mod conversation;
mod erase;
mod erase_project;
mod evidence;
mod fact;
mod forget;
mod influence;
mod keyword;
mod labels;
mod learning;
mod memory;
mod meta;
mod output;
mod project_file;
mod project_learned;
mod project_learning;
mod project_ranking;
mod qdrant;
mod records;
mod repository;
mod rerank;
mod review;
mod sampling;
mod schedule;
mod search;
mod search_index;
mod shadow;
mod share;
mod skill_approval;
mod source;
mod tool_server;
mod upgrade;
mod usage;
mod vector;
mod workspace;

pub use action::{ActionRecord, ActionState};
pub use adapter::{AdapterCounts, AdapterExample, AdapterExport, ChampionAdapter, VERIFIER};
pub use agent_task::{
    AgentTask, AgentTaskEnd, AgentTaskLimits, AgentTaskSpent, AgentTaskStart, AgentTaskState,
    NewAgentTask, ProjectFolderRecord,
};
pub use alive::{Alive, in_use};
pub use artefacts::{
    BOOST_DAYS, CALIBRATION, DISPLAY, DISPLAY_LABELS, DisplayChecker, DisplayFit, DisplayStatus,
    Displayed, HoldoutRead, Interval, LearnEvent, LearnReport, LearnSettings, LearnStatus,
    LoopRecipe, NewArtefact, RECIPE, RECIPE_FORMAT, ReliabilityBin, SHADOW_CLAIMS, SHADOW_DAYS,
    ScopeStatus, StoredArtefact, THRESHOLD, artefact_id, displayed, fixed_knobs, scope_of,
};
pub use background::BackgroundJob;
pub use claim_feedback::{APP_CONFIRM, APP_DISPUTE, ClaimRef, ClaimVerdict};
pub use connection::{
    Connection, ConnectionMethod, ConnectionStatus, ConnectionUpdate, NewConnection, SecretRef,
};
pub use conversation::{
    AnswerKind, Conversation, ConversationChange, ConversationSearch, ConversationStatus, Message,
    MessagePart, MessageRole, MessageStatus, NewMessage, PART_VERSION, Part, PartContent,
};
pub use erase::ErasedText;
pub use erase_project::{DeletedProject, Erasure, HeldCollection, ProjectHoldings};
pub use evidence::{
    AnswerChange, ChangedAnswer, CheckResult, CheckedBy, EvidenceRole, LinkedDocument,
    OLDER_ANSWERS, Place, Support, Verdict, VerdictEvent, VerdictReason, VerdictState,
    WaitingClaim, WaitingDocument,
};
pub use fact::SHORTEST_WORDING_WIPED_EVERYWHERE;
pub use fact::{
    CheckedStatement, Fact, FactChange, FactEvent, FactFilter, FactKind, FactLink, FactOrigin,
    FactPlace, FactReason, FactScope, FactSource, FactStatus, ForgottenFacts, MAX_STATEMENT_CHARS,
    NewFact,
};
pub use forget::Forgotten;
pub use influence::Unit as InfluenceUnit;
pub use keyword::KeywordIndex;
pub use labels::{
    AgreementReport, ClaimLabel, EstimateReport, LabelReport, LabelSettings, LabellerReport,
    MissReport, status_name,
};
pub use learning::*;
pub use lumen_stats::influence::{Capped, MAX_LABELLER_SHARE};
pub use lumen_stats::labels::{BANDS, band_of_score};
pub use memory::{
    Abstentions, ContradictionPair, FailureCounts, MemoryGate, MemoryHit, NearPending, Probe,
    ProbeSource, RejectedClaims, RoutedCounts, RoutedTargets, remember,
};
pub use meta::{DocumentChange, Replay, Store, normalize_groups};
pub use output::{MadeBy, NewOutput, NewVersion, Output, OutputCheck, OutputKind, OutputVersion};
pub use project_file::{
    FileCollection, FileConversation, FileDocument, FileMessage, FileOutput, FileVersion,
    ImportedProject, LEFT_OUT, MAX_PROJECT_COLLECTIONS, MAX_PROJECT_ENTRIES,
    MAX_PROJECT_FILE_BYTES, MAX_PROJECT_TEXT_BYTES, NOT_IN_THE_FILE, PROJECT_FILE_FORMAT,
    ProjectFile,
};
pub use project_learned::{LearnedAlarm, LearnedChange, LearnedTrial, ProjectLearned};
pub use project_learning::{
    LearningSignal, NewPromotion, PROJECT_SIGNAL_LIMIT, ProjectSignals, Promotion, PromotionAction,
    SignalsReading, Strength, project_scope,
};
pub use project_ranking::{PROJECT_SCOPE, ProjectCandidate, ProjectShadow, ProjectVerdict};
pub use qdrant::{QdrantIndex, QdrantParams};
pub use records::*;
pub use repository::{ConfirmedCommand, NewRepository, Repository};
pub use rerank::{
    COPY_SPAN, ChunkSupport, Exposure, LabelledQuery, OPEN_SOURCE, RERANKER, RERANKER_SHADOW,
    RerankCandidate, RerankShadow,
};
pub use review::{Candidate, ReviewItemRow, ServedBands};
pub use sampling::{Draw, Priority, Sampling, drawn, unit};
pub use schedule::{NewSchedule, Repeats, Schedule};
pub use search::{Found, Searchable};
pub use shadow::{ShadowOutcome, ShadowPending, ShadowReport, ShadowScore, ShadowTarget};
pub use share::{ShareConsent, ShareRecord, ShareTrusted, ShareVote};
pub use skill_approval::SkillApproval;
pub use source::{
    DocumentSource, ItemCounts, ItemState, NewSource, SeenFile, Source, SourceChange,
    SourceChanges, SourceItem, SourceKind, SourceListing, SourceStatus, SyncRun, Trust,
};
pub use tool_server::{ToolApproval, ToolRoute, ToolServer};
pub use usage::{
    Activity, LimitAction, NewUsage, Period, SpendingLimit, Spent, Started, UsageTotal,
};
pub use vector::{CodeBits, FlatIndex, Rescored, Scored, VectorIndex, Vectors};
pub use workspace::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, NewProject, NewProjectCollection, Project, ProjectAccess,
    ProjectChange, ProjectCollection, ProjectStatus, Workspace,
};

pub fn new_id() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}
