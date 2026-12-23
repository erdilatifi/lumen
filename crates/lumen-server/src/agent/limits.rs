use std::time::Duration;

use lumen_llm::Usage;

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
        u128::from(spent.input) * u128::from(self.input_micro_dollars_per_million)
            + u128::from(spent.output) * u128::from(self.output_micro_dollars_per_million)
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
        self.input += usage.input.unwrap_or(estimated_input);
        self.output += usage.output.unwrap_or(estimated_output);
    }

    pub fn is_over(self, limits: &Limits) -> bool {
        self.input + self.output > limits.tokens
            || limits.spend.is_some_and(|spend| {
                spend.price.millionths(self) > u128::from(spend.micro_dollars) * PER_MILLION
            })
    }

    pub fn output_room(mut self, limits: &Limits, next_input: u64) -> u64 {
        self.input += next_input;
        let tokens = limits.tokens.saturating_sub(self.input + self.output);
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

pub fn estimated_tokens(bytes: usize) -> u64 {
    bytes.div_ceil(3) as u64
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
        };
        total.add(reported, 100, 7);
        total.add(Usage::default(), 100, 7);
        assert_eq!(total, spent(105, 14));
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
