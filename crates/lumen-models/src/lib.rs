mod backend;
mod batcher;
mod cpu;
mod download;
mod guard;
mod hardware;
mod hash;
mod judge;
mod lexical;
#[cfg(feature = "onnx")]
mod onnx;
mod profile;
mod registry;
mod tagger;
mod tier;
mod wait;

pub use backend::{BackendRecord, Input, Output, RECORD, WeightsError, backend_dir};
pub use batcher::{EmbedBatcher, Queued};
pub use cpu::{CpuBudget, OrtPool, cpu_budget, ort_pool};
pub use download::models_dir;
pub use guard::{ModelsError, admit_verifier, fits, need_mb};
pub use hardware::{Hardware, awake_ms, free_ram_mb, input_idle_ms, on_battery};
pub use hash::HashEmbedder;
pub use judge::{JudgeRecord, LlmJudge};
pub use lexical::{LexicalReranker, LexicalVerifier};
pub use profile::{
    Layers, OVERRIDES, Profile, ProfileSettings, ProfileSource, System, init_system, resolve,
    system,
};
pub use registry::{
    DEFAULT_READER, ModelKind, SPECS, Spec, load_embedder, load_reader, load_reranker, load_tagger,
    load_verifier, open_verifier, pull, sha256_file, spec, verifier_weights, weights_sha256,
};
pub use tagger::Tagger;
pub use tier::{
    Accelerator, AcceleratorKind, AcceleratorSource, BaseId, LearnEnvelope, LicenceStatus, Mode,
    Precision, effective_class,
};
pub use wait::{add_lock_wait_ms, take_lock_wait_ms};
