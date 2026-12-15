mod claim_feedback;
mod keyword;
mod learning;
mod meta;
mod qdrant;
mod records;
mod sampling;
mod vector;

pub use claim_feedback::{APP_CONFIRM, APP_DISPUTE, ClaimRef, ClaimVerdict};
pub use keyword::KeywordIndex;
pub use learning::*;
pub use meta::{DocumentChange, Replay, Store, normalize_groups};
pub use qdrant::{QdrantIndex, QdrantParams};
pub use records::*;
pub use sampling::{Draw, Priority, Sampling, drawn};
pub use vector::{CodeBits, FlatIndex, Rescored, Scored, VectorIndex, Vectors};

pub fn new_id() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}
