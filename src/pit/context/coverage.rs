//! 外部候选枚举器提供的覆盖完整性状态与清单声明。

use crate::error::PitError;
use crate::evidence::DatasetSnapshotRef;
use crate::revision::FactKeyRef;
use crate::unix_time::UnixTimeNs;

use super::as_of::AsOfContext;
use super::label;
use super::policy::{KnowledgeBasis, ResourceLimits};

/// 输入候选是否已由外部适配器声明完整枚举。
#[expect(
    clippy::exhaustive_enums,
    reason = "二态封闭候选覆盖状态枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverageState {
    /// 适配器声明的完整覆盖。
    Complete,
    /// 输入不足以判定候选已完整枚举。
    Incomplete,
}

/// 外部候选枚举器提供的覆盖清单与验收引用。
#[derive(Debug, Clone, Copy)]
pub struct CandidateCoverageRef<'a> {
    authority_scope: &'a str,
    fact_keys: &'a [FactKeyRef<'a>],
    dataset_snapshot: DatasetSnapshotRef<'a>,
    knowledge_basis: KnowledgeBasis,
    known_at: UnixTimeNs,
    state: CoverageState,
    manifest_ref: &'a str,
    adapter_ref: &'a str,
    acceptance_ref: &'a str,
}

impl<'a> CandidateCoverageRef<'a> {
    /// 校验覆盖作用域、键唯一性和外部验收记录引用。
    ///
    /// # Errors
    ///
    /// 当事实键数量或工作内存超限、事实键重复或引用字段非法时返回 [`PitError`]。
    #[expect(
        clippy::too_many_arguments,
        reason = "冻结的公开构造器签名，参数对应规范必需字段"
    )]
    pub fn try_new(
        authority_scope: &'a str,
        fact_keys: &'a [FactKeyRef<'a>],
        dataset_snapshot: DatasetSnapshotRef<'a>,
        knowledge_basis: KnowledgeBasis,
        known_at: UnixTimeNs,
        state: CoverageState,
        manifest_ref: &'a str,
        adapter_ref: &'a str,
        acceptance_ref: &'a str,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        if fact_keys.len() > limits.max_facts() {
            return Err(PitError::LimitExceeded);
        }
        let working_bytes = fact_keys
            .len()
            .checked_mul(std::mem::size_of::<&[u8]>())
            .ok_or(PitError::LimitExceeded)?;
        if working_bytes > limits.max_working_bytes() {
            return Err(PitError::LimitExceeded);
        }
        let mut sorted = Vec::new();
        sorted
            .try_reserve_exact(fact_keys.len())
            .map_err(|_| PitError::ResourceUnavailable)?;
        sorted.extend(fact_keys.iter().map(|key| key.as_bytes()));
        sorted.sort_unstable();
        if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(PitError::IncompleteCandidateSet);
        }
        Ok(Self {
            authority_scope: label(authority_scope, limits.max_identity_bytes())?,
            fact_keys,
            dataset_snapshot,
            knowledge_basis,
            known_at,
            state,
            manifest_ref: label(manifest_ref, limits.max_identity_bytes())?,
            adapter_ref: label(adapter_ref, limits.max_identity_bytes())?,
            acceptance_ref: label(acceptance_ref, limits.max_identity_bytes())?,
        })
    }
    /// 本次枚举的权威作用域。
    pub const fn authority_scope(self) -> &'a str {
        self.authority_scope
    }
    /// 已声明完整的事实键集合。
    pub const fn fact_keys(self) -> &'a [FactKeyRef<'a>] {
        self.fact_keys
    }
    /// 覆盖所依赖的快照。
    pub const fn dataset_snapshot(self) -> DatasetSnapshotRef<'a> {
        self.dataset_snapshot
    }
    /// 覆盖所依赖的知识模式。
    pub const fn knowledge_basis(self) -> KnowledgeBasis {
        self.knowledge_basis
    }
    /// 枚举截止点。
    pub const fn known_at(self) -> UnixTimeNs {
        self.known_at
    }
    /// 完整或未完成状态。
    pub const fn state(self) -> CoverageState {
        self.state
    }
    /// 候选枚举清单引用。
    pub const fn manifest_ref(self) -> &'a str {
        self.manifest_ref
    }
    /// 适配器身份与版本；本库不判定其是否受信。
    pub const fn adapter_ref(self) -> &'a str {
        self.adapter_ref
    }
    /// 适配器验收记录引用。
    pub const fn acceptance_ref(self) -> &'a str {
        self.acceptance_ref
    }
    /// 在每次调用时重新验证覆盖与本次查询绑定。
    ///
    /// # Errors
    ///
    /// 当覆盖状态未完整或覆盖与查询上下文绑定不一致时返回 [`PitError`]。
    pub fn validate_for(self, context: AsOfContext<'_>) -> Result<(), PitError> {
        if self.state != CoverageState::Complete {
            return Err(PitError::IncompleteCandidateSet);
        }
        if self.authority_scope != context.authority_scope()
            || self.dataset_snapshot != context.dataset_snapshot()
            || self.knowledge_basis != context.knowledge_basis()
            || self.known_at != context.known_at()
        {
            return Err(PitError::ContextMismatch);
        }
        Ok(())
    }
}
