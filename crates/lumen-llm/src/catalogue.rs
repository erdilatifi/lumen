use std::str::FromStr;

use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};

const PRICE_STAYS_FRESH_DAYS: i64 = 60;
const MONTH_STARTS: [i64; 13] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    pub models: Vec<CatalogueEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueEntry {
    pub provider: String,
    pub model: String,
    pub description: String,
    pub price: Price,
    pub longest_input_tokens: u64,
    pub data_note: String,
    pub data_source: String,
    pub checked: Day,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub currency: String,
    pub unit: PriceUnit,
    pub input: f64,
    pub output: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_input: Option<LongInputPrice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceUnit {
    MillionTokens,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LongInputPrice {
    pub over_tokens: u64,
    pub input: f64,
    pub output: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Day {
    year: i64,
    month: usize,
    day: i64,
}

impl Catalogue {
    pub fn parse(yaml: &str) -> Result<Self> {
        let catalogue: Self = serde_yaml_ng::from_str(yaml)
            .map_err(|e| Error::Config(format!("model catalogue: {e}")))?;
        for (i, entry) in catalogue.models.iter().enumerate() {
            entry.check()?;
            if catalogue.models[..i]
                .iter()
                .any(|e| (&e.provider, &e.model) == (&entry.provider, &entry.model))
            {
                return Err(entry.wrong("is listed twice"));
            }
        }
        Ok(catalogue)
    }

    pub fn find(&self, provider: &str, model: &str) -> Option<&CatalogueEntry> {
        self.models
            .iter()
            .find(|e| e.provider == provider && e.model == model)
    }
}

impl CatalogueEntry {
    pub fn price_is_old(&self, today: Day) -> bool {
        let age = today.number() - self.checked.number();
        !(0..=PRICE_STAYS_FRESH_DAYS).contains(&age)
    }

    fn check(&self) -> Result<()> {
        let texts = [
            &self.provider,
            &self.model,
            &self.description,
            &self.data_note,
        ];
        if texts.iter().any(|text| text.trim().is_empty()) {
            return Err(self.wrong("has an empty text"));
        }
        if [&self.source, &self.data_source]
            .iter()
            .any(|link| !url::Url::parse(link).is_ok_and(|u| u.scheme() == "https"))
        {
            return Err(self.wrong("needs https links to its sources"));
        }
        if self.longest_input_tokens == 0 {
            return Err(self.wrong("needs a longest input above zero"));
        }
        let price = &self.price;
        if price.currency.len() != 3 || !price.currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(self.wrong("needs a three-letter currency"));
        }
        let long = price.long_input.iter().flat_map(|p| [p.input, p.output]);
        if [price.input, price.output]
            .into_iter()
            .chain(long)
            .any(|amount| !amount.is_finite() || amount < 0.0)
        {
            return Err(self.wrong("has a price that is below zero or not a number"));
        }
        Ok(())
    }

    fn wrong(&self, what: &str) -> Error {
        Error::Config(format!(
            "model catalogue: {} {} {what}",
            self.provider, self.model
        ))
    }
}

impl Day {
    fn number(self) -> i64 {
        let past = self.year - 1;
        let leap_day = i64::from(self.month > 2 && is_leap(self.year));
        past * 365 + past / 4 - past / 100
            + past / 400
            + MONTH_STARTS[self.month - 1]
            + leap_day
            + self.day
    }
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

impl FromStr for Day {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let read = || {
            let bytes = text.as_bytes();
            let shaped = bytes.len() == 10
                && bytes.iter().enumerate().all(|(i, b)| match i {
                    4 | 7 => *b == b'-',
                    _ => b.is_ascii_digit(),
                });
            if !shaped {
                return None;
            }
            let year: i64 = text[..4].parse().ok()?;
            let month: usize = text[5..7].parse().ok()?;
            let day: i64 = text[8..].parse().ok()?;
            if year == 0 || !(1..=12).contains(&month) {
                return None;
            }
            let leap_day = i64::from(month == 2 && is_leap(year));
            let length = MONTH_STARTS[month] - MONTH_STARTS[month - 1] + leap_day;
            (1..=length)
                .contains(&day)
                .then_some(Self { year, month, day })
        };
        read().ok_or_else(|| Error::Invalid(format!("'{text}' is not a date like 2026-01-31")))
    }
}

impl TryFrom<String> for Day {
    type Error = Error;

    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl From<Day> for String {
    fn from(day: Day) -> Self {
        format!("{:04}-{:02}-{:02}", day.year, day.month, day.day)
    }
}
