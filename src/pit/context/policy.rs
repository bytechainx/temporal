//! 单次严格查询的资源界限、知识口径与不可变查询策略。

use crate::error::PitError;
use crate::model::TemporalProfile;

use super::label;

/// 单次严格查询的显式资源上限。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    identity_bytes: usize,
    evidence_per_version: usize,
    partitions: usize,
    candidates: usize,
    facts: usize,
    versions_per_fact: usize,
    chain_depth: usize,
    diagnostics: usize,
    working_bytes: usize,
}

impl ResourceLimits {
    /// 所有界限必须为正，调用方需在策略中固定其值。
    ///
    /// # Errors
    ///
    /// 当任意上限为 0 时返回 [`PitError::LimitExceeded`]。
    #[expect(
        clippy::too_many_arguments,
        reason = "冻结的公开构造器签名，参数对应九项显式资源上限"
    )]
    pub fn try_new(
        max_identity_bytes: usize,
        max_evidence_per_version: usize,
        max_partitions: usize,
        max_candidates: usize,
        max_facts: usize,
        max_versions_per_fact: usize,
        max_chain_depth: usize,
        max_diagnostics: usize,
        max_working_bytes: usize,
    ) -> Result<Self, PitError> {
        if [
            max_identity_bytes,
            max_evidence_per_version,
            max_partitions,
            max_candidates,
            max_facts,
            max_versions_per_fact,
            max_chain_depth,
            max_diagnostics,
            max_working_bytes,
        ]
        .contains(&0)
        {
            return Err(PitError::LimitExceeded);
        }
        Ok(Self {
            identity_bytes: max_identity_bytes,
            evidence_per_version: max_evidence_per_version,
            partitions: max_partitions,
            candidates: max_candidates,
            facts: max_facts,
            versions_per_fact: max_versions_per_fact,
            chain_depth: max_chain_depth,
            diagnostics: max_diagnostics,
            working_bytes: max_working_bytes,
        })
    }
    /// 单个身份或引用的最大字节数。
    pub const fn max_identity_bytes(self) -> usize {
        self.identity_bytes
    }
    /// 单版本每类证据的最大条数。
    pub const fn max_evidence_per_version(self) -> usize {
        self.evidence_per_version
    }
    /// 历史切片最多包含的分区数。
    pub const fn max_partitions(self) -> usize {
        self.partitions
    }
    /// 单次查询最多评估的版本数。
    pub const fn max_candidates(self) -> usize {
        self.candidates
    }
    /// 单次查询最多评估的完整事实键数。
    pub const fn max_facts(self) -> usize {
        self.facts
    }
    /// 单个完整事实最多评估的版本数。
    pub const fn max_versions_per_fact(self) -> usize {
        self.versions_per_fact
    }
    /// 单一修订链允许检查的最大深度。
    pub const fn max_chain_depth(self) -> usize {
        self.chain_depth
    }
    /// 管理诊断最多包含的条目数。
    pub const fn max_diagnostics(self) -> usize {
        self.diagnostics
    }
    /// 单次查询显式允许的工作内存字节数。
    pub const fn max_working_bytes(self) -> usize {
        self.working_bytes
    }
}

/// 来源历史知识或真实消费边界的历史知识。
#[expect(
    clippy::exhaustive_enums,
    reason = "二态封闭历史知识口径枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeBasis {
    /// 来源面向声明受众的历史发布知识。
    SourcePublishedAsOf,
    /// 指定消费边界历史实际可读的知识。
    SystemAsKnown,
}

/// 时间界限接受方式。
#[expect(
    clippy::exhaustive_enums,
    reason = "二态封闭证据时间界限接受策略枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceAcceptance {
    /// 只接受上下界同一时刻的声明。
    ExactOnly,
    /// 接受真实区间的保守上界。
    ConservativeBounds,
}

/// 查询范围：单事实或完整事实集合。
#[expect(
    clippy::exhaustive_enums,
    reason = "二态封闭查询输出范围枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputScope {
    /// 单个完整事实键。
    SingleFact,
    /// 一个权威作用域内的完整事实集合。
    AllFacts,
}

/// 本版允许的修订权威顺序模式。
#[expect(
    clippy::exhaustive_enums,
    reason = "二态封闭修订权威顺序策略枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionOrderPolicy {
    /// 来源认可的序号顺序。
    AuthoritativeSequence,
    /// 无分叉的单一前驱链。
    LinearSupersedes,
}

/// 已冻结的单次查询策略；严格错误行为不可降级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryPolicy<'a> {
    profile: TemporalProfile,
    evidence_acceptance: EvidenceAcceptance,
    revision_order: RevisionOrderPolicy,
    output_scope: OutputScope,
    policy_ref: &'a str,
    limits: ResourceLimits,
}

impl<'a> QueryPolicy<'a> {
    /// 固定 profile、证据模式、顺序模式、输出范围和全部资源上限。
    ///
    /// # Errors
    ///
    /// 当 `policy_ref` 为空或超出 `limits` 字节上限时返回 [`PitError`]。
    pub fn try_new(
        profile: TemporalProfile,
        evidence_acceptance: EvidenceAcceptance,
        revision_order: RevisionOrderPolicy,
        output_scope: OutputScope,
        policy_ref: &'a str,
        limits: ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            profile,
            evidence_acceptance,
            revision_order,
            output_scope,
            policy_ref: label(policy_ref, limits.max_identity_bytes())?,
            limits,
        })
    }
    /// 时间资料校验 profile。
    pub const fn profile(self) -> TemporalProfile {
        self.profile
    }
    /// 时间证据接受模式。
    pub const fn evidence_acceptance(self) -> EvidenceAcceptance {
        self.evidence_acceptance
    }
    /// 版本权威顺序模式。
    pub const fn revision_order(self) -> RevisionOrderPolicy {
        self.revision_order
    }
    /// 查询结果范围。
    pub const fn output_scope(self) -> OutputScope {
        self.output_scope
    }
    /// 完整策略内容及版本的稳定引用。
    pub const fn policy_ref(self) -> &'a str {
        self.policy_ref
    }
    /// 资源上限。
    pub const fn limits(self) -> ResourceLimits {
        self.limits
    }
}
