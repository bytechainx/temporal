//! 完整候选覆盖下的严格事实修订选择。

mod engine;
mod evidence_identity;
mod group;
mod limits;

use crate::error::PitError;
use crate::evidence::{
    ReceiptEvidenceRef, SourceVisibilityEvidenceRef, SystemVisibilityEvidenceRef,
};
use crate::pit::context::{AsOfContext, CandidateCoverageRef, OutputScope};
use crate::revision::{
    FactKeyRef, FactVersionIdRef, FactVersionRef, PayloadRef, RevisionOperation,
};

pub(super) use limits::{validate_query_limits, validate_version_limits};

/// 仅含决策安全字段的证据引用。
#[derive(Debug, Clone, Copy)]
pub struct SelectedEvidenceRef<'a> {
    /// 来源实际发布证据。
    pub source: Option<SourceVisibilityEvidenceRef<'a>>,
    /// 历史切片中的接收证据。
    pub receipt: Option<ReceiptEvidenceRef<'a>>,
    /// 历史切片中的消费可读证据。
    pub system: Option<SystemVisibilityEvidenceRef<'a>>,
}

/// 单事实严格查询的结果。
#[expect(
    clippy::exhaustive_enums,
    reason = "三态封闭选版结果枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy)]
pub enum FactOutcome<'a> {
    /// 当前可见且未撤回的完整版本。
    Selected {
        /// 选中的完整版本身份。
        version: FactVersionIdRef<'a>,
        /// 调用方声明的操作类型。
        operation: RevisionOperation,
        /// 完整不可变载荷引用。
        payload: PayloadRef<'a>,
        /// 本次选择所引用的可见性证据引用。
        evidence: SelectedEvidenceRef<'a>,
    },
    /// 当前可见的最高权威修订是撤回。
    Withdrawn {
        /// 撤回修订身份。
        version: FactVersionIdRef<'a>,
        /// 本次选择所引用的撤回可见性证据引用。
        evidence: SelectedEvidenceRef<'a>,
    },
    /// 完整覆盖内没有可见版本；不暴露未来候选。
    NoVisibleVersion {
        /// 请求的权威作用域。
        authority_scope: &'a str,
        /// 请求的完整事实键。
        fact_key: FactKeyRef<'a>,
    },
}

/// 一次批量查询的完整候选与覆盖声明（由适配器声明）。
#[derive(Debug, Clone, Copy)]
pub struct QueryInputRef<'a> {
    /// 当前快照中的候选版本。
    pub candidates: &'a [FactVersionRef<'a>],
    /// 由适配器声明的完整覆盖。
    pub coverage: CandidateCoverageRef<'a>,
}

/// 按完整事实键的规范字节顺序返回的严格结果。
#[derive(Debug, Clone)]
pub struct PitResult<'a> {
    /// 每个已声明事实的确定性结果。
    pub outcomes: Vec<FactOutcome<'a>>,
    /// 决策安全的复现上下文与输入覆盖声明引用。
    pub manifest: PitManifestRef<'a>,
}

/// 复现本次历史选择所需的只读清单；所选版本和证据位于结果中。
#[derive(Debug, Clone, Copy)]
pub struct PitManifestRef<'a> {
    /// 包含 snapshot、知识模式、截止点、cut、策略和 schema 的完整上下文。
    pub context: AsOfContext<'a>,
    /// 候选枚举器的覆盖清单引用。
    pub coverage_manifest_ref: &'a str,
    /// 适配器身份和版本引用；本库不判定其是否受信。
    pub coverage_adapter_ref: &'a str,
    /// 覆盖验收记录引用。
    pub coverage_acceptance_ref: &'a str,
}

/// 单一完整事实键的严格 PIT 选版。
///
/// # Errors
///
/// 当查询上下文、覆盖声明、证据绑定、修订顺序或资源界限校验失败时返回 [`PitError`]。
pub fn select_fact_as_of<'a>(
    candidates: &'a [FactVersionRef<'a>],
    coverage: CandidateCoverageRef<'a>,
    context: AsOfContext<'a>,
) -> Result<FactOutcome<'a>, PitError> {
    if context.policy().output_scope() != OutputScope::SingleFact || coverage.fact_keys().len() != 1
    {
        return Err(PitError::ContextMismatch);
    }
    let result = engine::select_impl(
        QueryInputRef {
            candidates,
            coverage,
        },
        &context,
    )?;
    result
        .outcomes
        .into_iter()
        .next()
        .ok_or(PitError::IncompleteCandidateSet)
}

/// 单一权威作用域内所有声明事实的严格 PIT 选版。
///
/// # Errors
///
/// 当查询上下文、覆盖声明、证据绑定、修订顺序或资源界限校验失败时返回 [`PitError`]。
pub fn select_facts_as_of<'a>(
    input: QueryInputRef<'a>,
    context: AsOfContext<'a>,
) -> Result<PitResult<'a>, PitError> {
    if context.policy().output_scope() != OutputScope::AllFacts {
        return Err(PitError::ContextMismatch);
    }
    engine::select_impl(input, &context)
}

/// 一个事实级失败：失败归属于声明的事实键，调用方必须检查后再使用结果。
#[derive(Debug, Clone, Copy)]
pub struct FactFailureRef<'a> {
    /// 失败事实的完整键。
    pub fact_key: FactKeyRef<'a>,
    /// 该事实组内首个确定性失败原因。
    pub error: PitError,
}

/// 允许事实级失败的批量 PIT 结果；`failures` 非空即结果不完整。
#[derive(Debug, Clone)]
pub struct PitPartialResult<'a> {
    /// 成功组的确定性结果，按事实键规范序排列。
    pub outcomes: Vec<FactOutcome<'a>>,
    /// 失败组的事实键与首个失败原因，按事实键规范序排列。
    pub failures: Vec<FactFailureRef<'a>>,
    /// 决策安全的复现上下文与输入覆盖声明引用。
    pub manifest: PitManifestRef<'a>,
}

/// 单一权威作用域内所有声明事实的宽松 PIT 选版。
///
/// 与 [`select_facts_as_of`] 的差别只在失败粒度：可归属于单个事实键的
/// 错误进入 `failures`，其余事实照常选版；查询级错误（覆盖声明、资源
/// 上限、证据身份去重等）仍整体返回 `Err`。`failures` 非空表示结果
/// 不完整，调用方不得把 `outcomes` 当作全量答案。
///
/// # Errors
///
/// 当输出范围不是 `AllFacts` 或发生查询级校验失败（覆盖声明、资源上限、证据身份去重等）时返回 [`PitError`]。
pub fn select_facts_as_of_partial<'a>(
    input: QueryInputRef<'a>,
    context: AsOfContext<'a>,
) -> Result<PitPartialResult<'a>, PitError> {
    if context.policy().output_scope() != OutputScope::AllFacts {
        return Err(PitError::ContextMismatch);
    }
    engine::select_impl_partial(input, &context)
}
