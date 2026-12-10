//! 显式知识截止点与作用域绑定的历史查询上下文。

use crate::error::PitError;
use crate::evidence::{DatasetSnapshotRef, SystemKnowledgeCutRef};
use crate::model::TemporalProfile;
use crate::unix_time::UnixTimeNs;

use super::label;
use super::policy::{KnowledgeBasis, QueryPolicy};

/// 构造历史知识查询的全部必要输入。
#[derive(Debug, Clone, Copy)]
pub struct AsOfContextParts<'a> {
    /// 知识截止点。
    pub known_at: UnixTimeNs,
    /// 来源或系统历史知识模式。
    pub knowledge_basis: KnowledgeBasis,
    /// 唯一版本权威作用域。
    pub authority_scope: &'a str,
    /// 来源视图必需的发布受众范围。
    pub source_scope: Option<&'a str>,
    /// 系统视图必需的消费边界。
    pub consumer_boundary: Option<&'a str>,
    /// 不可变输入快照。
    pub dataset_snapshot: DatasetSnapshotRef<'a>,
    /// 系统视图必需的历史知识切片。
    pub system_cut: Option<SystemKnowledgeCutRef<'a>>,
    /// 已冻结的查询策略。
    pub policy: QueryPolicy<'a>,
    /// 完整事实键 schema 版本。
    pub fact_schema_ref: &'a str,
    /// 事实版本身份 schema 版本。
    pub version_schema_ref: &'a str,
    /// 证据 schema 版本。
    pub evidence_schema_ref: &'a str,
    /// 转换、日历与提取解释合同引用。
    pub interpretation_ref: &'a str,
}

/// 不允许隐式切换知识模式或改取最新数据的查询上下文。
#[derive(Debug, Clone, Copy)]
pub struct AsOfContext<'a>(AsOfContextParts<'a>);

impl<'a> AsOfContext<'a> {
    /// 校验模式所需边界、快照、cut 和全部合同引用。
    ///
    /// # Errors
    ///
    /// 当模式必需字段缺失或冲突、切片未证明或引用超出资源上限时返回 [`PitError`]。
    pub fn try_new(parts: AsOfContextParts<'a>) -> Result<Self, PitError> {
        let max = parts.policy.limits().max_identity_bytes();
        label(parts.authority_scope, max)?;
        label(parts.fact_schema_ref, max)?;
        label(parts.version_schema_ref, max)?;
        label(parts.evidence_schema_ref, max)?;
        label(parts.interpretation_ref, max)?;
        for value in [
            parts.dataset_snapshot.id(),
            parts.dataset_snapshot.manifest_ref(),
            parts.dataset_snapshot.schema_version(),
        ] {
            label(value, max)?;
        }
        match parts.knowledge_basis {
            KnowledgeBasis::SourcePublishedAsOf => {
                label(parts.source_scope.ok_or(PitError::ContextMismatch)?, max)?;
                if parts.consumer_boundary.is_some() || parts.system_cut.is_some() {
                    return Err(PitError::ContextMismatch);
                }
            }
            KnowledgeBasis::SystemAsKnown => {
                let boundary = label(
                    parts.consumer_boundary.ok_or(PitError::ContextMismatch)?,
                    max,
                )?;
                if matches!(
                    parts.policy.profile(),
                    TemporalProfile::PublishedObservation
                        | TemporalProfile::Announcement
                        | TemporalProfile::DerivedRecord
                ) && parts.source_scope.is_none()
                {
                    return Err(PitError::ContextMismatch);
                }
                if let Some(scope) = parts.source_scope {
                    label(scope, max)?;
                }
                let cut = parts.system_cut.ok_or(PitError::UnprovenSystemCut)?;
                if cut.boundary_id() != boundary || cut.known_at() != parts.known_at {
                    return Err(PitError::UnprovenSystemCut);
                }
                if cut.partitions().len() > parts.policy.limits().max_partitions() {
                    return Err(PitError::LimitExceeded);
                }
                for value in [
                    cut.boundary_epoch(),
                    cut.cut_id(),
                    cut.manifest_ref(),
                    cut.known_at_binding_ref(),
                    cut.consistency_policy_ref(),
                    cut.evidence_snapshot_ref(),
                ] {
                    label(value, max)?;
                }
                for partition in cut.partitions() {
                    label(partition.partition(), max)?;
                    label(partition.log_epoch(), max)?;
                }
            }
        }
        Ok(Self(parts))
    }
    /// 知识截止点；包含声明为同一精确时刻的时点。
    pub const fn known_at(self) -> UnixTimeNs {
        self.0.known_at
    }
    /// 来源或系统历史知识模式。
    pub const fn knowledge_basis(self) -> KnowledgeBasis {
        self.0.knowledge_basis
    }
    /// 唯一版本权威作用域。
    pub const fn authority_scope(self) -> &'a str {
        self.0.authority_scope
    }
    /// 来源及发布受众作用域。
    pub const fn source_scope(self) -> Option<&'a str> {
        self.0.source_scope
    }
    /// 系统目标消费边界。
    pub const fn consumer_boundary(self) -> Option<&'a str> {
        self.0.consumer_boundary
    }
    /// 固定输入快照。
    pub const fn dataset_snapshot(self) -> DatasetSnapshotRef<'a> {
        self.0.dataset_snapshot
    }
    /// 历史消费知识切片。
    pub const fn system_cut(self) -> Option<SystemKnowledgeCutRef<'a>> {
        self.0.system_cut
    }
    /// 不可变查询策略。
    pub const fn policy(self) -> QueryPolicy<'a> {
        self.0.policy
    }
    /// 产品完整键 schema。
    pub const fn fact_schema_ref(self) -> &'a str {
        self.0.fact_schema_ref
    }
    /// 版本身份 schema。
    pub const fn version_schema_ref(self) -> &'a str {
        self.0.version_schema_ref
    }
    /// 证据 schema。
    pub const fn evidence_schema_ref(self) -> &'a str {
        self.0.evidence_schema_ref
    }
    /// 转换、时区及提取解释合同。
    pub const fn interpretation_ref(self) -> &'a str {
        self.0.interpretation_ref
    }
}
