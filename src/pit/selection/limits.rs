//! 查询输入、切片分区与候选版本的资源及标识字节上限校验。

use crate::error::PitError;
use crate::evidence::{EvidenceProofRef, TimeBounds};
use crate::pit::context::AsOfContext;
use crate::revision::{FactVersionRef, RevisionOrderRef, SourceReleaseRequirement};

use super::QueryInputRef;

pub(in crate::pit) fn validate_query_limits(
    input: QueryInputRef<'_>,
    context: &AsOfContext<'_>,
) -> Result<(), PitError> {
    let limits = context.policy().limits();
    let max = limits.max_identity_bytes();
    let check = |value: &[u8]| -> Result<(), PitError> {
        if value.len() > max {
            Err(PitError::LimitExceeded)
        } else {
            Ok(())
        }
    };
    let snapshot = context.dataset_snapshot();
    for value in [
        snapshot.id(),
        snapshot.manifest_ref(),
        snapshot.schema_version(),
    ] {
        check(value.as_bytes())?;
    }
    for value in [
        input.coverage.authority_scope(),
        input.coverage.manifest_ref(),
        input.coverage.adapter_ref(),
        input.coverage.acceptance_ref(),
    ] {
        check(value.as_bytes())?;
    }
    for key in input.coverage.fact_keys() {
        check(key.as_bytes())?;
    }
    if let Some(cut) = context.system_cut() {
        if cut.partitions().len() > limits.max_partitions() {
            return Err(PitError::LimitExceeded);
        }
        for value in [
            cut.boundary_id(),
            cut.boundary_epoch(),
            cut.cut_id(),
            cut.manifest_ref(),
            cut.known_at_binding_ref(),
            cut.consistency_policy_ref(),
            cut.evidence_snapshot_ref(),
        ] {
            check(value.as_bytes())?;
        }
        for part in cut.partitions() {
            check(part.partition().as_bytes())?;
            check(part.log_epoch().as_bytes())?;
        }
    }
    for version in input.candidates {
        validate_version_limits(version, max, limits.max_evidence_per_version())?;
    }
    Ok(())
}

pub(in crate::pit) fn validate_version_limits(
    version: &FactVersionRef<'_>,
    max: usize,
    max_evidence: usize,
) -> Result<(), PitError> {
    let check = |value: &[u8]| -> Result<(), PitError> {
        if value.len() > max {
            Err(PitError::LimitExceeded)
        } else {
            Ok(())
        }
    };
    if version.receipts().len() > max_evidence || version.system_evidence().len() > max_evidence {
        return Err(PitError::LimitExceeded);
    }
    let id = version.identity();
    let digest = id.semantic_digest();
    for value in [
        id.authority_scope().as_bytes(),
        id.fact_key().as_bytes(),
        id.revision_id().as_bytes(),
        digest.algorithm_version().as_bytes(),
        digest.as_bytes(),
        version.input_provenance_ref().as_bytes(),
    ] {
        check(value)?;
    }
    if let Some(payload) = version.payload_ref() {
        check(payload.identity().as_bytes())?;
        check(payload.version().as_bytes())?;
    }
    match version.source_release() {
        SourceReleaseRequirement::Required => {}
        SourceReleaseRequirement::NotApplicable {
            authority_profile_contract_ref,
        } => check(authority_profile_contract_ref.as_bytes())?,
    }
    match version.revision_order() {
        RevisionOrderRef::AuthoritativeSequence { order_scope, .. } => {
            check(order_scope.as_bytes())?;
        }
        RevisionOrderRef::LinearSupersedes {
            chain_digest,
            predecessor,
        } => {
            check(chain_digest.algorithm_version().as_bytes())?;
            check(chain_digest.as_bytes())?;
            if let Some(previous) = predecessor {
                check(previous.as_bytes())?;
            }
        }
    }
    if let Some(source) = version.source_evidence() {
        check(source.source_scope().as_bytes())?;
        validate_evidence_refs(source.bounds(), source.proof(), max)?;
    }
    for receipt in version.receipts() {
        for value in [
            receipt.receiver_boundary(),
            receipt.receiver_epoch(),
            receipt.receipt_id(),
        ] {
            check(value.as_bytes())?;
        }
        validate_evidence_refs(receipt.received_bounds(), receipt.proof(), max)?;
    }
    for event in version.system_evidence() {
        for value in [
            event.consumer_boundary(),
            event.log_epoch(),
            event.event_id(),
            event.receiver_boundary(),
            event.receiver_epoch(),
            event.receipt_id(),
            event.partition(),
        ] {
            check(value.as_bytes())?;
        }
        validate_evidence_refs(event.bounds(), event.proof(), max)?;
    }
    Ok(())
}

fn validate_evidence_refs(
    bounds: TimeBounds<'_>,
    proof: EvidenceProofRef<'_>,
    max: usize,
) -> Result<(), PitError> {
    for value in [
        bounds.quality_ref(),
        proof.evidence_id(),
        proof.schema_version(),
        proof.extractor_version(),
        proof.raw_evidence_ref(),
        proof.acceptance_ref(),
    ] {
        if value.len() > max {
            return Err(PitError::LimitExceeded);
        }
    }
    Ok(())
}
