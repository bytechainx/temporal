//! 时间界限质量、三态时间可见性判定与外部证据验收引用。

use crate::error::PitError;
use crate::pit::context::{EvidenceAcceptance, ResourceLimits};
use crate::unix_time::UnixTimeNs;

use super::label;

/// 时间区间的质量说明；`Exact` 要求上下界同一时刻。
#[expect(
    clippy::exhaustive_enums,
    reason = "二态封闭时间精度质量枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeQuality {
    /// 调用方声明为同一精确时刻。
    Exact,
    /// 单侧或双侧保守时间界限。
    Bounded,
}

/// 截止点相对可用时刻的三态判断。
#[expect(
    clippy::exhaustive_enums,
    reason = "三态封闭时间可见性判定枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeDecision {
    /// 按已接受输入判定为不晚于截止点可用。
    ProvenByCutoff,
    /// 按已接受输入判定为晚于截止点才可能可用。
    NotYetVisible,
    /// 时间证据不足或跨越截止点。
    Indeterminate,
}

/// 来源证明的最早与最晚可用时间；两个边界可以独立缺失。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeBounds<'a> {
    earliest_possible: Option<UnixTimeNs>,
    definitely_available_by: Option<UnixTimeNs>,
    quality: TimeQuality,
    quality_ref: &'a str,
}

impl<'a> TimeBounds<'a> {
    /// 检查区间顺序与质量声明，不证明原始证据真实。
    ///
    /// # Errors
    ///
    /// 当引用为空或超限、上下界倒置或 `Exact` 质量上下界不等时返回 [`PitError`]。
    pub fn try_new(
        lower: Option<UnixTimeNs>,
        upper: Option<UnixTimeNs>,
        quality: TimeQuality,
        quality_ref: &'a str,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        label(quality_ref, limits)?;
        if lower.zip(upper).is_some_and(|(start, end)| start > end) {
            return Err(PitError::EvidenceMismatch);
        }
        if quality == TimeQuality::Exact && (lower.is_none() || lower != upper) {
            return Err(PitError::EvidenceMismatch);
        }
        Ok(Self {
            earliest_possible: lower,
            definitely_available_by: upper,
            quality,
            quality_ref,
        })
    }

    /// 最早可能已可用的时刻。
    pub const fn earliest_possible(self) -> Option<UnixTimeNs> {
        self.earliest_possible
    }
    /// 可保守确认已可用的时刻。
    pub const fn definitely_available_by(self) -> Option<UnixTimeNs> {
        self.definitely_available_by
    }
    /// 证据精度分类。
    pub const fn quality(self) -> TimeQuality {
        self.quality
    }
    /// 精度、误差与提取合同引用。
    pub const fn quality_ref(self) -> &'a str {
        self.quality_ref
    }
    /// 只判断时间维度；证据作用域和快照由调用方另行检查。
    pub fn at(self, cutoff: UnixTimeNs, acceptance: EvidenceAcceptance) -> TimeDecision {
        if self.earliest_possible.is_some_and(|lower| lower > cutoff) {
            return TimeDecision::NotYetVisible;
        }
        if self
            .definitely_available_by
            .is_some_and(|upper| upper <= cutoff)
            && (acceptance == EvidenceAcceptance::ConservativeBounds
                || self.quality == TimeQuality::Exact)
        {
            return TimeDecision::ProvenByCutoff;
        }
        TimeDecision::Indeterminate
    }
}

/// 外部受信证据入口的验收记录引用；本库仅验证结构与绑定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvidenceProofRef<'a> {
    evidence_id: &'a str,
    schema_version: &'a str,
    extractor_version: &'a str,
    raw_evidence_ref: &'a str,
    acceptance_ref: &'a str,
}

impl<'a> EvidenceProofRef<'a> {
    /// 构造一个指向外部验收记录的结构引用；本库不登记、不验收、不核验被指向的记录。任意字符串不自动构成可信证明。
    ///
    /// # Errors
    ///
    /// 当任意引用字段为空或超出 `limits` 字节上限时返回 [`PitError`]。
    pub fn try_new(
        evidence_id: &'a str,
        schema_version: &'a str,
        extractor_version: &'a str,
        raw_evidence_ref: &'a str,
        acceptance_ref: &'a str,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            evidence_id: label(evidence_id, limits)?,
            schema_version: label(schema_version, limits)?,
            extractor_version: label(extractor_version, limits)?,
            raw_evidence_ref: label(raw_evidence_ref, limits)?,
            acceptance_ref: label(acceptance_ref, limits)?,
        })
    }

    /// 证据唯一身份。
    pub const fn evidence_id(self) -> &'a str {
        self.evidence_id
    }
    /// 证据 schema 版本。
    pub const fn schema_version(self) -> &'a str {
        self.schema_version
    }
    /// 证据提取器版本。
    pub const fn extractor_version(self) -> &'a str {
        self.extractor_version
    }
    /// 不可变原始证据引用。
    pub const fn raw_evidence_ref(self) -> &'a str {
        self.raw_evidence_ref
    }
    /// 外部受信入口的验收记录引用。
    pub const fn acceptance_ref(self) -> &'a str {
        self.acceptance_ref
    }
}
