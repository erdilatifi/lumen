use std::path::PathBuf;
use std::sync::Arc;

use lumen_core::{Error, Result, now_ms};
use lumen_llm::{Call, Catalogue, Meter, Price, Usage};
use lumen_store::{LOCAL_WORKSPACE, LimitAction, NewUsage, Store};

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

    fn priced(&self, call: &Call, usage: Usage) -> NewUsage {
        let rates = self.price(call).filter(|_| !call.local).map(|price| {
            match (&price.long_input, usage.input) {
                (Some(long), Some(input)) if input > long.over_tokens => (long.input, long.output),
                _ => (price.input, price.output),
            }
        });
        let cost_usd = match (call.local, rates, usage.input, usage.output) {
            (true, ..) => Some(0.0),
            (false, Some((per_in, per_out)), Some(input), Some(output)) => {
                Some((input as f64 * per_in + output as f64 * per_out) / 1_000_000.0)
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
        }
    }
}

impl Meter for Ledger {
    fn allow(&self, call: &Call) -> Result<()> {
        let Some(connection) = call.connection.as_ref().filter(|_| !call.local) else {
            return Ok(());
        };
        let limits = self.store.spending_limits(LOCAL_WORKSPACE)?;
        for limit in limits
            .iter()
            .filter(|l| &l.connection_id == connection && l.action == LimitAction::Stop)
        {
            if self.price(call).is_none() {
                return Err(Error::Policy(format!(
                    "Lumen knows no price for {}, so it cannot keep your spending limit. Change the limit to warn, or remove it.",
                    call.model
                )));
            }
            let spent = self
                .store
                .spent(LOCAL_WORKSPACE, connection, limit.period, now_ms())?;
            if spent.usd >= limit.amount_usd {
                return Err(Error::Policy(format!(
                    "The spending limit of {} USD for this connection is reached. Raise the limit in Settings to ask it again.",
                    limit.amount_usd
                )));
            }
        }
        Ok(())
    }

    fn used(&self, call: &Call, usage: Usage) {
        let record = self.priced(call, usage);
        if let Err(error) = self.store.record_usage(LOCAL_WORKSPACE, &record, now_ms()) {
            tracing::warn!(%error, "the use of a model could not be recorded");
        }
    }
}

#[cfg(test)]
mod tests {
    use lumen_llm::ProviderKind;
    use lumen_store::{ConnectionMethod, NewConnection, Period, SpendingLimit};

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
        }
    }

    fn limit(ledger: &Ledger, id: &str, action: LimitAction) {
        let limit = SpendingLimit {
            connection_id: id.into(),
            period: Period::Day,
            amount_usd: 12.0,
            action,
        };
        ledger
            .store
            .set_spending_limit(LOCAL_WORKSPACE, &limit)
            .unwrap();
    }

    #[test]
    fn a_stop_limit_refuses_the_call_after_the_one_that_reached_it() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Stop);
        ledger.allow(&call(&id, "priced")).unwrap();
        ledger.used(&call(&id, "priced"), million());
        assert!(matches!(
            ledger.allow(&call(&id, "priced")),
            Err(Error::Policy(_))
        ));
    }

    #[test]
    fn a_warn_limit_refuses_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Warn);
        ledger.used(&call(&id, "priced"), million());
        ledger.allow(&call(&id, "priced")).unwrap();
        ledger.allow(&call(&id, "unlisted")).unwrap();
    }

    #[test]
    fn a_stop_limit_needs_a_known_price() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        limit(&ledger, &id, LimitAction::Stop);
        assert!(ledger.allow(&call(&id, "unlisted")).is_err());
    }

    #[test]
    fn a_cost_is_unknown_without_counts_or_a_price() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, id) = ledger(dir.path());
        assert_eq!(
            ledger.priced(&call(&id, "priced"), million()).cost_usd,
            Some(12.0)
        );
        assert_eq!(
            ledger
                .priced(&call(&id, "priced"), Usage::default())
                .cost_usd,
            None
        );
        assert_eq!(
            ledger.priced(&call(&id, "unlisted"), million()).cost_usd,
            None
        );
    }
}
