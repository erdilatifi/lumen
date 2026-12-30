pub mod actions;
pub mod agent_tasks;
pub mod background;
pub mod backup;
pub mod certify;
pub mod connections;
pub mod conversations;
pub mod error;
pub mod events;
pub mod evidence;
pub mod facts;
pub mod guard;
pub mod help;
pub mod learn;
pub mod openai;
pub mod output_lineage;
pub mod outputs;
pub mod project_file;
pub mod projects;
pub mod repositories;
pub mod review;
pub mod routes;
pub mod schedules;
pub mod search;
pub mod share;
pub mod skills;
pub mod sources;
pub mod starters;
pub mod task_copies;
pub mod task_review;
pub mod tools;
pub mod usage;
pub mod verify;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::{Method, Uri};
use axum::routing::{any, delete, get, post};
use axum::{Extension, Json, Router};
use serde_json::Value;
use tower_http::services::{ServeDir, ServeFile};
use utoipa::OpenApi;

use crate::access::Caller;
use crate::background::{ThisMachine, Work, spawn};
use crate::engine::Engine;
use crate::recheck;
use error::ApiError;
use guard::{GuardState, RateLimiter};
use routes::*;

const UPLOAD_LIMIT_BYTES: usize = 48 * 1024 * 1024;
pub const BODY_LIMIT_BYTES: usize = 8 * 1024 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Lumen API",
        description = "A RAG engine that links every answer sentence to its evidence."
    ),
    paths(
        background::background_work,
        background::set_background_work,
        skills::list_skills,
        skills::skill_file,
        skills::approve_skill,
        skills::forget_skill,
        backup::backup_status,
        backup::export_everything,
        backup::delete_old_copies,
        backup::prepare_restore,
        backup::cancel_restore,
        connections::list_connections,
        connections::add_connection,
        connections::change_connection,
        connections::remove_connection,
        connections::test_connection,
        connections::project_models,
        connections::project_connections,
        tools::list_tool_servers,
        tools::add_tool_server,
        tools::change_tool_server,
        tools::remove_tool_server,
        tools::replace_tool_key,
        tools::look_at_tools,
        tools::begin_tool_sign_in,
        tools::tool_sign_in,
        tools::approve_tool,
        tools::withdraw_tool,
        tools::project_tool_servers,
        tools::add_project_tool_server,
        tools::remove_project_tool_server,
        usage::usage,
        usage::usage_summary,
        usage::set_limit,
        usage::remove_limit,
        list_collections,
        create_collection,
        get_collection,
        delete_collection,
        organise,
        list_indexes,
        list_documents,
        get_document,
        list_revisions,
        ingest,
        upload,
        get_job,
        events::events,
        retrieve,
        query,
        list_traces,
        get_trace,
        trace_provenance,
        remap_spans,
        feedback,
        claim_feedback,
        source_signal,
        gaps,
        projection,
        projection_meta,
        list_chunks,
        frontier,
        settings,
        system,
        help::help,
        local_servers,
        verify::verify,
        certify::items,
        certify::save_labels,
        review::judge_claim,
        review::trace_claims,
        evidence::changed,
        evidence::lineage,
        review::review_next,
        review::review_label,
        review::get_review_settings,
        review::put_review_settings,
        learn::learn_status,
        learn::learn_artefacts,
        share::share_claims,
        share::share_preview,
        share::share_consent,
        share::share_withdraw,
        sources::list_sources,
        sources::create_source,
        sources::estimate_source,
        sources::get_source,
        sources::delete_source,
        sources::erase_removed_text,
        sources::list_source_files,
        sources::sync_source,
        projects::list_projects,
        projects::create_project,
        projects::get_project,
        projects::update_project,
        projects::delete_project,
        projects::get_project_folder,
        projects::set_project_folder,
        projects::clear_project_folder,
        projects::list_deleted_projects,
        projects::preview_erase,
        projects::erase_project,
        projects::undo_ranking,
        projects::list_project_collections,
        projects::create_project_collection,
        projects::link_collection,
        projects::unlink_collection,
        projects::unlink_hidden_collections,
        repositories::list_repositories,
        repositories::add_repository,
        repositories::get_repository,
        repositories::remove_repository,
        repositories::confirm_command,
        repositories::withdraw_command,
        task_copies::list_task_copies,
        task_copies::remove_task_copy,
        task_review::task_changes,
        task_review::task_file_changes,
        task_review::refuse_task_change,
        task_review::commit_task_changes,
        task_review::push_task_changes,
        project_file::export_project,
        project_file::import_project,
        conversations::list_conversations,
        conversations::create_conversation,
        conversations::get_conversation,
        conversations::update_conversation,
        conversations::delete_conversation,
        conversations::list_messages,
        actions::list_actions,
        agent_tasks::get_agent_settings,
        agent_tasks::put_agent_settings,
        agent_tasks::agent_offer,
        agent_tasks::start_agent_task,
        agent_tasks::list_agent_tasks,
        agent_tasks::get_agent_task,
        agent_tasks::stop_agent_task,
        actions::answer_action,
        actions::undo_action,
        schedules::list_schedules,
        schedules::add_schedule,
        schedules::enable_schedule,
        schedules::disable_schedule,
        schedules::delete_schedule,
        outputs::list_outputs,
        outputs::get_output,
        outputs::delete_output,
        outputs::list_versions,
        outputs::add_version,
        outputs::get_version,
        outputs::restore_version,
        outputs::compare_versions,
        outputs::export_output,
        outputs::create_output,
        outputs::preview_version,
        output_lineage::output_lineage,
        search::search,
        facts::list_facts,
        facts::create_fact,
        facts::correct_fact,
        facts::confirm_fact,
        facts::replace_fact,
        facts::verify_fact,
        facts::fact_history,
        facts::forget_fact,
        facts::export_facts,
        facts::import_facts,
        starters::list_starters,
        starters::run_starter,
        starters::revise_output
    ),
    components(schemas(
        lumen_core::events::QueryEvent,
        sources::FileState,
        lumen_core::events::AppEvent,
        lumen_verify::Request,
        lumen_verify::format::PassageInput,
        lumen_verify::format::Passage,
        lumen_verify::format::Citation,
        lumen_verify::format::Options,
        lumen_verify::Report,
        lumen_verify::format::VerifierInfo,
        lumen_verify::format::CertificateInfo,
        lumen_verify::format::MonitorInfo,
        lumen_certify::Item,
        lumen_certify::Label,
        lumen_certify::Labels,
        certify::Assignment,
        review::ClaimRef,
        review::ReviewLabel,
        review::Stance,
        review::JudgementReason,
        review::ReviewSpan,
        review::InlineJudgementBody,
        review::InlineJudgementResult,
        review::ReviewLabelBody,
        review::ReviewLabelled,
        review::ReviewSettingsBody,
        crate::review::ReviewSource,
        crate::review::ReviewItem,
        crate::review::ReviewProgress,
        crate::review::ReviewNext,
        crate::review::ReviewSettings,
        learn::LearnArtefacts,
        share::ShareState,
        share::ShareItem,
        share::ShareLicence,
        share::ShareList,
        share::SharePreviewBody,
        share::ShareConsentBody,
        lumen_store::LearnStatus,
        lumen_store::ScopeStatus,
        lumen_store::DisplayStatus,
        lumen_store::ReliabilityBin,
        routes::ClaimRow,
        routes::Calibrated,
        routes::CalibratedState,
        lumen_store::Interval,
        lumen_store::StoredArtefact,
        lumen_store::LearnEvent,
        lumen_store::EvidenceShown,
        lumen_verify::format::SentenceReport,
        lumen_verify::format::EvidenceReport,
        lumen_verify::VerdictName,
        lumen_verify::Reason,
        lumen_verify::format::Summary,
        lumen_core::events::ClaimCheck,
        lumen_core::events::EvidenceSpan,
        lumen_core::events::StageTimings,
        lumen_core::types::Hit,
        lumen_core::types::Chunk,
        lumen_core::types::Verdict,
        lumen_core::types::Collection,
        lumen_core::types::IndexInfo,
        lumen_core::types::Document,
        lumen_core::temporal::Validity,
        lumen_core::remap::Remap,
        crate::organise::Disagreement,
        crate::organise::Order,
        crate::organise::Statement,
        crate::organise::Topic,
        routes::RemapBody,
        routes::RemapMethod,
        routes::RemapResult,
        routes::ReanchorReport,
        lumen_core::types::DocumentRevision,
        lumen_core::pack::Source,
        lumen_core::abstain::Signals,
        lumen_core::abstain::AbstainReason,
        lumen_core::abstain::Calibration,
        lumen_core::abstain::CurvePoint,
        lumen_core::abstain::RiskContract,
        lumen_core::span::Span,
        error::Problem,
        lumen_store::TraceRecord,
        lumen_store::TraceSummary,
        lumen_store::Job,
        lumen_store::Cluster,
        lumen_store::EvalSet,
        lumen_store::EvalCase,
        lumen_store::Experiment,
        lumen_store::RunResult,
        lumen_store::ApiKey,
        lumen_store::AuditEvent,
        crate::gaps::GapReport,
        DocumentDetail,
        Passage,
        ProjectionMeta,
        FrontierPoint,
        Settings,
        SystemInfo,
        crate::discover::LocalServer,
        actions::ActionView,
        agent_tasks::AgentSettings,
        agent_tasks::AgentLimits,
        agent_tasks::WantedLimits,
        agent_tasks::AgentAction,
        agent_tasks::AgentOffer,
        agent_tasks::StartAgentTask,
        agent_tasks::AgentTaskView,
        agent_tasks::AgentWaiting,
        actions::QuestionView,
        actions::AnswerChoice,
        actions::WhyAsked,
        actions::AnswerAction,
        actions::UndoAction,
        schedules::RepeatChoice,
        schedules::AddSchedule,
        schedules::ScheduleView,
        actions::UndoOutcome,
        skills::SkillsView,
        skills::SkillStanding,
        skills::SkillView,
        skills::RefusedSkill,
        skills::SkillFile,
        skills::ApproveSkill,
        outputs::ExportFormat,
        HardwareInfo,
        ProfileInfo,
        RuntimeInfo,
        QualityInfo,
        help::HelpInfo,
        help::DiskPart,
        help::HelpCheck,
        help::CrashReport
    ))
)]
pub struct ApiDoc;

pub fn openapi_json() -> String {
    ApiDoc::openapi().to_pretty_json().unwrap_or_default()
}

async fn openapi() -> Json<Value> {
    Json(serde_json::from_str(&openapi_json()).unwrap_or_default())
}

async fn mcp_http(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let audit = guard::AuditDetail(crate::mcp::called_tools(&body));
    let Some(response) = crate::mcp::respond(&e, &caller, body).await else {
        return axum::http::StatusCode::ACCEPTED.into_response();
    };
    (Extension(audit), Json(response)).into_response()
}

pub fn router(engine: Arc<Engine>) -> Router {
    let guard_state = Arc::new(GuardState {
        engine: engine.clone(),
        limiter: RateLimiter::new(engine.config.rate_per_minute),
    });
    let api = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/openapi.json", get(openapi))
        .route("/mcp", post(mcp_http))
        .route(
            "/v1/collections",
            get(list_collections).post(create_collection),
        )
        .route(
            "/v1/collections/{id}",
            get(get_collection)
                .patch(update_collection)
                .delete(delete_collection),
        )
        .route(
            "/v1/collections/{id}/erase-removed",
            post(sources::erase_removed_text),
        )
        .route("/v1/collections/{id}/organise", get(organise))
        .route("/v1/collections/{id}/indexes", get(list_indexes))
        .route("/v1/collections/{id}/documents", get(list_documents))
        .route("/v1/collections/{id}/ingest", post(ingest))
        .route(
            "/v1/collections/{id}/upload",
            post(upload).layer(DefaultBodyLimit::max(UPLOAD_LIMIT_BYTES)),
        )
        .route("/v1/collections/{id}/gaps", get(gaps))
        .route("/v1/documents/{id}", get(get_document))
        .route("/v1/documents/{id}/source", get(get_source))
        .route("/v1/documents/{id}/revisions", get(list_revisions))
        .route("/v1/jobs", get(list_jobs))
        .route("/v1/jobs/{id}", get(get_job))
        .route("/v1/events", get(events::events))
        .route("/v1/retrieve", post(retrieve))
        .route("/v1/query", post(query))
        .route("/v1/search", get(search::search))
        .route("/v1/traces", get(list_traces))
        .route("/v1/traces/{id}", get(get_trace))
        .route("/v1/traces/{id}/provenance", get(trace_provenance))
        .route("/v1/traces/{id}/promote", post(promote))
        .route("/v1/feedback", post(feedback))
        .route("/v1/feedback/claims", post(claim_feedback))
        .route("/v1/feedback/signals", post(source_signal))
        .route("/v1/claims/{id}/judgements", post(review::judge_claim))
        .route("/v1/traces/{id}/claims", get(review::trace_claims))
        .route("/v1/answers/changed", get(evidence::changed))
        .route("/v1/answers/{id}/lineage", get(evidence::lineage))
        .route("/v1/review/next", get(review::review_next))
        .route("/v1/review/{item}/label", post(review::review_label))
        .route(
            "/v1/review/settings",
            get(review::get_review_settings).put(review::put_review_settings),
        )
        .route("/v1/share/claims", get(share::share_claims))
        .route("/v1/claims/{id}/share", post(share::share_preview))
        .route(
            "/v1/claims/{id}/consent",
            axum::routing::put(share::share_consent).delete(share::share_withdraw),
        )
        .route(
            "/v1/sources",
            get(sources::list_sources).post(sources::create_source),
        )
        .route("/v1/sources/estimate", post(sources::estimate_source))
        .route(
            "/v1/sources/{id}",
            get(sources::get_source).delete(sources::delete_source),
        )
        .route("/v1/sources/{id}/files", get(sources::list_source_files))
        .route("/v1/sources/{id}/sync", post(sources::sync_source))
        .route(
            "/v1/projects",
            get(projects::list_projects).post(projects::create_project),
        )
        .route(
            "/v1/projects/import",
            post(project_file::import_project)
                .layer(DefaultBodyLimit::max(lumen_store::MAX_PROJECT_FILE_BYTES)),
        )
        .route(
            "/v1/projects/{id}/export",
            get(project_file::export_project),
        )
        .route(
            "/v1/projects/{id}",
            get(projects::get_project)
                .patch(projects::update_project)
                .delete(projects::delete_project),
        )
        .route("/v1/deleted-projects", get(projects::list_deleted_projects))
        .route(
            "/v1/projects/{id}/erase-preview",
            get(projects::preview_erase),
        )
        .route("/v1/projects/{id}/erase", post(projects::erase_project))
        .route(
            "/v1/projects/{id}/ranking/undo",
            post(projects::undo_ranking),
        )
        .route(
            "/v1/projects/{id}/folder",
            get(projects::get_project_folder)
                .put(projects::set_project_folder)
                .delete(projects::clear_project_folder),
        )
        .route(
            "/v1/projects/{id}/collections",
            get(projects::list_project_collections).post(projects::create_project_collection),
        )
        .route(
            "/v1/projects/{id}/collections/{collection}",
            axum::routing::put(projects::link_collection).delete(projects::unlink_collection),
        )
        .route(
            "/v1/projects/{id}/hidden-collections",
            axum::routing::delete(projects::unlink_hidden_collections),
        )
        .route(
            "/v1/projects/{id}/repositories",
            get(repositories::list_repositories).post(repositories::add_repository),
        )
        .route(
            "/v1/projects/{id}/task-copies",
            get(task_copies::list_task_copies),
        )
        .route(
            "/v1/projects/{id}/task-copies/{task}",
            axum::routing::delete(task_copies::remove_task_copy),
        )
        .route(
            "/v1/repositories/{id}",
            get(repositories::get_repository).delete(repositories::remove_repository),
        )
        .route(
            "/v1/repositories/{id}/commands",
            post(repositories::confirm_command),
        )
        .route(
            "/v1/repositories/{id}/commands/{command}",
            axum::routing::delete(repositories::withdraw_command),
        )
        .route(
            "/v1/conversations",
            get(conversations::list_conversations).post(conversations::create_conversation),
        )
        .route(
            "/v1/conversations/{id}",
            get(conversations::get_conversation)
                .patch(conversations::update_conversation)
                .delete(conversations::delete_conversation),
        )
        .route(
            "/v1/conversations/{id}/messages",
            get(conversations::list_messages),
        )
        .route(
            "/v1/agent/settings",
            get(agent_tasks::get_agent_settings).put(agent_tasks::put_agent_settings),
        )
        .route(
            "/v1/conversations/{id}/agent-offer",
            get(agent_tasks::agent_offer),
        )
        .route(
            "/v1/conversations/{id}/agent-tasks",
            get(agent_tasks::list_agent_tasks).post(agent_tasks::start_agent_task),
        )
        .route("/v1/agent-tasks/{id}", get(agent_tasks::get_agent_task))
        .route(
            "/v1/agent-tasks/{id}/stop",
            post(agent_tasks::stop_agent_task),
        )
        .route(
            "/v1/agent-tasks/{id}/changes",
            get(task_review::task_changes),
        )
        .route(
            "/v1/agent-tasks/{id}/changes/file",
            get(task_review::task_file_changes),
        )
        .route(
            "/v1/agent-tasks/{id}/changes/refuse",
            post(task_review::refuse_task_change),
        )
        .route(
            "/v1/agent-tasks/{id}/commit",
            post(task_review::commit_task_changes),
        )
        .route(
            "/v1/agent-tasks/{id}/push",
            post(task_review::push_task_changes),
        )
        .route("/v1/skills", get(skills::list_skills))
        .route("/v1/skills/{name}/file", get(skills::skill_file))
        .route(
            "/v1/skills/{name}/approval",
            axum::routing::put(skills::approve_skill).delete(skills::forget_skill),
        )
        .route("/v1/actions", get(actions::list_actions))
        .route("/v1/actions/{id}/answer", post(actions::answer_action))
        .route("/v1/actions/{id}/undo", post(actions::undo_action))
        .route(
            "/v1/projects/{id}/schedules",
            get(schedules::list_schedules).post(schedules::add_schedule),
        )
        .route(
            "/v1/schedules/{id}",
            axum::routing::delete(schedules::delete_schedule),
        )
        .route(
            "/v1/schedules/{id}/enable",
            post(schedules::enable_schedule),
        )
        .route(
            "/v1/schedules/{id}/disable",
            post(schedules::disable_schedule),
        )
        .route(
            "/v1/outputs",
            get(outputs::list_outputs).post(outputs::create_output),
        )
        .route("/v1/outputs/{id}/preview", post(outputs::preview_version))
        .route(
            "/v1/outputs/{id}",
            get(outputs::get_output).delete(outputs::delete_output),
        )
        .route(
            "/v1/outputs/{id}/versions",
            get(outputs::list_versions).post(outputs::add_version),
        )
        .route(
            "/v1/outputs/{id}/versions/{version}",
            get(outputs::get_version),
        )
        .route(
            "/v1/outputs/{id}/versions/{version}/restore",
            post(outputs::restore_version),
        )
        .route("/v1/outputs/{id}/compare", get(outputs::compare_versions))
        .route(
            "/v1/outputs/{id}/lineage",
            get(output_lineage::output_lineage),
        )
        .route("/v1/outputs/{id}/export", get(outputs::export_output))
        .route("/v1/facts", get(facts::list_facts).post(facts::create_fact))
        .route("/v1/facts/export", get(facts::export_facts))
        .route("/v1/facts/import", post(facts::import_facts))
        .route(
            "/v1/facts/{id}",
            axum::routing::patch(facts::correct_fact).delete(facts::forget_fact),
        )
        .route("/v1/facts/{id}/confirm", post(facts::confirm_fact))
        .route("/v1/facts/{id}/replace", post(facts::replace_fact))
        .route("/v1/facts/{id}/verify", post(facts::verify_fact))
        .route("/v1/facts/{id}/history", get(facts::fact_history))
        .route("/v1/outputs/{id}/revise", post(starters::revise_output))
        .route("/v1/starters", get(starters::list_starters))
        .route("/v1/starters/{id}/run", post(starters::run_starter))
        .route("/v1/learn", get(learn::learn_status))
        .route("/v1/learn/artefacts", get(learn::learn_artefacts))
        .route(
            "/v1/indexes/{id}/projection",
            get(projection).put(put_projection),
        )
        .route("/v1/indexes/{id}/projection/meta", get(projection_meta))
        .route("/v1/indexes/{id}/chunks", get(list_chunks))
        .route("/v1/indexes/{id}/vectors", get(export_vectors))
        .route("/v1/indexes/{id}/embed", post(embed))
        .route("/v1/eval-sets", get(list_eval_sets).post(create_eval_set))
        .route(
            "/v1/eval-sets/{id}/cases",
            get(list_eval_cases).put(put_eval_cases),
        )
        .route("/v1/eval-sets/{id}/reanchor", post(reanchor_set))
        .route("/v1/remap", post(remap_spans))
        .route("/v1/verify", post(verify::verify))
        .route("/v1/certify/items", get(certify::items))
        .route(
            "/v1/certify/labels/{reviewer}",
            axum::routing::put(certify::save_labels),
        )
        .route("/v1/eval-cases/{id}", axum::routing::patch(patch_eval_case))
        .route("/v1/experiments", get(list_experiments).put(put_experiment))
        .route("/v1/experiments/{id}", get(get_experiment))
        .route("/v1/experiments/{id}/frontier", get(frontier))
        .route("/v1/calibration", get(get_calibration).put(put_calibration))
        .route("/v1/settings", get(settings))
        .route("/v1/system", get(system))
        .route("/v1/help", get(help::help))
        .route("/v1/local-servers", get(local_servers))
        .route("/v1/keys", get(list_keys).post(create_key))
        .route("/v1/audit", get(list_audit))
        .route("/v1/keys/{id}", axum::routing::delete(revoke_key))
        .route(
            "/v1/background",
            get(background::background_work).put(background::set_background_work),
        )
        .route("/v1/backup", get(backup::backup_status))
        .route("/v1/backup/export", post(backup::export_everything))
        .route("/v1/backup/old-copies", delete(backup::delete_old_copies))
        .route(
            "/v1/backup/restore",
            post(backup::prepare_restore).delete(backup::cancel_restore),
        )
        .route(
            "/v1/connections",
            get(connections::list_connections).post(connections::add_connection),
        )
        .route(
            "/v1/connections/{id}",
            axum::routing::patch(connections::change_connection)
                .delete(connections::remove_connection),
        )
        .route(
            "/v1/connections/{id}/test",
            post(connections::test_connection),
        )
        .route("/v1/projects/{id}/models", get(connections::project_models))
        .route(
            "/v1/projects/{id}/connections",
            get(connections::project_connections),
        )
        .route(
            "/v1/tool-servers",
            get(tools::list_tool_servers).post(tools::add_tool_server),
        )
        .route(
            "/v1/tool-servers/{id}",
            axum::routing::patch(tools::change_tool_server).delete(tools::remove_tool_server),
        )
        .route(
            "/v1/tool-servers/{id}/key",
            axum::routing::put(tools::replace_tool_key),
        )
        .route("/v1/tool-servers/{id}/look", post(tools::look_at_tools))
        .route(
            "/v1/tool-servers/{id}/sign-in",
            get(tools::tool_sign_in).post(tools::begin_tool_sign_in),
        )
        .route(
            "/v1/tool-servers/{id}/tools/{tool}",
            axum::routing::put(tools::approve_tool).delete(tools::withdraw_tool),
        )
        .route(
            "/v1/projects/{id}/tool-servers",
            get(tools::project_tool_servers),
        )
        .route(
            "/v1/projects/{id}/tool-servers/{server}",
            axum::routing::put(tools::add_project_tool_server)
                .delete(tools::remove_project_tool_server),
        )
        .route("/v1/usage", get(usage::usage))
        .route("/v1/usage/summary", get(usage::usage_summary))
        .route(
            "/v1/connections/{id}/limits/{period}",
            axum::routing::put(usage::set_limit).delete(usage::remove_limit),
        )
        .route("/v1/prompts", get(list_prompts))
        .route("/v1/pipelines", get(list_pipelines))
        .route("/v1/models", get(openai::models))
        .route("/v1/chat/completions", post(openai::chat))
        .route("/v1/{*rest}", any(unknown_route))
        .with_state(engine.clone())
        .layer(axum::middleware::map_response(
            error::problem_for_rejections,
        ))
        .layer(axum::middleware::from_fn_with_state(
            guard_state,
            guard::guard,
        ))
        .layer(DefaultBodyLimit::max(BODY_LIMIT_BYTES))
        .layer(axum::middleware::from_fn_with_state(engine.clone(), touch));
    match &engine.config.web_dir {
        Some(dir) => {
            let index = dir.join("index.html");
            api.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
        }
        None => api,
    }
}

pub fn wakes(method: &Method, path: &str) -> bool {
    !matches!(
        path,
        "/health" | "/metrics" | "/v1/learn" | "/v1/events" | "/v1/jobs"
    ) && !(method == Method::GET && is_polled_read(path))
}

fn is_polled_read(path: &str) -> bool {
    matches!(path, "/v1/actions" | "/v1/sources")
        || path.starts_with("/v1/traces/") && path.ends_with("/claims")
        || path.starts_with("/v1/conversations/") && path.ends_with("/agent-tasks")
}

async fn touch(
    State(engine): State<Arc<Engine>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if wakes(request.method(), request.uri().path()) {
        engine
            .last_request
            .store(lumen_core::now_ms(), std::sync::atomic::Ordering::Relaxed);
    }
    next.run(request).await
}

async fn unknown_route(uri: Uri) -> ApiError {
    ApiError::not_found(format!("no API route {}", uri.path()))
}

pub async fn serve(
    engine: Arc<Engine>,
    listener: tokio::net::TcpListener,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let addr = listener.local_addr()?;
    let sys = lumen_models::system();
    let hw = &sys.hardware;
    tracing::info!(
        profile = sys.profile.name(),
        source = sys.source.name(),
        ram_mb = ?hw.total_ram_mb,
        available_mb = ?hw.available_ram_mb,
        physical_cores = hw.physical_cores,
        logical_cores = hw.logical_cores,
        providers = ?hw.execution_providers,
        overrides = ?sys.overrides,
        "hardware profile"
    );
    tracing::info!(
        %addr,
        web = ?engine.config.web_dir,
        cpu = ?lumen_models::cpu_budget(),
        ort_pool = ?lumen_models::ort_pool(),
        embed_batch = sys.settings.embed_batch,
        latency_budget_ms = engine.config.latency_budget_ms,
        "lumen listening"
    );
    if let Err(error) = engine.continue_reading() {
        tracing::warn!(%error, "folders that were being read are not continued");
    }
    if engine.config.consolidation.nightly {
        crate::consolidate::spawn(engine.clone());
    }
    crate::shadow::spawn(engine.clone());
    tokio::task::spawn_blocking(lumen_process::stop_leftovers);
    crate::schedule::spawn(engine.clone());
    crate::capture::link_older_answers(engine.store.clone());
    crate::connections::spawn(engine.clone());
    warm_checker(engine.clone());
    evidence::watch(engine.clone());
    if let Some(dir) = crate::backup::folder() {
        crate::backup::spawn(engine.clone(), dir);
    }
    let mut works: Vec<Arc<dyn Work>> = vec![Arc::new(crate::watch::Folders::default())];
    recheck::start(&engine, &mut works);
    let background = spawn(engine.clone(), works, Arc::new(ThisMachine));
    crate::watch::spawn(engine.clone());
    let served = serve_until(engine.clone(), listener, async move {
        tokio::select! {
            () = shutdown_signal() => {}
            () = stop => {}
        }
        engine.background.stop();
    })
    .await;
    background.stop().await;
    served
}

fn warm_checker(engine: Arc<Engine>) {
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        if let Err(reason) = runtime.block_on(engine.warm_checker()) {
            tracing::info!(%reason, "the checking model is not loaded ahead of the first answer");
        }
    });
}

pub async fn serve_until(
    engine: Arc<Engine>,
    listener: tokio::net::TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let app = router(engine.clone()).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.await;
            engine.events.close();
        })
        .await
}

pub(crate) async fn shutdown_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
    tracing::info!("shutting down");
}
