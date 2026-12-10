//! 单事实修订组的去重、权威排序裁决与确定性证据选取。

use crate::error::PitError;
use crate::evidence::TimeDecision;
use crate::pit::context::{AsOfContext, RevisionOrderPolicy};
use crate::revision::{FactKeyRef, FactVersionRef, RevisionOperation, RevisionOrderRef};

use super::{FactOutcome, SelectedEvidenceRef};

pub(super) fn select_group<'a>(
    versions: &[FactVersionRef<'a>],
    key: FactKeyRef<'a>,
    context: &AsOfContext<'a>,
) -> Result<FactOutcome<'a>, PitError> {
    if versions.is_empty() {
        return Ok(FactOutcome::NoVisibleVersion {
            authority_scope: context.authority_scope(),
            fact_key: key,
        });
    }
    let mut distinct: Vec<FactVersionRef<'a>> = Vec::new();
    distinct
        .try_reserve_exact(versions.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    for &version in versions {
        if let Some(&previous) = distinct.last()
            && previous.identity().revision_id() == version.identity().revision_id()
        {
            if !same_revision_content(&previous, &version) {
                return Err(PitError::ConflictingRevision);
            }
            continue;
        }
        distinct.push(version);
    }
    let chosen = match context.policy().revision_order() {
        RevisionOrderPolicy::AuthoritativeSequence => select_sequence(&distinct)?,
        RevisionOrderPolicy::LinearSupersedes => {
            select_chain(&distinct, context.policy().limits().max_chain_depth())?
        }
    };
    let mut evidence = selected_evidence(&chosen, context)?;
    for version in versions {
        if version.identity() == chosen.identity() {
            let candidate = selected_evidence(version, context)?;
            if earlier_evidence(&candidate, &evidence, context) {
                evidence = candidate;
            }
        }
    }
    Ok(match chosen.operation() {
        RevisionOperation::Upsert => FactOutcome::Selected {
            version: chosen.identity(),
            operation: RevisionOperation::Upsert,
            payload: chosen.payload_ref().ok_or(PitError::ContextMismatch)?,
            evidence,
        },
        RevisionOperation::Withdraw => FactOutcome::Withdrawn {
            version: chosen.identity(),
            evidence,
        },
    })
}

pub(super) fn revision_sort_key<'a>(version: &FactVersionRef<'a>) -> (&'a [u8], &'a [u8]) {
    (
        version.identity().fact_key().as_bytes(),
        version.identity().revision_id().as_bytes(),
    )
}

pub(super) fn same_revision_content(left: &FactVersionRef<'_>, right: &FactVersionRef<'_>) -> bool {
    left.identity().semantic_digest() == right.identity().semantic_digest()
        && left.operation() == right.operation()
        && left.payload_ref() == right.payload_ref()
        && left.revision_order() == right.revision_order()
        && left.input_provenance_ref() == right.input_provenance_ref()
        && left.profile() == right.profile()
        && left.source_release() == right.source_release()
        && left.effective_interval() == right.effective_interval()
        && left.source_temporal().event_time() == right.source_temporal().event_time()
        && left.source_temporal().observation_time() == right.source_temporal().observation_time()
        && left.source_temporal().publication_time() == right.source_temporal().publication_time()
        && left.source_temporal().revision_time() == right.source_temporal().revision_time()
        && left.source_temporal().effective_time() == right.source_temporal().effective_time()
}

fn earlier_evidence(
    candidate: &SelectedEvidenceRef<'_>,
    current: &SelectedEvidenceRef<'_>,
    context: &AsOfContext<'_>,
) -> bool {
    if context.system_cut().is_some() {
        let Some(a) = candidate.system else {
            return false;
        };
        let Some(b) = current.system else {
            return true;
        };
        return (
            a.bounds().definitely_available_by(),
            a.partition(),
            a.cursor(),
            a.event_id(),
            a.proof().evidence_id(),
        ) < (
            b.bounds().definitely_available_by(),
            b.partition(),
            b.cursor(),
            b.event_id(),
            b.proof().evidence_id(),
        );
    }
    candidate.source.map(|a| a.proof().evidence_id())
        < current.source.map(|b| b.proof().evidence_id())
}

fn select_sequence<'a>(versions: &[FactVersionRef<'a>]) -> Result<FactVersionRef<'a>, PitError> {
    let mut chosen = versions[0];
    let RevisionOrderRef::AuthoritativeSequence {
        order_scope: scope,
        ordinal: mut max,
    } = chosen.revision_order()
    else {
        return Err(PitError::ContextMismatch);
    };
    for &version in &versions[1..] {
        let RevisionOrderRef::AuthoritativeSequence {
            order_scope: other_scope,
            ordinal,
        } = version.revision_order()
        else {
            return Err(PitError::ContextMismatch);
        };
        if other_scope != scope {
            return Err(PitError::IncomparableOrderScope);
        }
        if ordinal == max {
            return Err(PitError::AmbiguousRevisionOrder);
        }
        if ordinal > max {
            max = ordinal;
            chosen = version;
        }
    }
    // 最大值以外也可能存在两个相同 ordinal；对此进行完整校验。
    let mut ordinals = Vec::new();
    ordinals
        .try_reserve_exact(versions.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    for version in versions {
        if let RevisionOrderRef::AuthoritativeSequence { ordinal, .. } = version.revision_order() {
            ordinals.push(ordinal);
        }
    }
    ordinals.sort_unstable();
    if ordinals.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(PitError::AmbiguousRevisionOrder);
    }
    Ok(chosen)
}

fn select_chain<'a>(
    versions: &[FactVersionRef<'a>],
    max_depth: usize,
) -> Result<FactVersionRef<'a>, PitError> {
    let mut has_successor = Vec::new();
    has_successor
        .try_reserve_exact(versions.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    has_successor.resize(versions.len(), false);
    let mut root_count = 0;
    for &version in versions {
        let RevisionOrderRef::LinearSupersedes { predecessor, .. } = version.revision_order()
        else {
            return Err(PitError::ContextMismatch);
        };
        if let Some(previous) = predecessor {
            let index = versions
                .binary_search_by(|item| {
                    item.identity()
                        .revision_id()
                        .as_bytes()
                        .cmp(previous.as_bytes())
                })
                .map_err(|_| PitError::InvalidRevisionChain)?;
            if has_successor[index] {
                return Err(PitError::InvalidRevisionChain);
            }
            has_successor[index] = true;
        } else {
            root_count += 1;
        }
    }
    if root_count != 1 {
        return Err(PitError::InvalidRevisionChain);
    }
    let mut tip = None;
    for (index, used) in has_successor.iter().enumerate() {
        if !used && tip.replace(index).is_some() {
            return Err(PitError::InvalidRevisionChain);
        }
    }
    let tip = tip.ok_or(PitError::InvalidRevisionChain)?;
    let mut cursor = tip;
    let mut depth = 0;
    loop {
        depth += 1;
        if depth > max_depth {
            return Err(PitError::LimitExceeded);
        }
        match versions[cursor].revision_order() {
            RevisionOrderRef::LinearSupersedes {
                predecessor: Some(id),
                ..
            } => {
                cursor = versions
                    .binary_search_by(|item| {
                        item.identity().revision_id().as_bytes().cmp(id.as_bytes())
                    })
                    .map_err(|_| PitError::InvalidRevisionChain)?;
            }
            RevisionOrderRef::LinearSupersedes {
                predecessor: None, ..
            } => break,
            RevisionOrderRef::AuthoritativeSequence { .. } => {
                return Err(PitError::ContextMismatch);
            }
        }
    }
    if depth != versions.len() {
        return Err(PitError::InvalidRevisionChain);
    }
    Ok(versions[tip])
}

fn selected_evidence<'a>(
    version: &FactVersionRef<'a>,
    context: &AsOfContext<'_>,
) -> Result<SelectedEvidenceRef<'a>, PitError> {
    let mut result = SelectedEvidenceRef {
        source: version.source_evidence(),
        receipt: None,
        system: None,
    };
    if let Some(cut) = context.system_cut() {
        for &event in version.system_evidence() {
            if event.consumer_boundary()
                != context
                    .consumer_boundary()
                    .ok_or(PitError::ContextMismatch)?
            {
                continue;
            }
            if event.log_epoch() != cut.boundary_epoch() {
                continue;
            }
            if !cut.contains(event, event.consumer_boundary(), context.known_at())? {
                continue;
            }
            if event
                .bounds()
                .at(context.known_at(), context.policy().evidence_acceptance())
                != TimeDecision::ProvenByCutoff
            {
                continue;
            }
            let Some(&receipt) = version.receipts().iter().find(|receipt| {
                receipt.receiver_boundary() == event.receiver_boundary()
                    && receipt.receiver_epoch() == event.receiver_epoch()
                    && receipt.receipt_id() == event.receipt_id()
            }) else {
                continue;
            };
            if receipt
                .received_bounds()
                .at(context.known_at(), context.policy().evidence_acceptance())
                != TimeDecision::ProvenByCutoff
            {
                continue;
            }
            let better = result.system.is_none_or(|previous| {
                (
                    event.bounds().definitely_available_by(),
                    event.partition(),
                    event.cursor(),
                    event.event_id(),
                    event.proof().evidence_id(),
                ) < (
                    previous.bounds().definitely_available_by(),
                    previous.partition(),
                    previous.cursor(),
                    previous.event_id(),
                    previous.proof().evidence_id(),
                )
            });
            if better {
                result.receipt = Some(receipt);
                result.system = Some(event);
            }
        }
        if result.system.is_none() {
            return Err(PitError::EvidenceMismatch);
        }
    }
    Ok(result)
}
