use std::path::Path;

use crate::hardware::Hardware;

pub const WEIGHT_FACTOR: u64 = 4;
pub const RUNTIME_MB: u64 = 128;
pub const HEADROOM_MB: u64 = 256;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelsError {
    #[error("{backend} needs {need_mb} MB but only {available_mb} MB is free")]
    DoesNotFit {
        backend: String,
        need_mb: u64,
        available_mb: u64,
    },
    #[error("cannot read the weights of {backend}: {detail}")]
    Weights { backend: String, detail: String },
}

pub fn need_mb(weights_bytes: u64) -> u64 {
    (WEIGHT_FACTOR * weights_bytes).div_ceil(1024 * 1024) + RUNTIME_MB + HEADROOM_MB
}

pub fn fits(backend: &str, weights: &Path, hardware: &Hardware) -> Result<(), ModelsError> {
    let bytes = std::fs::metadata(weights)
        .map_err(|e| ModelsError::Weights {
            backend: backend.to_string(),
            detail: e.to_string(),
        })?
        .len();
    admit(backend, need_mb(bytes), hardware.available_ram_mb)
}

pub fn admit_verifier(id: &str, root: &Path, hardware: &Hardware) -> Result<(), ModelsError> {
    let weights =
        crate::registry::verifier_weights(id, root).map_err(|e| ModelsError::Weights {
            backend: id.to_string(),
            detail: e.to_string(),
        })?;
    weights.map_or(Ok(()), |path| fits(id, &path, hardware))
}

fn admit(backend: &str, need_mb: u64, available_mb: Option<u64>) -> Result<(), ModelsError> {
    match available_mb {
        Some(available_mb) if available_mb < need_mb => Err(ModelsError::DoesNotFit {
            backend: backend.to_string(),
            need_mb,
            available_mb,
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn need_scales_weights_and_adds_fixed_costs() {
        assert_eq!(need_mb(0), 384);
        assert_eq!(need_mb(173 * 1024 * 1024), 4 * 173 + 384);
        assert_eq!(need_mb(1), 385);
    }

    #[test]
    fn refuses_below_need_and_admits_at_or_above() {
        let refused = admit("small", 1076, Some(1075)).unwrap_err();
        assert_eq!(
            refused,
            ModelsError::DoesNotFit {
                backend: "small".into(),
                need_mb: 1076,
                available_mb: 1075
            }
        );
        assert!(admit("small", 1076, Some(1076)).is_ok());
        assert!(admit("small", 1076, None).is_ok());
    }

    #[test]
    fn missing_weights_are_a_typed_error() {
        let hardware = Hardware::detect();
        let err = fits("ghost", Path::new("no/such/model.onnx"), &hardware).unwrap_err();
        assert!(matches!(err, ModelsError::Weights { .. }));
    }
}
