//! 来源发布、接收边界与消费边界的可见性证据记录。

use crate::error::PitError;
use crate::pit::context::ResourceLimits;
use crate::revision::FactVersionIdRef;

use super::bounds::{EvidenceProofRef, TimeBounds};
use super::label;

/// 来源实际发布且面向特定受众的证据。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceVisibilityEvidenceRef<'a> {
    version: FactVersionIdRef<'a>,
    source_scope: &'a str,
    bounds: TimeBounds<'a>,
    proof: EvidenceProofRef<'a>,
}

impl<'a> SourceVisibilityEvidenceRef<'a> {
    /// 将来源作用域、版本内容及发布界限绑定在一条证据上。
    ///
    /// # Errors
    ///
    /// 当 `source_scope` 为空或超出 `limits` 字节上限时返回 [`PitError`]。
    pub fn try_new(
        version: FactVersionIdRef<'a>,
        source_scope: &'a str,
        bounds: TimeBounds<'a>,
        proof: EvidenceProofRef<'a>,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            version,
            source_scope: label(source_scope, limits)?,
            bounds,
            proof,
        })
    }
    /// 当前规范化版本身份。
    pub const fn version(self) -> FactVersionIdRef<'a> {
        self.version
    }
    /// 来源及受众作用域。
    pub const fn source_scope(self) -> &'a str {
        self.source_scope
    }
    /// 适配器声明并已验收的实际发布界限。
    pub const fn bounds(self) -> TimeBounds<'a> {
        self.bounds
    }
    /// 外部验收记录引用；本库不验证该记录。
    pub const fn proof(self) -> EvidenceProofRef<'a> {
        self.proof
    }
}

/// 实际接收事件，不自动证明消费边界已可读取。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceiptEvidenceRef<'a> {
    version: FactVersionIdRef<'a>,
    receiver_boundary: &'a str,
    receiver_epoch: &'a str,
    receipt_id: &'a str,
    received_bounds: TimeBounds<'a>,
    proof: EvidenceProofRef<'a>,
}

impl<'a> ReceiptEvidenceRef<'a> {
    /// 绑定接收边界、代次、独立事件身份与版本。
    ///
    /// # Errors
    ///
    /// 当任意标识字段为空或超出 `limits` 字节上限时返回 [`PitError`]。
    pub fn try_new(
        version: FactVersionIdRef<'a>,
        receiver_boundary: &'a str,
        receiver_epoch: &'a str,
        receipt_id: &'a str,
        received_bounds: TimeBounds<'a>,
        proof: EvidenceProofRef<'a>,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            version,
            receiver_boundary: label(receiver_boundary, limits)?,
            receiver_epoch: label(receiver_epoch, limits)?,
            receipt_id: label(receipt_id, limits)?,
            received_bounds,
            proof,
        })
    }
    /// 当前规范化版本身份。
    pub const fn version(self) -> FactVersionIdRef<'a> {
        self.version
    }
    /// 接收边界。
    pub const fn receiver_boundary(self) -> &'a str {
        self.receiver_boundary
    }
    /// 接收代次。
    pub const fn receiver_epoch(self) -> &'a str {
        self.receiver_epoch
    }
    /// 此次独立接收事件身份。
    pub const fn receipt_id(self) -> &'a str {
        self.receipt_id
    }
    /// 接收采样时间界限。
    pub const fn received_bounds(self) -> TimeBounds<'a> {
        self.received_bounds
    }
    /// 外部验收记录引用；本库不验证该记录。
    pub const fn proof(self) -> EvidenceProofRef<'a> {
        self.proof
    }
}

/// 消费边界实际允许读取当前版本的独立事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemVisibilityEvidenceRef<'a> {
    version: FactVersionIdRef<'a>,
    consumer_boundary: &'a str,
    log_epoch: &'a str,
    event_id: &'a str,
    receiver_boundary: &'a str,
    receiver_epoch: &'a str,
    receipt_id: &'a str,
    partition: &'a str,
    cursor: u64,
    bounds: TimeBounds<'a>,
    proof: EvidenceProofRef<'a>,
}

impl<'a> SystemVisibilityEvidenceRef<'a> {
    /// 绑定消费边界、日志代次、接收引用、游标与可读时间。
    ///
    /// # Errors
    ///
    /// 当任意标识字段为空或超出 `limits` 字节上限时返回 [`PitError`]。
    #[expect(
        clippy::too_many_arguments,
        reason = "冻结的公开构造器签名，参数对应规范必需字段"
    )]
    pub fn try_new(
        version: FactVersionIdRef<'a>,
        consumer_boundary: &'a str,
        log_epoch: &'a str,
        event_id: &'a str,
        receiver_boundary: &'a str,
        receiver_epoch: &'a str,
        receipt_id: &'a str,
        partition: &'a str,
        cursor: u64,
        bounds: TimeBounds<'a>,
        proof: EvidenceProofRef<'a>,
        limits: &ResourceLimits,
    ) -> Result<Self, PitError> {
        Ok(Self {
            version,
            consumer_boundary: label(consumer_boundary, limits)?,
            log_epoch: label(log_epoch, limits)?,
            event_id: label(event_id, limits)?,
            receiver_boundary: label(receiver_boundary, limits)?,
            receiver_epoch: label(receiver_epoch, limits)?,
            receipt_id: label(receipt_id, limits)?,
            partition: label(partition, limits)?,
            cursor,
            bounds,
            proof,
        })
    }
    /// 当前规范化版本身份。
    pub const fn version(self) -> FactVersionIdRef<'a> {
        self.version
    }
    /// 目标消费者可读边界。
    pub const fn consumer_boundary(self) -> &'a str {
        self.consumer_boundary
    }
    /// 日志或进程代次。
    pub const fn log_epoch(self) -> &'a str {
        self.log_epoch
    }
    /// 独立可读事件身份。
    pub const fn event_id(self) -> &'a str {
        self.event_id
    }
    /// 被引用接收事件的接收边界。
    pub const fn receiver_boundary(self) -> &'a str {
        self.receiver_boundary
    }
    /// 被引用接收事件的接收代次。
    pub const fn receiver_epoch(self) -> &'a str {
        self.receiver_epoch
    }
    /// 所绑定的接收事件身份。
    pub const fn receipt_id(self) -> &'a str {
        self.receipt_id
    }
    /// 事件所在分区。
    pub const fn partition(self) -> &'a str {
        self.partition
    }
    /// 在代次和分区内的可读事件序号。
    pub const fn cursor(self) -> u64 {
        self.cursor
    }
    /// 消费者可用时间界限。
    pub const fn bounds(self) -> TimeBounds<'a> {
        self.bounds
    }
    /// 外部验收记录引用；本库不验证该记录。
    pub const fn proof(self) -> EvidenceProofRef<'a> {
        self.proof
    }
}
