use std::sync::OnceLock;

use crate::cpu::OrtPool;
use crate::hardware::Hardware;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Profile {
    Lite,
    Standard,
    Workstation,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSource {
    Auto,
    Config,
    Env,
    Flag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileSettings {
    pub cpu_budget: usize,
    pub tokio_max: usize,
    pub ort_pool: OrtPool,
    pub embed_batch: usize,
    pub embed_window_ms: u64,
    pub latency_budget_ms: u64,
    pub vector_bits: u8,
}

#[derive(Debug, Clone)]
pub struct System {
    pub hardware: Hardware,
    pub profile: Profile,
    pub source: ProfileSource,
    pub settings: ProfileSettings,
    pub overrides: Vec<&'static str>,
}

pub const OVERRIDES: [&str; 5] = [
    "LUMEN_CPU_BUDGET",
    "LUMEN_ONNX_THREADS",
    "LUMEN_ORT_POOL",
    "LUMEN_LATENCY_BUDGET_MS",
    "LUMEN_VECTOR_BITS",
];

const GIB: u64 = 1024;

impl Profile {
    pub const ALL: [Profile; 4] = [
        Profile::Lite,
        Profile::Standard,
        Profile::Workstation,
        Profile::Server,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Profile::Lite => "lite",
            Profile::Standard => "standard",
            Profile::Workstation => "workstation",
            Profile::Server => "server",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|p| p.name() == text)
    }

    fn floor(self) -> (u64, usize) {
        match self {
            Profile::Lite => (0, 0),
            Profile::Standard => (11 * GIB, 4),
            Profile::Workstation => (24 * GIB, 8),
            Profile::Server => (48 * GIB, 16),
        }
    }

    pub fn select(hw: &Hardware) -> Self {
        let Some(ram) = hw.total_ram_mb else {
            return Profile::Lite;
        };
        Self::ALL
            .into_iter()
            .rev()
            .find(|p| {
                let (min_ram, min_cores) = p.floor();
                ram >= min_ram && hw.physical_cores >= min_cores
            })
            .unwrap_or(Profile::Lite)
    }

    pub fn settings(self, hw: &Hardware) -> ProfileSettings {
        let logical = hw.logical_cores.max(1);
        let (cpu_budget, tokio_max, embed_batch) = match self {
            Profile::Lite => (logical / 2, 2, 32),
            Profile::Standard => (logical * 3 / 4, 2, 64),
            Profile::Workstation => (logical.saturating_sub(2), 4, 64),
            Profile::Server => (logical.saturating_sub(1), 4, 64),
        };
        ProfileSettings {
            cpu_budget: cpu_budget.max(1),
            tokio_max,
            ort_pool: OrtPool::Global,
            embed_batch,
            embed_window_ms: 2,
            latency_budget_ms: 20_000,
            vector_bits: 8,
        }
    }
}

impl ProfileSource {
    pub fn name(self) -> &'static str {
        match self {
            ProfileSource::Auto => "auto",
            ProfileSource::Config => "config",
            ProfileSource::Env => "env",
            ProfileSource::Flag => "flag",
        }
    }
}

pub fn resolve(
    hw: Hardware,
    flag: Option<Profile>,
    env: Option<Profile>,
    config: Option<Profile>,
) -> System {
    let (profile, source) = flag
        .map(|p| (p, ProfileSource::Flag))
        .or(env.map(|p| (p, ProfileSource::Env)))
        .or(config.map(|p| (p, ProfileSource::Config)))
        .unwrap_or_else(|| (Profile::select(&hw), ProfileSource::Auto));
    let settings = profile.settings(&hw);
    let overrides = OVERRIDES
        .into_iter()
        .filter(|k| std::env::var(k).is_ok_and(|v| !v.trim().is_empty()))
        .collect();
    System {
        hardware: hw,
        profile,
        source,
        settings,
        overrides,
    }
}

static SYSTEM: OnceLock<System> = OnceLock::new();

pub fn init_system(
    flag: Option<Profile>,
    env: Option<Profile>,
    config: Option<Profile>,
) -> &'static System {
    SYSTEM.get_or_init(|| resolve(Hardware::detect(), flag, env, config))
}

pub fn system() -> &'static System {
    SYSTEM.get_or_init(|| {
        let env = std::env::var("LUMEN_PROFILE")
            .ok()
            .and_then(|v| Profile::parse(&v));
        resolve(Hardware::detect(), None, env, None)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(ram_gib: Option<u64>, physical: usize, logical: usize) -> Hardware {
        Hardware {
            total_ram_mb: ram_gib.map(|g| g * GIB),
            available_ram_mb: None,
            physical_cores: physical,
            logical_cores: logical,
            execution_providers: vec!["CPUExecutionProvider".into()],
            os: "test".into(),
            arch: "test".into(),
        }
    }

    #[test]
    fn tiers_follow_ram_and_physical_cores() {
        let laptop = Hardware {
            total_ram_mb: Some(5_939),
            ..machine(None, 8, 16)
        };
        assert_eq!(Profile::select(&laptop), Profile::Lite);
        assert_eq!(Profile::select(&machine(Some(8), 4, 8)), Profile::Lite);
        assert_eq!(Profile::select(&machine(Some(16), 4, 8)), Profile::Standard);
        assert_eq!(
            Profile::select(&machine(Some(32), 8, 16)),
            Profile::Workstation
        );
        assert_eq!(Profile::select(&machine(Some(64), 16, 32)), Profile::Server);
    }

    #[test]
    fn the_weaker_resource_decides_the_tier() {
        assert_eq!(Profile::select(&machine(Some(128), 2, 4)), Profile::Lite);
        assert_eq!(
            Profile::select(&machine(Some(16), 32, 64)),
            Profile::Standard
        );
        assert_eq!(
            Profile::select(&machine(Some(64), 8, 16)),
            Profile::Workstation
        );
    }

    #[test]
    fn unknown_ram_falls_back_to_lite() {
        assert_eq!(Profile::select(&machine(None, 64, 128)), Profile::Lite);
    }

    #[test]
    fn lite_keeps_the_previous_defaults() {
        let s = Profile::Lite.settings(&machine(Some(6), 8, 16));
        assert_eq!(s.cpu_budget, 8);
        assert_eq!(s.tokio_max, 2);
        assert_eq!(s.embed_batch, 32);
        assert_eq!(s.ort_pool, OrtPool::Global);
        assert_eq!(s.latency_budget_ms, 20_000);
        assert_eq!(s.vector_bits, 8);
    }

    #[test]
    fn bigger_tiers_only_add_threads_and_batch_size() {
        let hw = machine(Some(64), 16, 32);
        let lite = Profile::Lite.settings(&hw);
        for p in [Profile::Standard, Profile::Workstation, Profile::Server] {
            let s = p.settings(&hw);
            assert!(s.cpu_budget > lite.cpu_budget && s.cpu_budget < hw.logical_cores);
            assert!(s.embed_batch >= lite.embed_batch);
            assert_eq!(
                (s.ort_pool, s.latency_budget_ms, s.vector_bits),
                (lite.ort_pool, lite.latency_budget_ms, lite.vector_bits)
            );
        }
        assert_eq!(
            Profile::Lite.settings(&machine(Some(1), 1, 1)).cpu_budget,
            1
        );
    }

    #[test]
    fn flag_beats_env_beats_config_beats_auto() {
        let hw = machine(Some(64), 16, 32);
        let pick = |f, e, c| {
            let s = resolve(hw.clone(), f, e, c);
            (s.profile, s.source)
        };
        assert_eq!(
            pick(
                Some(Profile::Lite),
                Some(Profile::Standard),
                Some(Profile::Workstation)
            ),
            (Profile::Lite, ProfileSource::Flag)
        );
        assert_eq!(
            pick(None, Some(Profile::Standard), Some(Profile::Workstation)),
            (Profile::Standard, ProfileSource::Env)
        );
        assert_eq!(
            pick(None, None, Some(Profile::Workstation)),
            (Profile::Workstation, ProfileSource::Config)
        );
        assert_eq!(
            pick(None, None, None),
            (Profile::Server, ProfileSource::Auto)
        );
    }

    #[test]
    fn names_round_trip() {
        for p in Profile::ALL {
            assert_eq!(Profile::parse(p.name()), Some(p));
        }
        assert_eq!(Profile::parse(" Standard "), Some(Profile::Standard));
        assert_eq!(Profile::parse("huge"), None);
    }
}
