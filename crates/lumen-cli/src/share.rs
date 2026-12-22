use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use lumen_core::now_ms;
use lumen_server::redaction::Redactor;
use lumen_server::share::{
    BLOCKED_KEY, Batch, EVAL_FILES_KEY, EvalIndex, GENERATORS_KEY, Payload, Policy,
    allowed_generators, batch, blocked_collections, eval_files, generator_allowed, generator_key,
    open_signed, package, public_key, withdrawal_request,
};
use lumen_store::Store;
use serde_json::{Value, json};

#[derive(Debug, Args)]
pub struct Selection {
    #[arg(
        long = "claim",
        value_name = "ID",
        help = "Only these claims; any that may not be shared is an error"
    )]
    claims: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum ShareAction {
    #[command(about = "Show exactly what would be packaged and what is rejected, and why")]
    Preview {
        #[command(flatten)]
        selection: Selection,
    },
    #[command(about = "Write a signed package of the approved batch; nothing is sent")]
    Package {
        #[command(flatten)]
        selection: Selection,
        #[arg(long, help = "The approval value that preview printed")]
        approve: String,
        #[arg(long, help = "A new file to write")]
        out: PathBuf,
    },
    #[command(about = "Withdraw consent for a claim or a packaged record")]
    Withdraw {
        #[arg(
            long,
            conflicts_with = "record",
            required_unless_present = "record",
            help = "Withdraw every consent for this claim id"
        )]
        claim: Option<String>,
        #[arg(long, help = "A record id from status, for a claim that was deleted")]
        record: Option<String>,
    },
    #[command(about = "Write a signed withdrawal request for the withdrawn records")]
    Withdrawals {
        #[arg(long, help = "A new file to write")]
        out: PathBuf,
    },
    #[command(about = "List what was packaged and what is waiting to be withdrawn")]
    Status,
    #[command(about = "Check a package's signature and print what it holds")]
    Verify { file: PathBuf },
    #[command(about = "Never share claims of this collection, for data under terms that forbid it")]
    Block { collection: String },
    #[command(about = "Allow claims of this collection again")]
    Unblock { collection: String },
    #[command(about = "Confirm that text from this model or system may be used for training")]
    AllowGenerator {
        #[arg(help = "A key from `share status`, such as openai or external:api")]
        generator: String,
    },
    #[command(about = "Withdraw that confirmation")]
    DisallowGenerator { generator: String },
    #[command(about = "Reject claims that match an evaluation set kept in a file")]
    EvalSet {
        #[command(subcommand)]
        action: EvalSetAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum EvalSetAction {
    #[command(about = "Register a JSON, JSONL or text file; the screen and packaging both use it")]
    Add { file: PathBuf },
    #[command(about = "Stop using a registered file")]
    Remove { file: PathBuf },
    #[command(about = "List the registered files")]
    List,
}

fn assembled(store: &Store, selection: &Selection) -> Result<Batch> {
    let policy = Policy::load(store)?;
    let only = (!selection.claims.is_empty()).then_some(selection.claims.as_slice());
    Ok(batch(store, &policy, only)?)
}

fn collection_id(store: &Store, name: &str) -> Result<String> {
    store
        .collections()?
        .into_iter()
        .find(|c| c.name == name || c.id == name)
        .map(|c| c.id)
        .with_context(|| format!("no collection '{name}'"))
}

fn set_listed(
    store: &Store,
    key: &str,
    current: Vec<String>,
    item: String,
    listed: bool,
) -> Result<Vec<String>> {
    let mut list = current;
    list.retain(|c| *c != item);
    if listed {
        list.push(item);
    }
    store.set_setting(key, &serde_json::to_string(&list)?)?;
    Ok(list)
}

fn set_blocked(store: &Store, id: String, blocked: bool) -> Result<Value> {
    let list = set_listed(store, BLOCKED_KEY, blocked_collections(store)?, id, blocked)?;
    Ok(json!({ "blocked_collections": list }))
}

fn set_generator(store: &Store, generator: &str, allowed: bool) -> Result<Value> {
    anyhow::ensure!(!generator.trim().is_empty(), "name a model or system");
    let list = set_listed(
        store,
        GENERATORS_KEY,
        allowed_generators(store)?,
        generator.trim().to_string(),
        allowed,
    )?;
    Ok(json!({ "allowed_generators": list }))
}

fn set_eval_file(store: &Store, file: &Path, listed: bool) -> Result<Value> {
    let path =
        std::fs::canonicalize(file).with_context(|| format!("reading {}", file.display()))?;
    if listed {
        EvalIndex::default().add_file(&path)?;
    }
    let list = set_listed(
        store,
        EVAL_FILES_KEY,
        eval_files(store)?,
        path.display().to_string(),
        listed,
    )?;
    Ok(json!({ "eval_sets": list }))
}

fn generators(store: &Store) -> Result<Vec<Value>> {
    let allowed = allowed_generators(store)?;
    Ok(store
        .claim_generators()?
        .into_iter()
        .map(|(generator, origin, claims)| {
            let key = generator_key(generator, &origin);
            let covered = generator_allowed(&allowed, &key);
            json!({ "generator": key, "claims": claims, "allowed": covered })
        })
        .collect())
}

pub fn run(store: &Store, data_dir: &Path, action: &ShareAction) -> Result<Value> {
    Ok(match action {
        ShareAction::Preview { selection } => {
            let batch = assembled(store, selection)?;
            json!({
                "approval": batch.approval(),
                "redactor": Redactor.version(),
                "records": batch.included.iter().map(|(a, _)| json!({
                    "claim_id": a.claim_id,
                    "claim": a.claim,
                    "evidence": a.evidence,
                    "label": a.label,
                    "model": a.model,
                    "redacted": a.found,
                    "possible_names": a.names,
                })).collect::<Vec<_>>(),
                "rejected": batch.rejected.iter().map(|(id, r)| json!({
                    "claim_id": id,
                    "reason": r.reason(),
                })).collect::<Vec<_>>(),
            })
        }
        ShareAction::Package {
            selection,
            approve,
            out,
        } => {
            let batch = assembled(store, selection)?;
            let records = package(store, data_dir, &batch, approve, out)?;
            json!({ "written": out, "records": records.len(), "rejected": batch.rejected.len(), "sent": false })
        }
        ShareAction::Withdraw { claim, record } => {
            if let Some(claim) = claim {
                let changed = store.withdraw_share_consent(claim, None, now_ms())?;
                anyhow::ensure!(
                    changed > 0,
                    "claim {claim} has no consent or packaged record"
                );
            }
            if let Some(record) = record {
                anyhow::ensure!(
                    store.withdraw_share_record(record, now_ms())?,
                    "no packaged record {record}"
                );
            }
            json!({ "withdrawn": true, "next": "lumen share withdrawals --out FILE" })
        }
        ShareAction::Withdrawals { out } => {
            let ids = withdrawal_request(store, data_dir, out)?;
            json!({ "written": out, "records": ids.len(), "sent": false })
        }
        ShareAction::Status => json!({
            "records": store.share_ledger()?,
            "blocked_collections": blocked_collections(store)?,
            "eval_sets": eval_files(store)?,
            "allowed_generators": allowed_generators(store)?,
            "generators": generators(store)?,
        }),
        ShareAction::Verify { file } => {
            let body = std::fs::read_to_string(file)
                .with_context(|| format!("reading {}", file.display()))?;
            let (payload, signer) = open_signed(&body)?;
            let own = public_key(data_dir).is_some_and(|key| key == signer);
            let count = match &payload {
                Payload::Contribution { records, .. } => records.len(),
                Payload::Withdrawal { record_ids, .. } => record_ids.len(),
            };
            json!({ "signature": "valid", "signer": signer, "signed_by_this_deployment": own, "count": count, "payload": payload })
        }
        ShareAction::Block { collection } => {
            set_blocked(store, collection_id(store, collection)?, true)?
        }
        ShareAction::Unblock { collection } => {
            set_blocked(store, collection_id(store, collection)?, false)?
        }
        ShareAction::AllowGenerator { generator } => set_generator(store, generator, true)?,
        ShareAction::DisallowGenerator { generator } => set_generator(store, generator, false)?,
        ShareAction::EvalSet { action } => match action {
            EvalSetAction::Add { file } => set_eval_file(store, file, true)?,
            EvalSetAction::Remove { file } => set_eval_file(store, file, false)?,
            EvalSetAction::List => json!({ "eval_sets": eval_files(store)? }),
        },
    })
}
