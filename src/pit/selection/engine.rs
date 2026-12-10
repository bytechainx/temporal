//! 查询预处理与严格/宽松批量选版执行引擎。

use std::collections::BTreeMap;

use crate::error::PitError;
use crate::pit::context::AsOfContext;
use crate::pit::visibility::{VisibilityDecision, evaluate_visibility};
use crate::revision::{FactKeyRef, FactVersionRef};

use super::evidence_identity::validate_evidence_identity;
use super::group::{revision_sort_key, same_revision_content, select_group};
use super::limits::validate_query_limits;
use super::{
    FactFailureRef, FactOutcome, PitManifestRef, PitPartialResult, PitResult, QueryInputRef,
};

struct PreparedQuery<'a> {
    keys: Vec<FactKeyRef<'a>>,
    ordered: Vec<FactVersionRef<'a>>,
}

fn prepare_query<'a>(
    input: QueryInputRef<'a>,
    context: &AsOfContext<'a>,
) -> Result<PreparedQuery<'a>, PitError> {
    input.coverage.validate_for(*context)?;
    let limits = context.policy().limits();
    validate_query_limits(input, context)?;
    if input.candidates.len() > limits.max_candidates()
        || input.coverage.fact_keys().len() > limits.max_facts()
    {
        return Err(PitError::LimitExceeded);
    }
    let per_candidate = std::mem::size_of::<FactVersionRef<'a>>()
        .checked_mul(4)
        .and_then(|value| value.checked_add(std::mem::size_of::<u64>()))
        .and_then(|value| value.checked_add(std::mem::size_of::<bool>()))
        .ok_or(PitError::LimitExceeded)?;
    let per_fact = std::mem::size_of::<FactKeyRef<'a>>()
        .checked_add(std::mem::size_of::<FactOutcome<'a>>())
        .ok_or(PitError::LimitExceeded)?;
    let index_bytes = input
        .candidates
        .len()
        .checked_mul(per_candidate)
        .and_then(|value| {
            value.checked_add(input.coverage.fact_keys().len().checked_mul(per_fact)?)
        })
        .ok_or(PitError::LimitExceeded)?;
    let reserved_bytes = index_bytes
        .checked_mul(2)
        .and_then(|value| value.checked_add(1024))
        .ok_or(PitError::LimitExceeded)?;
    if reserved_bytes > limits.max_working_bytes() {
        return Err(PitError::LimitExceeded);
    }
    validate_evidence_identity(input, context, reserved_bytes)?;
    let mut keys = Vec::new();
    keys.try_reserve_exact(input.coverage.fact_keys().len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    keys.extend_from_slice(input.coverage.fact_keys());
    keys.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    let mut ordered = Vec::new();
    ordered
        .try_reserve_exact(input.candidates.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    ordered.extend_from_slice(input.candidates);
    ordered.sort_unstable_by(|left, right| {
        let a = left.identity();
        let b = right.identity();
        a.fact_key()
            .as_bytes()
            .cmp(b.fact_key().as_bytes())
            .then_with(|| a.revision_id().as_bytes().cmp(b.revision_id().as_bytes()))
            .then_with(|| {
                left.source_evidence()
                    .map(|e| e.proof().evidence_id())
                    .cmp(&right.source_evidence().map(|e| e.proof().evidence_id()))
            })
    });
    Ok(PreparedQuery { keys, ordered })
}

pub(super) fn select_impl<'a>(
    input: QueryInputRef<'a>,
    context: &AsOfContext<'a>,
) -> Result<PitResult<'a>, PitError> {
    let PreparedQuery { keys, ordered } = prepare_query(input, context)?;
    let limits = context.policy().limits();
    let mut visible = Vec::new();
    visible
        .try_reserve_exact(ordered.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut uncertain = Vec::new();
    uncertain
        .try_reserve_exact(ordered.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut prior_key = None;
    let mut versions_for_key = 0;
    let mut prior_version = None;
    for (index, &version) in ordered.iter().enumerate() {
        if version.receipts().len() > limits.max_evidence_per_version()
            || version.system_evidence().len() > limits.max_evidence_per_version()
        {
            return Err(PitError::LimitExceeded);
        }
        let identity = version.identity();
        if index > 0
            && revision_sort_key(&ordered[index - 1]) == revision_sort_key(&version)
            && prior_version.is_some_and(|previous| !same_revision_content(&previous, &version))
        {
            return Err(PitError::ConflictingRevision);
        }
        prior_version = Some(version);
        if prior_key != Some(identity.fact_key()) {
            prior_key = Some(identity.fact_key());
            versions_for_key = 0;
        }
        versions_for_key += 1;
        if versions_for_key > limits.max_versions_per_fact() {
            return Err(PitError::LimitExceeded);
        }
        if identity.authority_scope() != context.authority_scope()
            || keys
                .binary_search_by(|item| item.as_bytes().cmp(identity.fact_key().as_bytes()))
                .is_err()
        {
            return Err(PitError::ContextMismatch);
        }
        match evaluate_visibility(version, *context)? {
            VisibilityDecision::Visible => visible.push(version),
            VisibilityDecision::NotVisible(_) => {}
            VisibilityDecision::Indeterminate(_) => uncertain.push(version),
        }
    }
    let mut visible_index = 0;
    for unknown in uncertain {
        while visible_index < visible.len()
            && revision_sort_key(&visible[visible_index]) < revision_sort_key(&unknown)
        {
            visible_index += 1;
        }
        if visible_index >= visible.len()
            || revision_sort_key(&visible[visible_index]) != revision_sort_key(&unknown)
        {
            return Err(PitError::IndeterminateSelection);
        }
        if !same_revision_content(&visible[visible_index], &unknown) {
            return Err(PitError::ConflictingRevision);
        }
    }
    let mut outcomes = Vec::new();
    outcomes
        .try_reserve_exact(keys.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut offset = 0;
    for key in keys {
        let begin = offset;
        while offset < visible.len() && visible[offset].identity().fact_key() == key {
            offset += 1;
        }
        outcomes.push(select_group(&visible[begin..offset], key, context)?);
    }
    Ok(PitResult {
        outcomes,
        manifest: PitManifestRef {
            context: *context,
            coverage_manifest_ref: input.coverage.manifest_ref(),
            coverage_adapter_ref: input.coverage.adapter_ref(),
            coverage_acceptance_ref: input.coverage.acceptance_ref(),
        },
    })
}

pub(super) fn select_impl_partial<'a>(
    input: QueryInputRef<'a>,
    context: &AsOfContext<'a>,
) -> Result<PitPartialResult<'a>, PitError> {
    let PreparedQuery { keys, ordered } = prepare_query(input, context)?;
    let limits = context.policy().limits();
    // 事实键字节 → (事实键引用, 首个失败原因)；BTreeMap 序即规范序。
    let mut failed: BTreeMap<&'a [u8], (FactKeyRef<'a>, PitError)> = BTreeMap::new();
    let mut visible = Vec::new();
    visible
        .try_reserve_exact(ordered.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut uncertain = Vec::new();
    uncertain
        .try_reserve_exact(ordered.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut prior_key = None;
    let mut versions_for_key = 0;
    let mut prior_version = None;
    for (index, &version) in ordered.iter().enumerate() {
        if version.receipts().len() > limits.max_evidence_per_version()
            || version.system_evidence().len() > limits.max_evidence_per_version()
        {
            return Err(PitError::LimitExceeded);
        }
        let identity = version.identity();
        if index > 0
            && revision_sort_key(&ordered[index - 1]) == revision_sort_key(&version)
            && prior_version.is_some_and(|previous| !same_revision_content(&previous, &version))
        {
            failed
                .entry(identity.fact_key().as_bytes())
                .or_insert((identity.fact_key(), PitError::ConflictingRevision));
        }
        prior_version = Some(version);
        if prior_key != Some(identity.fact_key()) {
            prior_key = Some(identity.fact_key());
            versions_for_key = 0;
        }
        versions_for_key += 1;
        if versions_for_key > limits.max_versions_per_fact() {
            return Err(PitError::LimitExceeded);
        }
        if identity.authority_scope() != context.authority_scope()
            || keys
                .binary_search_by(|item| item.as_bytes().cmp(identity.fact_key().as_bytes()))
                .is_err()
        {
            failed
                .entry(identity.fact_key().as_bytes())
                .or_insert((identity.fact_key(), PitError::ContextMismatch));
            continue;
        }
        match evaluate_visibility(version, *context) {
            Ok(VisibilityDecision::Visible) => visible.push(version),
            Ok(VisibilityDecision::NotVisible(_)) => {}
            Ok(VisibilityDecision::Indeterminate(_)) => uncertain.push(version),
            Err(error) => {
                failed
                    .entry(identity.fact_key().as_bytes())
                    .or_insert((identity.fact_key(), error));
            }
        }
    }
    let mut visible_index = 0;
    for unknown in uncertain {
        while visible_index < visible.len()
            && revision_sort_key(&visible[visible_index]) < revision_sort_key(&unknown)
        {
            visible_index += 1;
        }
        let identity = unknown.identity();
        if visible_index >= visible.len()
            || revision_sort_key(&visible[visible_index]) != revision_sort_key(&unknown)
        {
            failed
                .entry(identity.fact_key().as_bytes())
                .or_insert((identity.fact_key(), PitError::IndeterminateSelection));
            continue;
        }
        if !same_revision_content(&visible[visible_index], &unknown) {
            failed
                .entry(identity.fact_key().as_bytes())
                .or_insert((identity.fact_key(), PitError::ConflictingRevision));
        }
    }
    let mut outcomes = Vec::new();
    outcomes
        .try_reserve_exact(keys.len())
        .map_err(|_| PitError::ResourceUnavailable)?;
    let mut offset = 0;
    for key in keys {
        let begin = offset;
        while offset < visible.len() && visible[offset].identity().fact_key() == key {
            offset += 1;
        }
        if failed.contains_key(key.as_bytes()) {
            continue;
        }
        match select_group(&visible[begin..offset], key, context) {
            Ok(outcome) => outcomes.push(outcome),
            Err(error) => {
                failed.insert(key.as_bytes(), (key, error));
            }
        }
    }
    Ok(PitPartialResult {
        outcomes,
        failures: failed
            .into_values()
            .map(|(fact_key, error)| FactFailureRef { fact_key, error })
            .collect(),
        manifest: PitManifestRef {
            context: *context,
            coverage_manifest_ref: input.coverage.manifest_ref(),
            coverage_adapter_ref: input.coverage.adapter_ref(),
            coverage_acceptance_ref: input.coverage.acceptance_ref(),
        },
    })
}
