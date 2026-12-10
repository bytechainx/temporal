//! 查询级可见性证据身份去重与一致性检查。

use crate::error::PitError;
use crate::evidence::{
    ReceiptEvidenceRef, SourceVisibilityEvidenceRef, SystemVisibilityEvidenceRef, TimeDecision,
};
use crate::pit::context::AsOfContext;
use crate::revision::FactVersionIdRef;

use super::QueryInputRef;

pub(super) fn validate_evidence_identity(
    input: QueryInputRef<'_>,
    context: &AsOfContext<'_>,
    reserved_bytes: usize,
) -> Result<(), PitError> {
    let system = context.system_cut().is_some();
    let (source_count, receipt_count, event_count) = input
        .candidates
        .iter()
        .try_fold(
            (0_usize, 0_usize, 0_usize),
            |(source, receipt, event), version| {
                Some((
                    source.checked_add(usize::from(version.source_evidence().is_some()))?,
                    receipt.checked_add(if system { version.receipts().len() } else { 0 })?,
                    event.checked_add(if system {
                        version.system_evidence().len()
                    } else {
                        0
                    })?,
                ))
            },
        )
        .ok_or(PitError::LimitExceeded)?;
    let scratch_bytes = source_count
        .checked_mul(std::mem::size_of::<(
            FactVersionIdRef<'_>,
            SourceVisibilityEvidenceRef<'_>,
        )>())
        .and_then(|value| {
            value.checked_add(
                receipt_count.checked_mul(std::mem::size_of::<ReceiptEvidenceRef<'_>>())?,
            )
        })
        .and_then(|value| {
            value.checked_add(
                event_count.checked_mul(std::mem::size_of::<SystemVisibilityEvidenceRef<'_>>())?,
            )
        })
        .ok_or(PitError::LimitExceeded)?;
    if reserved_bytes
        .checked_add(
            scratch_bytes
                .checked_mul(2)
                .ok_or(PitError::LimitExceeded)?,
        )
        .is_none_or(|bytes| bytes > context.policy().limits().max_working_bytes())
    {
        return Err(PitError::LimitExceeded);
    }
    let mut sources = Vec::new();
    sources
        .try_reserve_exact(source_count)
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut receipts = Vec::new();
    receipts
        .try_reserve_exact(receipt_count)
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut events = Vec::new();
    events
        .try_reserve_exact(event_count)
        .map_err(|_| PitError::ResourceUnavailable)?;
    for version in input.candidates {
        if let Some(source) = version.source_evidence()
            && source
                .bounds()
                .at(context.known_at(), context.policy().evidence_acceptance())
                != TimeDecision::NotYetVisible
        {
            sources.push((version.identity(), source));
        }
        if let Some(cut) = context.system_cut() {
            receipts.extend_from_slice(version.receipts());
            for &event in version.system_evidence() {
                if event.consumer_boundary() == cut.boundary_id()
                    && event.log_epoch() == cut.boundary_epoch()
                    && cut.contains(event, cut.boundary_id(), context.known_at())?
                {
                    events.push(event);
                }
            }
        }
    }
    sources.sort_unstable_by(|(a_id, a), (b_id, b)| {
        a_id.fact_key()
            .as_bytes()
            .cmp(b_id.fact_key().as_bytes())
            .then_with(|| {
                a_id.revision_id()
                    .as_bytes()
                    .cmp(b_id.revision_id().as_bytes())
            })
            .then_with(|| a.proof().evidence_id().cmp(b.proof().evidence_id()))
    });
    if sources.windows(2).any(|pair| {
        let (a_id, a) = pair[0];
        let (b_id, b) = pair[1];
        a_id.fact_key() == b_id.fact_key()
            && a_id.revision_id() == b_id.revision_id()
            && a.proof().evidence_id() == b.proof().evidence_id()
            && a != b
    }) {
        return Err(PitError::EvidenceMismatch);
    }
    receipts.sort_unstable_by_key(|item| {
        (
            item.receiver_boundary(),
            item.receiver_epoch(),
            item.receipt_id(),
        )
    });
    if receipts.windows(2).any(|pair| {
        let (a, b) = (pair[0], pair[1]);
        a.receiver_boundary() == b.receiver_boundary()
            && a.receiver_epoch() == b.receiver_epoch()
            && a.receipt_id() == b.receipt_id()
            && a != b
    }) {
        return Err(PitError::EvidenceMismatch);
    }
    events
        .sort_unstable_by_key(|item| (item.consumer_boundary(), item.log_epoch(), item.event_id()));
    if events.windows(2).any(|pair| {
        let (a, b) = (pair[0], pair[1]);
        a.consumer_boundary() == b.consumer_boundary()
            && a.log_epoch() == b.log_epoch()
            && a.event_id() == b.event_id()
            && a != b
    }) {
        return Err(PitError::EvidenceMismatch);
    }
    events.sort_unstable_by_key(|item| {
        (
            item.consumer_boundary(),
            item.log_epoch(),
            item.partition(),
            item.cursor(),
        )
    });
    if events.windows(2).any(|pair| {
        let (a, b) = (pair[0], pair[1]);
        a.consumer_boundary() == b.consumer_boundary()
            && a.log_epoch() == b.log_epoch()
            && a.partition() == b.partition()
            && a.cursor() == b.cursor()
            && a != b
    }) {
        return Err(PitError::EvidenceMismatch);
    }
    Ok(())
}
