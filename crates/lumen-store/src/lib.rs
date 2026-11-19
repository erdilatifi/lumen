mod keyword;
mod meta;
mod qdrant;
mod records;
mod vector;

pub use keyword::KeywordIndex;
pub use meta::{DocumentChange, Replay, Store, normalize_groups};
pub use qdrant::{QdrantIndex, QdrantParams};
pub use records::*;
pub use vector::{CodeBits, FlatIndex, Rescored, Scored, VectorIndex, Vectors};

pub fn new_id() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}
