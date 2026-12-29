use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use lumen_core::{Error, Result};
use regex::Regex;
use std::sync::LazyLock;
use tantivy::collector::{Count, TopDocs};
use tantivy::fieldnorm::FieldNormReader;
use tantivy::query::{Bm25Weight, BooleanQuery, Occur, Query, TermQuery, TermSetQuery};
use tantivy::schema::{
    Field, INDEXED, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions,
    Value,
};
use tantivy::tokenizer::{TextAnalyzer, Token, TokenStream, Tokenizer};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term, doc};

static IDENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+").expect("ident regex"));
static CAMEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Z]+[a-z0-9]*|[a-z0-9]+").expect("camel regex"));

#[derive(Clone, Default)]
pub struct CodeTokenizer;

pub struct CodeTokenStream {
    tokens: Vec<Token>,
    index: usize,
}

pub fn code_tokens(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for m in IDENT.find_iter(text) {
        let word = m.as_str();
        out.push((m.start(), m.end(), word.to_lowercase()));
        let parts: Vec<_> = word
            .split('_')
            .filter(|p| !p.is_empty())
            .flat_map(|p| {
                CAMEL
                    .find_iter(p)
                    .map(|c| c.as_str().to_lowercase())
                    .collect::<Vec<_>>()
            })
            .collect();
        if parts.len() > 1 {
            for part in parts {
                out.push((m.start(), m.end(), part));
            }
        }
    }
    out
}

fn query_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = code_tokens(query).into_iter().map(|(_, _, t)| t).collect();
    terms.sort();
    terms.dedup();
    terms
}

impl Tokenizer for CodeTokenizer {
    type TokenStream<'a> = CodeTokenStream;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> CodeTokenStream {
        let tokens = code_tokens(text)
            .into_iter()
            .enumerate()
            .map(|(position, (from, to, text))| Token {
                offset_from: from,
                offset_to: to,
                position,
                text,
                position_length: 1,
            })
            .collect();
        CodeTokenStream { tokens, index: 0 }
    }
}

impl TokenStream for CodeTokenStream {
    fn advance(&mut self) -> bool {
        self.index += 1;
        self.index <= self.tokens.len()
    }

    fn token(&self) -> &Token {
        &self.tokens[self.index - 1]
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokens[self.index - 1]
    }
}

pub struct KeywordIndex {
    index: Index,
    reader: IndexReader,
    writer: Mutex<Option<IndexWriter>>,
    seen: AtomicU64,
    pk: Field,
    document: Field,
    text: Field,
}

fn err(e: impl std::fmt::Display) -> Error {
    Error::Storage(format!("tantivy: {e}"))
}

const WRITER_HEAP: usize = 32 * 1024 * 1024;

impl KeywordIndex {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let mut builder = Schema::builder();
        let pk = builder.add_u64_field("pk", INDEXED | STORED);
        let document = builder.add_text_field("document", STRING);
        let indexing = TextFieldIndexing::default()
            .set_tokenizer("code")
            .set_index_option(IndexRecordOption::WithFreqsAndPositions);
        let text = builder.add_text_field(
            "text",
            TextOptions::default().set_indexing_options(indexing),
        );
        let schema = builder.build();
        let unreadable = |e: tantivy::TantivyError| {
            Error::Storage(format!(
                "cannot read the files in {} (tantivy: {e})",
                dir.display()
            ))
        };
        let index = match Index::open_in_dir(dir) {
            Ok(index) => index,
            Err(_) => match Index::create_in_dir(dir, schema) {
                Ok(index) => index,
                Err(created) => Index::open_in_dir(dir).map_err(|opened| {
                    Some(unreadable(created))
                        .filter(Error::is_full_disk)
                        .unwrap_or_else(|| unreadable(opened))
                })?,
            },
        };
        index
            .tokenizers()
            .register("code", TextAnalyzer::builder(CodeTokenizer).build());
        let seen = AtomicU64::new(index.load_metas().map_err(unreadable)?.opstamp);
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(unreadable)?;
        Ok(Self {
            index,
            reader,
            writer: Mutex::new(None),
            seen,
            pk,
            document,
            text,
        })
    }

    fn with_writer<T>(&self, f: impl FnOnce(&mut IndexWriter) -> Result<T>) -> Result<T> {
        let mut guard = self.writer.lock().map_err(err)?;
        if guard.is_none() {
            *guard = Some(
                self.index
                    .writer_with_num_threads(1, WRITER_HEAP)
                    .map_err(err)?,
            );
        }
        f(guard.as_mut().ok_or_else(|| err("writer unavailable"))?)
    }

    pub fn replace_document(&self, document_id: &str, chunks: &[(u64, String)]) -> Result<()> {
        self.with_writer(|w| {
            w.delete_term(Term::from_field_text(self.document, document_id));
            for (pk, text) in chunks {
                w.add_document(
                    doc!(self.pk => *pk, self.document => document_id, self.text => text.as_str()),
                )
                .map_err(err)?;
            }
            Ok(())
        })
    }

    pub fn commit(&self) -> Result<()> {
        let mut guard = self.writer.lock().map_err(err)?;
        if let Some(mut writer) = guard.take() {
            writer.commit().map_err(err)?;
            writer.wait_merging_threads().map_err(err)?;
        }
        self.reader.reload().map_err(err)
    }

    pub fn compact(&self) -> Result<bool> {
        self.commit()?;
        self.with_writer(|w| {
            let segments = self.index.searchable_segment_ids().map_err(err)?;
            if !segments.is_empty() {
                w.merge(&segments).wait().map_err(err)?;
            }
            Ok(())
        })?;
        self.commit()?;
        let collected = self.with_writer(|w| w.garbage_collect_files().wait().map_err(err))?;
        self.release();
        Ok(collected.failed_to_delete_files.is_empty())
    }

    pub fn release(&self) {
        if let Ok(mut guard) = self.writer.lock() {
            guard.take();
        }
    }

    fn refresh(&self) -> Result<()> {
        let opstamp = self.index.load_metas().map_err(err)?.opstamp;
        if self.seen.load(Ordering::Acquire) != opstamp {
            self.reader.reload().map_err(err)?;
            self.seen.store(opstamp, Ordering::Release);
        }
        Ok(())
    }

    pub fn search(&self, query: &str, k: usize) -> Result<Vec<(u64, f32)>> {
        self.refresh()?;
        let terms = query_terms(query);
        if terms.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        let clauses: Vec<(Occur, Box<dyn Query>)> = terms
            .iter()
            .map(|t| {
                let q: Box<dyn Query> = Box::new(TermQuery::new(
                    Term::from_field_text(self.text, t),
                    IndexRecordOption::WithFreqs,
                ));
                (Occur::Should, q)
            })
            .collect();
        let searcher = self.reader.searcher();
        let top = searcher
            .search(
                &BooleanQuery::new(clauses),
                &TopDocs::with_limit(k).order_by_score(),
            )
            .map_err(err)?;
        let mut out = Vec::with_capacity(top.len());
        for (score, address) in top {
            let doc: TantivyDocument = searcher.doc(address).map_err(err)?;
            if let Some(pk) = doc.get_first(self.pk).and_then(|v| v.as_u64()) {
                out.push((pk, score));
            }
        }
        Ok(out)
    }

    pub fn score_texts(&self, query: &str, texts: &[&str]) -> Result<Vec<f32>> {
        let terms = query_terms(query);
        self.refresh()?;
        let searcher = self.reader.searcher();
        if terms.is_empty() || searcher.num_docs() == 0 {
            return Ok(vec![0.0; texts.len()]);
        }
        let weights = terms
            .iter()
            .map(|t| {
                let term = Term::from_field_text(self.text, t);
                Bm25Weight::for_terms(&searcher, &[term]).map_err(err)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(texts
            .iter()
            .map(|text| {
                let tokens: Vec<String> = code_tokens(text).into_iter().map(|t| t.2).collect();
                let norm = FieldNormReader::fieldnorm_to_id(tokens.len() as u32);
                terms
                    .iter()
                    .zip(&weights)
                    .map(|(term, weight)| {
                        let tf = tokens.iter().filter(|t| *t == term).count() as u32;
                        if tf == 0 { 0.0 } else { weight.score(norm, tf) }
                    })
                    .sum()
            })
            .collect())
    }

    pub fn has_chunk(&self, pk: u64) -> Result<bool> {
        self.has_any_chunk(&[pk])
    }

    pub fn has_any_chunk(&self, pks: &[u64]) -> Result<bool> {
        self.refresh()?;
        let terms = pks.iter().map(|pk| Term::from_field_u64(self.pk, *pk));
        self.reader
            .searcher()
            .search(&TermSetQuery::new(terms), &Count)
            .map(|n| n > 0)
            .map_err(err)
    }

    pub fn len(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    pub fn is_empty(&self) -> bool {
        self.refresh().is_ok() && self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_index_names_its_folder_and_is_left_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        KeywordIndex::open(dir.path()).unwrap();
        let meta = dir.path().join("meta.json");
        std::fs::write(&meta, b"damaged").unwrap();
        let error = KeywordIndex::open(dir.path()).err().unwrap().to_string();
        let folder = format!("cannot read the files in {}", dir.path().display());
        assert!(error.contains(&folder), "{error}");
        assert_eq!(std::fs::read(&meta).unwrap(), b"damaged");
    }

    #[test]
    fn compacting_leaves_no_word_of_a_replaced_document() {
        let dir = tempfile::tempdir().unwrap();
        let index = KeywordIndex::open(dir.path()).unwrap();
        index
            .replace_document("kept", &[(1, "heron".into())])
            .unwrap();
        index
            .replace_document("gone", &[(2, "zanzibarquokka".into())])
            .unwrap();
        index.commit().unwrap();
        index.replace_document("gone", &[]).unwrap();

        assert!(index.compact().unwrap());

        let live: Vec<String> = index
            .index
            .searchable_segment_ids()
            .unwrap()
            .iter()
            .map(|id| id.uuid_string())
            .collect();
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let stem = name.split('.').next().unwrap();
            assert!(
                stem.len() != 32 || live.iter().any(|id| id == stem),
                "{name}"
            );
            let bytes = std::fs::read(dir.path().join(&name)).unwrap_or_default();
            assert!(!bytes.windows(14).any(|w| w == b"zanzibarquokka"), "{name}");
        }
        let searcher = index.reader.searcher();
        for segment in searcher.segment_readers() {
            let words = segment.inverted_index(index.text).unwrap();
            let term = Term::from_field_text(index.text, "zanzibarquokka");
            assert!(
                words
                    .terms()
                    .get(term.serialized_value_bytes())
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(index.len(), 1);
    }

    #[test]
    fn a_commit_by_another_handle_is_not_read_as_an_empty_index() {
        let dir = tempfile::tempdir().unwrap();
        let reader = KeywordIndex::open(dir.path()).unwrap();
        let writer = KeywordIndex::open(dir.path()).unwrap();
        writer
            .replace_document("d", &[(1, "alpha".into())])
            .unwrap();
        writer.commit().unwrap();
        assert!(!reader.is_empty());
    }

    #[test]
    fn splits_identifiers_and_keeps_codes_whole() {
        let toks: Vec<String> = code_tokens("parseHTTPRequest snake_case_name E0499")
            .into_iter()
            .map(|t| t.2)
            .collect();
        for expected in [
            "parsehttprequest",
            "parse",
            "httprequest",
            "snake_case_name",
            "snake",
            "case",
            "name",
            "e0499",
        ] {
            assert!(
                toks.contains(&expected.to_string()),
                "missing {expected} in {toks:?}"
            );
        }
    }

    #[test]
    fn a_deleted_chunk_is_not_counted_as_present() {
        let dir = tempfile::tempdir().unwrap();
        let index = KeywordIndex::open(dir.path()).unwrap();
        for (pk, document) in [(1, "a"), (2, "b")] {
            index
                .replace_document(document, &[(pk, document.into())])
                .unwrap();
        }
        index.commit().unwrap();
        assert!(index.has_any_chunk(&[9, 1]).unwrap());
        assert!(!index.has_any_chunk(&[9]).unwrap());
        index.replace_document("a", &[]).unwrap();
        index.commit().unwrap();
        assert!(!index.has_any_chunk(&[9, 1]).unwrap());
        assert!(index.has_chunk(2).unwrap());
    }

    #[test]
    fn finds_identifiers_and_error_codes() {
        let dir = tempfile::tempdir().unwrap();
        let index = KeywordIndex::open(dir.path()).unwrap();
        index
            .replace_document(
                "d1",
                &[
                    (
                        1,
                        "error E0499 cannot borrow as mutable more than once".into(),
                    ),
                    (2, "fn parse_config reads the configuration file".into()),
                    (3, "ownership rules and moves".into()),
                ],
            )
            .unwrap();
        assert!(!index.has_chunk(1).unwrap());
        index.commit().unwrap();
        assert!(index.has_chunk(1).unwrap());
        assert!(!index.has_chunk(9).unwrap());
        assert_eq!(index.search("what is E0499", 3).unwrap()[0].0, 1);
        assert_eq!(index.search("parseConfig", 3).unwrap()[0].0, 2);
        let live = index.search("cannot borrow", 3).unwrap()[0].1;
        let scored = index
            .score_texts(
                "cannot borrow",
                &[
                    "error E0499 cannot borrow as mutable more than once",
                    "nothing here",
                ],
            )
            .unwrap();
        assert!((scored[0] - live).abs() < 1e-4, "{scored:?} vs {live}");
        assert_eq!(scored[1], 0.0);
        index
            .replace_document("d1", &[(4, "only this remains".into())])
            .unwrap();
        index.commit().unwrap();
        assert_eq!(index.len(), 1);
        assert!(index.search("E0499", 3).unwrap().is_empty());
    }
}
