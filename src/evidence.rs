//! 可见性证据引用与历史知识切片的结构检查。

mod bounds;
mod cut;
mod records;

use crate::error::PitError;
use crate::pit::context::ResourceLimits;

pub use bounds::{EvidenceProofRef, TimeBounds, TimeDecision, TimeQuality};
pub use cut::{CutPartitionRef, DatasetSnapshotRef, SystemKnowledgeCutRef};
pub use records::{ReceiptEvidenceRef, SourceVisibilityEvidenceRef, SystemVisibilityEvidenceRef};

fn label<'a>(value: &'a str, limits: &ResourceLimits) -> Result<&'a str, PitError> {
    if value.is_empty() {
        return Err(PitError::EvidenceMismatch);
    }
    if value.len() > limits.max_identity_bytes() {
        return Err(PitError::LimitExceeded);
    }
    Ok(value)
}
