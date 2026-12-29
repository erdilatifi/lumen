use std::path::PathBuf;
use std::sync::Arc;

use lumen_core::{Error, Result, now_ms};
use lumen_llm::{Call, Catalogue, Meter, Outcome, Price, Usage};
use lumen_store::{LOCAL_WORKSPACE, NewUsage, Started, Store};

const HIGHEST_CACHE_WRITE_RATE: f64 = 2.0;

pub(crate) struct Ledger {
    store: Arc<Store>,
    catalogue: PathBuf,
}

impl Ledger {
    pub(crate) fn new(store: Arc<Store>, catalogue: PathBuf) -> Self {
        Self { store, catalogue }
    }

    fn price(&self, call: &Call) -> Option<Price> {
        let catalogue = Catalogue::parse(&std::fs::read_to_string(&self.catalogue).ok()?).ok()?;
        let price = catalogue.find(&call.name, &call.model)?.price.clone();
        (price.currency == "USD").then_some(price)
    }

    fn priced(&self, call: &Call, usage: Usage, counted: bool) -> NewUsage {
        let rates = self.price(call).filter(|_| !call.local).map(|price| {
            match (&price.long_input, usage.input) {
                (Some(long), Some(input)) if input > long.over_tokens => (long.input, long.output),
                _ => (price.input, price.output),
            }
        });
        let cost_usd = match (call.local, rates, usage.input, usage.output) {
            (true, ..) => Some(0.0),
            (false, Some((per_in, per_out)), Some(input), Some(output)) => {
                let surcharge = usage.cache_write as f64 * (HIGHEST_CACHE_WRITE_RATE - 1.0);
                Some(((input as f64 + surcharge) * per_in + output as f64 * per_out) / 1_000_000.0)
            }
            _ => None,
        };
        NewUsage {
            connection_id: call.connection.clone(),
            provider: call.name.clone(),
            model: call.model.clone(),
            input_tokens: usage.input,
            output_tokens: usage.output,
            price_input: rates.map(|rates| rates.0),
            price_output: rates.map(|rates| rates.1),
            cost_usd,
            counted,
            estimated: !call.local && (!counted || usage.cache_write > 0),
        }
    }

    fn refused(&self, call: &Call) -> NewUsage {
        let nothing = Usage {
            input: Some(0),
            output: Some(0),
            cache_write: 0,
        };
        NewUsage {
            cost_usd: Some(0.0),
            ..self.priced(call, nothing, true)
        }
    }
}

impl Meter for Ledger {
    fn start(&self, call: &Call, most: Usage) -> Result<i64> {
        let record = self.priced(call, most, false);
        match self.store.start_usage(LOCAL_WORKSPACE, &record, now_ms())? {
            Started::Row(row) => Ok(row),
            Started::NoPrice => Err(Error::SpendingLimit(format!(
                "Lumen knows no price for {}, so it cannot keep your spending limit. Change the limit to warn, or remove it.",
                call.model
            ))),
            Started::Reached { limit_usd } => Err(Error::SpendingLimit(format!(
                "The spending limit of {limit_usd} USD for this connection is reached. Raise the limit in Settings to ask it again."
            ))),
        }
    }

    fn settle(&self, call: &Call, row: i64, outcome: Outcome) {
        let record = match outcome {
            Outcome::Counted(usage) => self.priced(call, usage, true),
            Outcome::Estimated(usage) => self.priced(call, usage, false),
            Outcome::Refused => self.refused(call),
        };
        if let Err(error) = self.store.settle_usage(LOCAL_WORKSPACE, row, &record) {
            tracing::warn!(%error, "the use of a model could not be recorded");
        }
    }
}

#[cfg(test)]
mod tests {
    use lumen_llm::ProviderKind;
    use lumen_store::{ConnectionMethod, LimitAction, NewConnection, Period, SpendingLimit};

    use super::*;

    const CATALOGUE: &str = "models:
  - provider: openai
    model: priced
    description: d
    price: {currency: USD, unit: million_tokens, input: 2, output: 10}
    longest_input_tokens: 1000
    data_note: n
    data_source: https://example.com/a
    checked: 2026-12-23
    source: https://example.com/b
";

    fn ledger(dir: &std::path::Path) -> (Ledger, String) {
        let catalogue = dir.join("model-catalogue.yaml");
        std::fs::write(&catalogue, CATALOGUE).unwrap();
        let store = Arc::new(Store::open(&dir.join("lumen.db")).unwrap());
        let new = NewConnection {
            provider: "openai".into(),
            method: ConnectionMethod::ApiKey,
            label: "Mine".into(),
            base_url: None,
            model: None,
            secret_ref: None,
        };
        let id = store
            .create_connection(LOCAL_WORKSPACE, &new, "local")
            .unwrap()
            .id;
        (Ledger::new(store, catalogue), id)
    }

    fn call(id: &str, model: &str) -> Call {
        Call {
            connection: Some(id.into()),
            provider: ProviderKind::Openai,
            name: "openai".into(),
            model: model.into(),
            local: false,
        }
    }

    fn million() -> Usage {
        Usage {
            input: Some(1_000_000),
            output: Some(1_000_000),
            cache_write: 0,
        }
    }

    fn asked(ledger: &Ledger, id: &str, model: &str) -> Result<i64> {
        ledger.start(&call(id, model), million())
    }

    fn written() -> Usage {
        Usage {
            cache_write: 1_000_000,
            ..million()
        }
    }

    fn limit(ledger: &Ledger, id: &str, action: LimitAction) {
        limit_of(ledger, id, 12.0, action);
    }

    fn limit_of(ledger: &Ledger, id: &str, amount_usd: f64, action: LimitAction) {
        let limit = SpendingLimit {
            connection_id: id.into(),
            period: Period::Day,
            amount_usd,
            action,
        };
        ledger
            .store
            .set_spending_limit(LOCAL_WORKSPACE, &limit)
            .unwrap();
    }

    fn day(ledger: &Ledger) -> lumen_store::UsageTotal {
        ledger
            .store
            .usage_of(LOCAL_WORKSPACE, Period::Day, now_ms())
            .unwrap()
            .remove(0)
    }

    #[test]
    fn a_second_call_is_refused_while_the_first_one_is_still_running() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Stop);
        asked(&ledger, &id, "priced").unwrap();
        assert!(matches!(
            asked(&ledger, &id, "priced"),
            Err(Error::SpendingLimit(_))
        ));
    }

    #[test]
    fn a_stopped_answer_counts_towards_the_limit_and_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Stop);
        let row = asked(&ledger, &id, "priced").unwrap();
        ledger.settle(&call(&id, "priced"), row, Outcome::Estimated(million()));
        assert!(asked(&ledger, &id, "priced").is_err());
        let day = day(&ledger);
        assert_eq!(day.calls_without_tokens, 1);
        assert_eq!(day.estimated_usd, 12.0);
    }

    #[test]
    fn a_refused_request_costs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Stop);
        let row = asked(&ledger, &id, "priced").unwrap();
        ledger.settle(&call(&id, "priced"), row, Outcome::Refused);
        assert_eq!(day(&ledger).cost_usd, Some(0.0));
        asked(&ledger, &id, "priced").unwrap();
    }

    #[test]
    fn a_warn_limit_refuses_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Warn);
        asked(&ledger, &id, "priced").unwrap();
        asked(&ledger, &id, "priced").unwrap();
        asked(&ledger, &id, "unlisted").unwrap();
    }

    #[test]
    fn a_stop_limit_needs_a_known_price() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Stop);
        assert!(asked(&ledger, &id, "unlisted").is_err());
    }

    #[test]
    fn a_cost_is_unknown_without_a_price_and_marked_after_a_cache_write() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        let priced = ledger.priced(&call(&id, "priced"), million(), true);
        assert_eq!((priced.cost_usd, priced.estimated), (Some(12.0), false));
        let unlisted = ledger.priced(&call(&id, "unlisted"), million(), true);
        assert_eq!(unlisted.cost_usd, None);
        let written = ledger.priced(&call(&id, "priced"), written(), true);
        assert_eq!((written.cost_usd, written.estimated), (Some(14.0), true));
    }

    #[test]
    fn a_cache_write_counts_towards_the_limit_at_the_higher_price() {
        for (usage, stopped) in [(million(), false), (written(), true)] {
            let dir = tempfile::tempdir().unwrap();
            let (ledger, id) = ledger(dir.path());
            limit_of(&ledger, &id, 13.0, LimitAction::Stop);
            let row = asked(&ledger, &id, "priced").unwrap();
            ledger.settle(&call(&id, "priced"), row, Outcome::Counted(usage));
            assert_eq!(asked(&ledger, &id, "priced").is_err(), stopped);
        }
    }
}
