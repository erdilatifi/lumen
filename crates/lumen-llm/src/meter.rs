use std::sync::Arc;

use lumen_core::Result;

use crate::content::Usage;
use crate::wire::ProviderKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub connection: Option<String>,
    pub provider: ProviderKind,
    pub name: String,
    pub model: String,
    pub local: bool,
}

pub trait Meter: Send + Sync {
    fn allow(&self, call: &Call) -> Result<()>;

    fn used(&self, call: &Call, usage: Usage);
}

pub(crate) struct Tally {
    meter: Arc<dyn Meter>,
    call: Call,
    pub(crate) usage: Usage,
}

impl Tally {
    pub(crate) fn new(meter: Arc<dyn Meter>, call: Call) -> Self {
        Self {
            meter,
            call,
            usage: Usage::default(),
        }
    }
}

impl Drop for Tally {
    fn drop(&mut self) {
        self.meter.used(&self.call, self.usage);
    }
}
