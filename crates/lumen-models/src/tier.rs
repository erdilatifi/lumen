use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Once;
use std::time::{Duration, Instant};

use crate::hardware::Hardware;
use crate::profile::Profile;

const CUDA_PROVIDER: &str = "CUDAExecutionProvider";
const QUERY_TIMEOUT: Duration = Duration::from_secs(2);
const MIN_HOST_RAM_MB: u64 = 8_192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceleratorKind {
    None,
    Cuda,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceleratorSource {
    Auto,
    Config,
    Env,
    Flag,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accelerator {
    pub kind: AcceleratorKind,
    pub name: String,
    pub vram_mb: Option<u64>,
}

impl AcceleratorKind {
    pub fn name(self) -> &'static str {
        match self {
            AcceleratorKind::None => "none",
            AcceleratorKind::Cuda => "cuda",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "none" => Some(AcceleratorKind::None),
            "cuda" => Some(AcceleratorKind::Cuda),
            _ => None,
        }
    }
}

impl AcceleratorSource {
    pub fn name(self) -> &'static str {
        match self {
            AcceleratorSource::Auto => "auto",
            AcceleratorSource::Config => "config",
            AcceleratorSource::Env => "env",
            AcceleratorSource::Flag => "flag",
        }
    }
}

impl Accelerator {
    pub fn none() -> Self {
        Self {
            kind: AcceleratorKind::None,
            name: String::new(),
            vram_mb: None,
        }
    }

    pub fn detect(hw: &Hardware) -> Self {
        if hw.execution_providers.iter().any(|p| p == CUDA_PROVIDER) {
            Self::query()
        } else {
            Self::none()
        }
    }

    pub fn query() -> Self {
        match run_nvidia_smi().and_then(|text| parse_nvidia_smi(&text)) {
            Some((name, vram_mb)) => Self {
                kind: AcceleratorKind::Cuda,
                name,
                vram_mb: Some(vram_mb),
            },
            None => {
                log_fallback("nvidia-smi gave no usable device; using the CPU path");
                Self::none()
            }
        }
    }

    pub fn class(&self) -> Profile {
        match (self.kind, self.vram_mb) {
            (AcceleratorKind::Cuda, Some(mb)) if mb >= 24_576 => Profile::Server,
            (AcceleratorKind::Cuda, Some(mb)) if mb >= 12_288 => Profile::Workstation,
            (AcceleratorKind::Cuda, Some(mb)) if mb >= 6_144 => Profile::Standard,
            _ => Profile::Lite,
        }
    }
}

pub fn effective_class(profile: Profile, accel: &Accelerator, host_ram_mb: Option<u64>) -> Profile {
    if host_ram_mb.is_some_and(|mb| mb >= MIN_HOST_RAM_MB) {
        profile.max(accel.class())
    } else {
        profile
    }
}

fn log_fallback(reason: &str) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| eprintln!("lumen: accelerator unavailable ({reason})"));
}

fn run_nvidia_smi() -> Option<String> {
    run_with_timeout(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ],
        QUERY_TIMEOUT,
    )
}

fn run_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        pipe.read_to_string(&mut text).ok().map(|_| text)
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let text = reader.join().ok()??;
    status.success().then_some(text)
}

fn parse_nvidia_smi(text: &str) -> Option<(String, u64)> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let (name, memory) = line.rsplit_once(',')?;
    let name = name.trim();
    let vram_mb = memory.trim().parse::<u64>().ok()?;
    (!name.is_empty()).then(|| (name.to_string(), vram_mb))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BaseId {
    Xsmall,
    Small,
    Base,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenceStatus {
    Shipped,
    Cleared,
}

impl BaseId {
    pub fn name(self) -> &'static str {
        match self {
            BaseId::Xsmall => "xsmall",
            BaseId::Small => "small",
            BaseId::Base => "base",
            BaseId::Large => "large",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [BaseId::Xsmall, BaseId::Small, BaseId::Base, BaseId::Large]
            .into_iter()
            .find(|base| base.name() == text)
    }

    pub fn min_class(self) -> Profile {
        match self {
            BaseId::Xsmall => Profile::Lite,
            BaseId::Small => Profile::Standard,
            BaseId::Base => Profile::Workstation,
            BaseId::Large => Profile::Server,
        }
    }

    pub fn repo(self) -> &'static str {
        match self {
            BaseId::Xsmall => "cross-encoder/nli-deberta-v3-xsmall",
            BaseId::Small => "cross-encoder/nli-deberta-v3-small",
            BaseId::Base => "cross-encoder/nli-deberta-v3-base",
            BaseId::Large => "cross-encoder/nli-deberta-v3-large",
        }
    }

    pub fn licence_status(self) -> LicenceStatus {
        match self {
            BaseId::Xsmall | BaseId::Small => LicenceStatus::Shipped,
            BaseId::Base | BaseId::Large => LicenceStatus::Cleared,
        }
    }
}

impl LicenceStatus {
    pub fn name(self) -> &'static str {
        match self {
            LicenceStatus::Shipped => "shipped",
            LicenceStatus::Cleared => "cleared",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Head,
    Bitfit,
    Lora8,
    Lora16,
    Lora32,
    Full,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Head => "head",
            Mode::Bitfit => "bitfit",
            Mode::Lora8 => "lora8",
            Mode::Lora16 => "lora16",
            Mode::Lora32 => "lora32",
            Mode::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precision {
    Fp32,
    Fp16OnCuda,
}

impl Precision {
    pub fn name(self) -> &'static str {
        match self {
            Precision::Fp32 => "fp32",
            Precision::Fp16OnCuda => "fp16_on_cuda",
        }
    }
}

const LITE_MODES: &[Mode] = &[Mode::Head, Mode::Bitfit, Mode::Lora8];
const STANDARD_MODES: &[Mode] = &[Mode::Head, Mode::Bitfit, Mode::Lora8, Mode::Lora16];
const LARGE_MODES: &[Mode] = &[
    Mode::Head,
    Mode::Bitfit,
    Mode::Lora8,
    Mode::Lora16,
    Mode::Lora32,
    Mode::Full,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearnEnvelope {
    pub ram_mb: u64,
    pub cpus: usize,
    pub parallel_jobs: usize,
    pub base: BaseId,
    pub modes: &'static [Mode],
    pub precision: Precision,
    pub labels_cap: usize,
    pub rehearsal_cap: usize,
    pub candidates: usize,
    pub trigger_tokens: usize,
}

impl Profile {
    pub fn serving_budget_mb(self) -> u64 {
        match self {
            Profile::Lite => 1_024,
            Profile::Standard => 2_048,
            Profile::Workstation => 4_096,
            Profile::Server => 8_192,
        }
    }

    pub fn learn_envelope(self) -> LearnEnvelope {
        match self {
            Profile::Lite => LearnEnvelope {
                ram_mb: 5_800,
                cpus: 4,
                parallel_jobs: 1,
                base: BaseId::Xsmall,
                modes: LITE_MODES,
                precision: Precision::Fp32,
                labels_cap: 2_000,
                rehearsal_cap: 2_000,
                candidates: 1,
                trigger_tokens: 3,
            },
            Profile::Standard => LearnEnvelope {
                ram_mb: 9_000,
                cpus: 4,
                parallel_jobs: 1,
                base: BaseId::Small,
                modes: STANDARD_MODES,
                precision: Precision::Fp16OnCuda,
                labels_cap: 5_000,
                rehearsal_cap: 5_000,
                candidates: 1,
                trigger_tokens: 3,
            },
            Profile::Workstation => LearnEnvelope {
                ram_mb: 20_000,
                cpus: 8,
                parallel_jobs: 2,
                base: BaseId::Base,
                modes: LARGE_MODES,
                precision: Precision::Fp16OnCuda,
                labels_cap: 20_000,
                rehearsal_cap: 20_000,
                candidates: 3,
                trigger_tokens: 12,
            },
            Profile::Server => LearnEnvelope {
                ram_mb: 40_000,
                cpus: 16,
                parallel_jobs: 4,
                base: BaseId::Large,
                modes: LARGE_MODES,
                precision: Precision::Fp16OnCuda,
                labels_cap: 50_000,
                rehearsal_cap: 20_000,
                candidates: 5,
                trigger_tokens: 48,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(vram_mb: Option<u64>) -> Accelerator {
        Accelerator {
            kind: AcceleratorKind::Cuda,
            name: "test gpu".into(),
            vram_mb,
        }
    }

    #[test]
    fn tier_effective_class_table() {
        use Profile::{Lite, Server, Standard, Workstation};
        let cases: [(Profile, Accelerator, Option<u64>, Profile); 14] = [
            (Lite, Accelerator::none(), Some(65_536), Lite),
            (Lite, gpu(None), Some(65_536), Lite),
            (Lite, gpu(Some(6_143)), Some(65_536), Lite),
            (Lite, gpu(Some(6_144)), Some(8_192), Standard),
            (Lite, gpu(Some(6_144)), Some(8_191), Lite),
            (Lite, gpu(Some(6_144)), None, Lite),
            (Lite, gpu(Some(12_288)), Some(16_384), Workstation),
            (Lite, gpu(Some(24_575)), Some(16_384), Workstation),
            (Lite, gpu(Some(24_576)), Some(16_384), Server),
            (Standard, gpu(Some(12_288)), Some(16_384), Workstation),
            (Workstation, gpu(Some(6_144)), Some(32_768), Workstation),
            (Server, gpu(Some(6_144)), Some(65_536), Server),
            (Standard, Accelerator::none(), Some(16_384), Standard),
            (Server, Accelerator::none(), None, Server),
        ];
        for (profile, accel, ram, want) in cases {
            assert_eq!(
                effective_class(profile, &accel, ram),
                want,
                "{profile:?} {accel:?} {ram:?}"
            );
        }
    }

    #[test]
    fn a_64_gib_host_with_4_cores_is_standard() {
        let hw = Hardware {
            total_ram_mb: Some(65_536),
            available_ram_mb: None,
            physical_cores: 4,
            logical_cores: 8,
            execution_providers: Vec::new(),
            os: "test".into(),
            arch: "test".into(),
            accelerator: Accelerator::none(),
        };
        let profile = Profile::select(&hw);
        assert_eq!(profile, Profile::Standard);
        assert_eq!(
            effective_class(profile, &hw.accelerator, hw.total_ram_mb),
            Profile::Standard
        );
    }

    #[test]
    fn nvidia_smi_output_is_parsed_or_refused() {
        assert_eq!(
            parse_nvidia_smi("Tesla T4, 15360\n"),
            Some(("Tesla T4".into(), 15_360))
        );
        assert_eq!(
            parse_nvidia_smi("NVIDIA GeForce RTX 3060, Laptop, 6144\nsecond, 1"),
            Some(("NVIDIA GeForce RTX 3060, Laptop".into(), 6_144))
        );
        assert_eq!(parse_nvidia_smi(""), None);
        assert_eq!(parse_nvidia_smi("Tesla T4, [N/A]"), None);
        assert_eq!(parse_nvidia_smi("no comma"), None);
    }

    #[test]
    fn a_missing_program_gives_no_output() {
        assert_eq!(
            run_with_timeout("lumen-no-such-program", &[], Duration::from_secs(1)),
            None
        );
    }

    #[test]
    fn a_finished_program_gives_its_output() {
        let cargo = std::env::var("CARGO").unwrap();
        let text = run_with_timeout(&cargo, &["--version"], Duration::from_secs(30)).unwrap();
        assert!(text.starts_with("cargo "));
    }

    #[test]
    fn a_failing_program_gives_no_output() {
        let cargo = std::env::var("CARGO").unwrap();
        assert_eq!(
            run_with_timeout(&cargo, &["--no-such-flag"], Duration::from_secs(30)),
            None
        );
    }

    #[test]
    fn a_program_past_the_deadline_is_killed() {
        let cargo = std::env::var("CARGO").unwrap();
        let started = Instant::now();
        assert_eq!(
            run_with_timeout(&cargo, &["--version"], Duration::ZERO),
            None
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn detection_needs_the_cuda_provider() {
        let hw = Hardware {
            total_ram_mb: Some(65_536),
            available_ram_mb: None,
            physical_cores: 8,
            logical_cores: 16,
            execution_providers: vec!["CPUExecutionProvider".into()],
            os: "test".into(),
            arch: "test".into(),
            accelerator: Accelerator::none(),
        };
        assert_eq!(Accelerator::detect(&hw), Accelerator::none());
    }

    #[test]
    fn kinds_round_trip() {
        for kind in [AcceleratorKind::None, AcceleratorKind::Cuda] {
            assert_eq!(AcceleratorKind::parse(kind.name()), Some(kind));
        }
        assert_eq!(
            AcceleratorKind::parse(" CUDA "),
            Some(AcceleratorKind::Cuda)
        );
        assert_eq!(AcceleratorKind::parse("rocm"), None);
    }

    #[test]
    fn learn_envelope_lite_pinned() {
        assert_eq!(
            Profile::Lite.learn_envelope(),
            LearnEnvelope {
                ram_mb: 5_800,
                cpus: 4,
                parallel_jobs: 1,
                base: BaseId::Xsmall,
                modes: &[Mode::Head, Mode::Bitfit, Mode::Lora8],
                precision: Precision::Fp32,
                labels_cap: 2_000,
                rehearsal_cap: 2_000,
                candidates: 1,
                trigger_tokens: 3,
            }
        );
    }

    #[test]
    fn learn_envelope_larger_tiers_pinned() {
        assert_eq!(
            Profile::Standard.learn_envelope(),
            LearnEnvelope {
                ram_mb: 9_000,
                cpus: 4,
                parallel_jobs: 1,
                base: BaseId::Small,
                modes: &[Mode::Head, Mode::Bitfit, Mode::Lora8, Mode::Lora16],
                precision: Precision::Fp16OnCuda,
                labels_cap: 5_000,
                rehearsal_cap: 5_000,
                candidates: 1,
                trigger_tokens: 3,
            }
        );
        let all = &[
            Mode::Head,
            Mode::Bitfit,
            Mode::Lora8,
            Mode::Lora16,
            Mode::Lora32,
            Mode::Full,
        ];
        assert_eq!(
            Profile::Workstation.learn_envelope(),
            LearnEnvelope {
                ram_mb: 20_000,
                cpus: 8,
                parallel_jobs: 2,
                base: BaseId::Base,
                modes: all,
                precision: Precision::Fp16OnCuda,
                labels_cap: 20_000,
                rehearsal_cap: 20_000,
                candidates: 3,
                trigger_tokens: 12,
            }
        );
        assert_eq!(
            Profile::Server.learn_envelope(),
            LearnEnvelope {
                ram_mb: 40_000,
                cpus: 16,
                parallel_jobs: 4,
                base: BaseId::Large,
                modes: all,
                precision: Precision::Fp16OnCuda,
                labels_cap: 50_000,
                rehearsal_cap: 20_000,
                candidates: 5,
                trigger_tokens: 48,
            }
        );
    }

    #[test]
    fn envelopes_never_shrink_with_the_tier() {
        let mut previous = Profile::Lite.learn_envelope();
        for profile in &Profile::ALL[1..] {
            let current = profile.learn_envelope();
            assert!(current.ram_mb > previous.ram_mb);
            assert!(current.cpus >= previous.cpus);
            assert!(current.parallel_jobs >= previous.parallel_jobs);
            assert!(current.base > previous.base);
            assert!(current.modes.len() >= previous.modes.len());
            assert!(current.labels_cap > previous.labels_cap);
            assert!(current.rehearsal_cap >= previous.rehearsal_cap);
            assert!(current.candidates >= previous.candidates);
            assert!(current.trigger_tokens >= previous.trigger_tokens);
            previous = current;
        }
    }

    #[test]
    fn rehearsal_is_mixed_one_to_one_and_stays_inside_adr_0022() {
        const ADR_0022_MAX_PAIRS: usize = 20_000;
        for profile in Profile::ALL {
            let envelope = profile.learn_envelope();
            assert!(envelope.rehearsal_cap <= ADR_0022_MAX_PAIRS, "{profile:?}");
            assert!(envelope.rehearsal_cap <= envelope.labels_cap, "{profile:?}");
        }
        let lite = Profile::Lite.learn_envelope();
        assert_eq!(lite.rehearsal_cap, lite.labels_cap);
    }

    #[test]
    fn bases_follow_the_licence_decision() {
        assert_eq!(BaseId::Xsmall.licence_status(), LicenceStatus::Shipped);
        assert_eq!(BaseId::Small.licence_status(), LicenceStatus::Shipped);
        assert_eq!(BaseId::Base.licence_status(), LicenceStatus::Cleared);
        assert_eq!(BaseId::Large.licence_status(), LicenceStatus::Cleared);
        assert_eq!(BaseId::Xsmall.repo(), "cross-encoder/nli-deberta-v3-xsmall");
    }
}
