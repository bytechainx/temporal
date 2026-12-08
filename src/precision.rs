use crate::{PrecisionError, TemporalError, UnixTimeNs};

/// 时间存储单位的分辨率，不表示采样准确度。
#[expect(
    clippy::exhaustive_enums,
    reason = "封闭时间分辨率枚举，调用方需穷尽匹配"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimePrecision {
    /// 整秒。
    Seconds,
    /// 整毫秒。
    Milliseconds,
    /// 整微秒。
    Microseconds,
    /// 纳秒。
    Nanoseconds,
}

impl TimePrecision {
    /// 每个存储单位包含的纳秒数。
    pub const fn nanos_per_unit(self) -> i64 {
        match self {
            Self::Seconds => 1_000_000_000,
            Self::Milliseconds => 1_000_000,
            Self::Microseconds => 1_000,
            Self::Nanoseconds => 1,
        }
    }
}

/// 纳秒转为较粗单位时的损失策略。
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PrecisionLossPolicy {
    /// 非整单位时拒绝转换。
    #[default]
    Reject,
    /// 向零截断。
    ExplicitTruncate,
    /// 向负无穷取整。
    ExplicitFloor,
}

/// 存储适配器声明的时间能力；声明本身不是读写证明。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeStorageCapabilities {
    /// 存储字段的声明分辨率。
    pub stored_precision: TimePrecision,
    /// 存储适配器是否声明已标准化为 UTC。
    pub utc_normalized: bool,
    /// 存储适配器是否声明无损保存完整纳秒范围。
    pub lossless_unix_ns: bool,
}

/// 将 POSIX epoch 纳秒换成指定存储单位。
///
/// # Errors
///
/// 当 `policy` 为 [`PrecisionLossPolicy::Reject`] 且 `unix_ns` 不是目标单位整倍数时返回 [`PrecisionError::PrecisionLoss`]。
pub fn unix_ns_to_stored(
    unix_ns: i64,
    precision: TimePrecision,
    policy: PrecisionLossPolicy,
) -> Result<i64, PrecisionError> {
    let scale = precision.nanos_per_unit();
    match policy {
        PrecisionLossPolicy::Reject => {
            if unix_ns % scale != 0 {
                return Err(PrecisionError::PrecisionLoss);
            }
            Ok(unix_ns / scale)
        }
        PrecisionLossPolicy::ExplicitTruncate => Ok(unix_ns / scale),
        PrecisionLossPolicy::ExplicitFloor => Ok(unix_ns.div_euclid(scale)),
    }
}

/// 将指定存储单位无损换回 POSIX epoch 纳秒。
///
/// # Errors
///
/// 换算为纳秒超出 `i64` 范围时返回 [`PrecisionError::Overflow`]。
pub fn stored_to_unix_ns(stored: i64, precision: TimePrecision) -> Result<i64, PrecisionError> {
    stored
        .checked_mul(precision.nanos_per_unit())
        .ok_or(PrecisionError::Overflow)
}

/// 按明确损失策略投影，再还原到纳秒单位。
///
/// # Errors
///
/// 精度损失被拒绝或还原回纳秒溢出时返回 [`PrecisionError`]。
pub fn quantize_unix_ns(
    unix_ns: i64,
    precision: TimePrecision,
    policy: PrecisionLossPolicy,
) -> Result<i64, PrecisionError> {
    let stored = unix_ns_to_stored(unix_ns, precision, policy)?;
    stored_to_unix_ns(stored, precision)
}

/// 先检查读回值对齐，再比较权威值的预期投影。
///
/// # Errors
///
/// 当读回值未按声明精度对齐、量化失败或与预期投影不一致时返回 [`PrecisionError`]。
pub fn verify_projection(
    authoritative_ns: i64,
    projected_ns: i64,
    precision: TimePrecision,
    policy: PrecisionLossPolicy,
) -> Result<(), PrecisionError> {
    if projected_ns % precision.nanos_per_unit() != 0 {
        return Err(PrecisionError::MisalignedProjection);
    }
    let expected = quantize_unix_ns(authoritative_ns, precision, policy)?;
    if projected_ns != expected {
        return Err(PrecisionError::ProjectionMismatch);
    }
    Ok(())
}

/// 仅检查适配器是否声明可无损保存纳秒值。
///
/// # Errors
///
/// 当 `capabilities.lossless_unix_ns` 为 `false` 时返回 [`PrecisionError::LosslessRequired`]。
pub fn require_lossless_unix_ns(
    capabilities: TimeStorageCapabilities,
) -> Result<(), PrecisionError> {
    if capabilities.lossless_unix_ns {
        Ok(())
    } else {
        Err(PrecisionError::LosslessRequired)
    }
}

/// 对强类型 [`UnixTimeNs`] 按明确损失策略执行精度量化并返回对齐后的 [`UnixTimeNs`]。
///
/// # Errors
///
/// 当目标精度会导致亚精度信息损失且策略为 [`PrecisionLossPolicy::Reject`]，或量化计算越界时返回 [`TemporalError`]。
pub fn quantize_time(
    ts: UnixTimeNs,
    precision: TimePrecision,
    policy: PrecisionLossPolicy,
) -> Result<UnixTimeNs, TemporalError> {
    let quantized = quantize_unix_ns(ts.as_unix_nanos(), precision, policy)?;
    Ok(UnixTimeNs::from_unix_nanos(quantized))
}

/// 要求强类型 [`UnixTimeNs`] 已按目标精度无损对齐，否则返回精度损失错误。
///
/// # Errors
///
/// 当 `ts` 未对齐到 `precision` 或计算越界时返回 [`TemporalError`]。
pub fn require_lossless_time(
    ts: UnixTimeNs,
    precision: TimePrecision,
) -> Result<UnixTimeNs, TemporalError> {
    quantize_time(ts, precision, PrecisionLossPolicy::Reject)
}
