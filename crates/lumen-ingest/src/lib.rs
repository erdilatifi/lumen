pub mod chunk;
mod code;
mod docx;
pub mod folder;
mod headings;
mod html;
pub mod load;
pub mod net;
mod pdf;
pub mod symbols;
#[cfg(test)]
mod untrusted;

pub use chunk::build_chunker;
pub use docx::read_docx;
pub use load::{IngestSource, Loaded, is_clone_of, load, supported, sweep_clones, uploaded};
