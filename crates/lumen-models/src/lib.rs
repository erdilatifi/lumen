mod batcher;
mod cpu;
mod download;
mod hash;
mod lexical;
#[cfg(feature = "onnx")]
mod onnx;
mod registry;
mod wait;

pub use batcher::{EmbedBatcher, Queued};
pub use cpu::{CpuBudget, OrtPool, cpu_budget, ort_pool};
pub use download::models_dir;
pub use hash::HashEmbedder;
pub use lexical::{LexicalReranker, LexicalVerifier};
pub use registry::{
    DEFAULT_READER, ModelKind, SPECS, Spec, load_embedder, load_reader, load_reranker,
    load_verifier, pull, spec,
};
pub use wait::{add_lock_wait_ms, take_lock_wait_ms};
