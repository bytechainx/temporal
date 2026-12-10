//! 显式查询合同、资源界限及候选覆盖声明。

mod as_of;
mod coverage;
mod policy;

use crate::error::PitError;

pub use as_of::{AsOfContext, AsOfContextParts};
pub use coverage::{CandidateCoverageRef, CoverageState};
pub use policy::{
    EvidenceAcceptance, KnowledgeBasis, OutputScope, QueryPolicy, ResourceLimits,
    RevisionOrderPolicy,
};

fn label(value: &str, max: usize) -> Result<&str, PitError> {
    if value.is_empty() {
        return Err(PitError::ContextMismatch);
    }
    if value.len() > max {
        return Err(PitError::LimitExceeded);
    }
    Ok(value)
}
