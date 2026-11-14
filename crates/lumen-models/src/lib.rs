mod batcher;
mod download;
mod hash;
mod lexical;
#[cfg(feature = "onnx")]
mod onnx;
mod registry;

pub use batcher::EmbedBatcher;
pub use download::models_dir;
pub use hash::HashEmbedder;
pub use lexical::{LexicalReranker, LexicalVerifier};
pub use registry::{ModelKind, SPECS, Spec, load_embedder, load_reranker, load_verifier, spec};
