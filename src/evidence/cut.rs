//! 不可变数据集快照、分区可读前沿与历史知识切片声明。

use crate::error::PitError;
use crate::pit::context::ResourceLimits;
use crate::unix_time::UnixTimeNs;

use super::label;
use super::records::SystemVisibilityEvidenceRef;

/// 固定来源版本、元数据与证据集合的不可变快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatasetSnapshotRef<'a> {
    id: &'a str,
    manifest_ref: &'a str,
    schema_version: &'a str,
}

impl<'a> DatasetSnapshotRef<'a> {
    /// 检查快照身份及不可变清单引用。
    ///
    /// # Errors
    ///
    /// 当任意引用字段为空或超出 `limits` 字节上限时返回 [`PitError`]。
    pub fn try_new(
        id: &'a str,
        manifest_ref: &'a str,
        schema_version: &'a str,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            id: label(id, limits)?,
            manifest_ref: label(manifest_ref, limits)?,
            schema_version: label(schema_version, limits)?,
        })
    }
    /// 快照身份。
    pub const fn id(self) -> &'a str {
        self.id
    }
    /// 不可变清单引用。
    pub const fn manifest_ref(self) -> &'a str {
        self.manifest_ref
    }
    /// 快照 schema 版本。
    pub const fn schema_version(self) -> &'a str {
        self.schema_version
    }
}

/// 某日志代次和分区的包含式可读前沿。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutPartitionRef<'a> {
    partition: &'a str,
    log_epoch: &'a str,
    inclusive_frontier: u64,
}

impl<'a> CutPartitionRef<'a> {
    /// 构造具名分区的历史可读前沿。
    ///
    /// # Errors
    ///
    /// 当分区名或日志代次为空或超出 `limits` 字节上限时返回 [`PitError`]。
    pub fn try_new(
        partition: &'a str,
        log_epoch: &'a str,
        inclusive_frontier: u64,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            partition: label(partition, limits)?,
            log_epoch: label(log_epoch, limits)?,
            inclusive_frontier,
        })
    }
    /// 分区名称。
    pub const fn partition(self) -> &'a str {
        self.partition
    }
    /// 日志代次。
    pub const fn log_epoch(self) -> &'a str {
        self.log_epoch
    }
    /// 可读事件的包含式前沿。
    pub const fn inclusive_frontier(self) -> u64 {
        self.inclusive_frontier
    }
}

/// 历史决策边界固定的可读事件集合声明。
#[derive(Debug, Clone, Copy)]
pub struct SystemKnowledgeCutRef<'a> {
    boundary_id: &'a str,
    boundary_epoch: &'a str,
    cut_id: &'a str,
    manifest_ref: &'a str,
    known_at: UnixTimeNs,
    known_at_binding_ref: &'a str,
    partitions: &'a [CutPartitionRef<'a>],
    consistency_policy_ref: &'a str,
    evidence_snapshot_ref: &'a str,
}

impl<'a> SystemKnowledgeCutRef<'a> {
    /// 检查切片各作用域、引用字段、分区唯一性及资源界限。
    ///
    /// # Errors
    ///
    /// 当分区数或工作内存超限、分区重复或代次不一致、或引用字段非法时返回 [`PitError`]。
    #[expect(
        clippy::too_many_arguments,
        reason = "冻结的公开构造器签名，参数对应规范必需字段"
    )]
    pub fn try_new(
        boundary_id: &'a str,
        boundary_epoch: &'a str,
        cut_id: &'a str,
        manifest_ref: &'a str,
        known_at: UnixTimeNs,
        known_at_binding_ref: &'a str,
        partitions: &'a [CutPartitionRef<'a>],
        consistency_policy_ref: &'a str,
        evidence_snapshot_ref: &'a str,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        if partitions.len() > limits.max_partitions() {
            return Err(PitError::LimitExceeded);
        }
        let working_bytes = partitions
            .len()
            .checked_mul(std::mem::size_of::<&str>())
            .ok_or(PitError::LimitExceeded)?;
        if working_bytes > limits.max_working_bytes() {
            return Err(PitError::LimitExceeded);
        }
        let mut names = Vec::new();
        names
            .try_reserve_exact(partitions.len())
            .map_err(|_| PitError::ResourceUnavailable)?;
        for item in partitions {
            if item.log_epoch != boundary_epoch {
                return Err(PitError::UnprovenSystemCut);
            }
            names.push(item.partition);
        }
        names.sort_unstable();
        if names.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(PitError::UnprovenSystemCut);
        }
        Ok(Self {
            boundary_id: label(boundary_id, limits)?,
            boundary_epoch: label(boundary_epoch, limits)?,
            cut_id: label(cut_id, limits)?,
            manifest_ref: label(manifest_ref, limits)?,
            known_at,
            known_at_binding_ref: label(known_at_binding_ref, limits)?,
            partitions,
            consistency_policy_ref: label(consistency_policy_ref, limits)?,
            evidence_snapshot_ref: label(evidence_snapshot_ref, limits)?,
        })
    }
    /// 目标消费者边界。
    pub const fn boundary_id(self) -> &'a str {
        self.boundary_id
    }
    /// 边界代次。
    pub const fn boundary_epoch(self) -> &'a str {
        self.boundary_epoch
    }
    /// 切片身份。
    pub const fn cut_id(self) -> &'a str {
        self.cut_id
    }
    /// 不可变切片清单引用。
    pub const fn manifest_ref(self) -> &'a str {
        self.manifest_ref
    }
    /// 由外部证据绑定的查询截止点。
    pub const fn known_at(self) -> UnixTimeNs {
        self.known_at
    }
    /// 截止点绑定的外部引用；本库不核验该引用指向的内容。
    pub const fn known_at_binding_ref(self) -> &'a str {
        self.known_at_binding_ref
    }
    /// 具名分区的可读前沿。
    pub const fn partitions(self) -> &'a [CutPartitionRef<'a>] {
        self.partitions
    }
    /// 一致性策略版本引用。
    pub const fn consistency_policy_ref(self) -> &'a str {
        self.consistency_policy_ref
    }
    /// 此历史切片的证据集合引用。
    pub const fn evidence_snapshot_ref(self) -> &'a str {
        self.evidence_snapshot_ref
    }
    /// 判断事件是否属于同一边界、代次、分区及截止点的历史可读集合。
    ///
    /// # Errors
    ///
    /// 当事件或查询边界、代次、截止点与当前切片不匹配时返回 [`PitError::UnprovenSystemCut`]。
    pub fn contains(
        self,
        event: SystemVisibilityEvidenceRef<'_>,
        boundary: &str,
        known_at: UnixTimeNs,
    ) -> Result<bool, PitError> {
        if boundary != self.boundary_id
            || known_at != self.known_at
            || event.consumer_boundary() != self.boundary_id
            || event.log_epoch() != self.boundary_epoch
        {
            return Err(PitError::UnprovenSystemCut);
        }
        Ok(self.partitions.iter().any(|part| {
            part.partition == event.partition()
                && part.log_epoch == event.log_epoch()
                && event.cursor() <= part.inclusive_frontier
        }))
    }
}
