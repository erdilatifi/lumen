use std::time::Duration;

use lumen_llm::Usage;
pub use lumen_llm::estimated_tokens;

const PER_MILLION: u128 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub steps: u32,
    pub time: Duration,
    pub tokens: u64,
    pub spend: Option<Spend>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spend {
    pub micro_dollars: u64,
    pub price: Price,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Price {
    pub input_micro_dollars_per_million: u64,
    pub output_micro_dollars_per_million: u64,
}

impl Price {
    fn millionths(self, spent: Spent) -> u128 {
        let input = u128::from(spent.input) * u128::from(self.input_micro_dollars_per_million);
        let output = u128::from(spent.output) * u128::from(self.output_micro_dollars_per_million);
        input.saturating_add(output)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Spent {
    pub steps: u32,
    pub input: u64,
    pub output: u64,
}

impl Spent {
    pub fn add(&mut self, usage: Usage, estimated_input: u64, estimated_output: u64) {
        let counted = |reported: Option<u64>, estimated| match reported {
            None | Some(0) => estimated,
            Some(tokens) => tokens,
        };
        self.input = self
            .input
            .saturating_add(counted(usage.input, estimated_input));
        self.output = self
            .output
            .saturating_add(counted(usage.output, estimated_output));
    }

    fn tokens(self) -> u64 {
        self.input.saturating_add(self.output)
    }

    pub fn is_over(self, limits: &Limits) -> bool {
        self.tokens() > limits.tokens
            || limits.spend.is_some_and(|spend| {
                spend.price.millionths(self) > u128::from(spend.micro_dollars) * PER_MILLION
            })
    }

    pub fn output_room(mut self, limits: &Limits, next_input: u64) -> u64 {
        self.input = self.input.saturating_add(next_input);
        let tokens = limits.tokens.saturating_sub(self.tokens());
        let Some(Spend {
            micro_dollars,
            price,
        }) = limits.spend
        else {
            return tokens;
        };
        let left = (u128::from(micro_dollars) * PER_MILLION).checked_sub(price.millionths(self));
        let affordable = left.map_or(0, |left| {
            left.checked_div(price.output_micro_dollars_per_million.into())
                .map_or(u64::MAX, |tokens| tokens.try_into().unwrap_or(u64::MAX))
        });
        tokens.min(affordable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(tokens: u64, spend: Option<(u64, u64, u64)>) -> Limits {
        Limits {
            steps: 1,
            time: Duration::from_secs(1),
            tokens,
            spend: spend.map(|(micro_dollars, input, output)| Spend {
                micro_dollars,
                price: Price {
                    input_micro_dollars_per_million: input,
                    output_micro_dollars_per_million: output,
                },
            }),
        }
    }

    fn spent(input: u64, output: u64) -> Spent {
        Spent {
            steps: 0,
            input,
            output,
        }
    }

    #[test]
    fn a_missing_count_is_estimated_and_never_free() {
        let mut total = spent(0, 0);
        let reported = Usage {
            input: Some(5),
            output: None,
            ..Usage::default()
        };
        total.add(reported, 100, 7);
        total.add(Usage::default(), 100, 7);
        assert_eq!(total, spent(105, 14));
        let nothing = Usage {
            input: Some(0),
            output: Some(0),
            ..Usage::default()
        };
        total.add(nothing, 100, 7);
        assert_eq!(total, spent(205, 21));
    }

    #[test]
    fn a_count_too_large_to_add_up_is_over_every_limit() {
        let huge = Usage {
            input: Some(u64::MAX),
            output: Some(u64::MAX),
            ..Usage::default()
        };
        let mut total = spent(0, 0);
        total.add(huge, 0, 0);
        total.add(huge, 0, 0);
        assert!(total.is_over(&limits(1_000, None)));
        assert_eq!(total.output_room(&limits(1_000, None), 1), 0);
        let priced = limits(u64::MAX, Some((u64::MAX, u64::MAX, u64::MAX)));
        assert!(total.is_over(&priced));
        assert_eq!(total.output_room(&priced, 1), 0);
    }

    #[test]
    fn the_room_for_output_shrinks_to_the_tighter_limit() {
        assert_eq!(spent(10, 10).output_room(&limits(100, None), 30), 50);
        assert_eq!(spent(10, 10).output_room(&limits(100, None), 90), 0);
        let priced = limits(1_000_000, Some((100, 1_000_000, 5_000_000)));
        assert_eq!(spent(20, 10).output_room(&priced, 10), 4);
        assert_eq!(spent(20, 10).output_room(&priced, 31), 0);
        let free = limits(100, Some((0, 0, 0)));
        assert_eq!(spent(20, 10).output_room(&free, 0), 70);
    }

    #[test]
    fn spending_exactly_the_limit_is_not_over_it() {
        assert!(!spent(60, 40).is_over(&limits(100, None)));
        assert!(spent(60, 41).is_over(&limits(100, None)));
        let priced = limits(1_000, Some((100, 1_000_000, 5_000_000)));
        assert!(!spent(50, 10).is_over(&priced));
        assert!(spent(51, 10).is_over(&priced));
    }
}
