#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "集成测试允许断言式 unwrap/expect"
)]
//! 类型统一 Wave 1 一致性测试：`CivilDate` Display/FromStr、`UnixTimeNs` 显式精确/floor 转换与 `precision` 强类型包装。

use std::str::FromStr;

use temporal::{
    CivilDate, PrecisionError, PrecisionLossPolicy, TemporalError, TimeError, TimePrecision,
    UnixTimeNs, quantize_time, require_lossless_time,
};

#[test]
fn civil_date_display_and_from_str_roundtrip() {
    for (year, month, day, expected) in [
        (1, 1, 1, "0001-01-01"),
        (42, 7, 9, "0042-07-09"),
        (1776, 7, 4, "1776-07-04"),
        (1900, 1, 1, "1900-01-01"),
        (2000, 2, 29, "2000-02-29"),
        (2024, 2, 29, "2024-02-29"),
        (9999, 12, 31, "9999-12-31"),
    ] {
        let date = CivilDate::try_new(year, month, day).unwrap();
        assert_eq!(date.to_string(), expected);
        let parsed = CivilDate::from_str(expected).unwrap();
        assert_eq!(parsed, date);
    }
}

#[test]
fn civil_date_from_str_rejects_invalid_calendar_and_format() {
    for bad in [
        "",
        "0000-01-01",
        "1900-02-29",
        "2026-02-29",
        "2026-04-31",
        "2026-00-10",
        "2026-13-01",
        "2026-01-00",
        "2026-01-32",
        "2026-2-09",
        "2026-02-9",
        "26-02-09",
        "2026/02/09",
        " 2026-02-09",
        "2026-02-09 ",
        "+2026-02-09",
        "2026-02-0a",
        "2026-02-09T00:00:00Z",
    ] {
        assert_eq!(
            CivilDate::from_str(bad),
            Err(TemporalError::InvalidDate),
            "CivilDate::from_str 应拒绝 {bad:?}"
        );
    }
}

#[test]
fn unix_time_ns_exact_and_floor_conversions_across_negative_and_boundaries() {
    // 0 (UNIX_EPOCH)
    assert_eq!(UnixTimeNs::UNIX_EPOCH.to_unix_millis_exact(), Some(0));
    assert_eq!(UnixTimeNs::UNIX_EPOCH.to_unix_micros_exact(), Some(0));
    assert_eq!(UnixTimeNs::UNIX_EPOCH.to_unix_seconds_exact(), Some(0));
    assert_eq!(UnixTimeNs::UNIX_EPOCH.to_unix_millis_floor(), 0);

    // 整秒、整毫秒、整微秒（正/负）
    let sec_pos = UnixTimeNs::try_from_unix_seconds(1_700_000_000).unwrap();
    assert_eq!(sec_pos.to_unix_seconds_exact(), Some(1_700_000_000));
    assert_eq!(sec_pos.to_unix_millis_exact(), Some(1_700_000_000_000));
    assert_eq!(sec_pos.to_unix_micros_exact(), Some(1_700_000_000_000_000));
    assert_eq!(sec_pos.to_unix_millis_floor(), 1_700_000_000_000);

    let sec_neg = UnixTimeNs::try_from_unix_seconds(-3_600).unwrap();
    assert_eq!(sec_neg.to_unix_seconds_exact(), Some(-3_600));
    assert_eq!(sec_neg.to_unix_millis_exact(), Some(-3_600_000));
    assert_eq!(sec_neg.to_unix_micros_exact(), Some(-3_600_000_000));
    assert_eq!(sec_neg.to_unix_millis_floor(), -3_600_000);

    // 非整单位：exact 返回 None，禁止静默截断
    let sub_us = UnixTimeNs::from_unix_nanos(1_000_001);
    assert_eq!(sub_us.to_unix_seconds_exact(), None);
    assert_eq!(sub_us.to_unix_millis_exact(), None);
    assert_eq!(sub_us.to_unix_micros_exact(), None);
    assert_eq!(sub_us.to_unix_millis_floor(), 1);

    let only_us = UnixTimeNs::try_from_unix_micros(1_234).unwrap();
    assert_eq!(only_us.to_unix_micros_exact(), Some(1_234));
    assert_eq!(only_us.to_unix_millis_exact(), None);
    assert_eq!(only_us.to_unix_seconds_exact(), None);
    assert_eq!(only_us.to_unix_millis_floor(), 1);

    // 负 epoch floor：div_euclid 向负无穷取整，区别于向零截断
    assert_eq!(UnixTimeNs::from_unix_nanos(-1).to_unix_millis_exact(), None);
    assert_eq!(UnixTimeNs::from_unix_nanos(-1).to_unix_micros_exact(), None);
    assert_eq!(
        UnixTimeNs::from_unix_nanos(-1).to_unix_seconds_exact(),
        None
    );
    assert_eq!(UnixTimeNs::from_unix_nanos(-1).to_unix_millis_floor(), -1);
    assert_eq!(
        UnixTimeNs::from_unix_nanos(-1_000_000).to_unix_millis_exact(),
        Some(-1)
    );
    assert_eq!(
        UnixTimeNs::from_unix_nanos(-1_000_000).to_unix_millis_floor(),
        -1
    );
    assert_eq!(
        UnixTimeNs::from_unix_nanos(-1_000_001).to_unix_millis_exact(),
        None
    );
    assert_eq!(
        UnixTimeNs::from_unix_nanos(-1_000_001).to_unix_millis_floor(),
        -2
    );

    // 极值与构造溢出
    assert_eq!(UnixTimeNs::MIN.to_unix_millis_exact(), None);
    assert_eq!(UnixTimeNs::MIN.to_unix_micros_exact(), None);
    assert_eq!(UnixTimeNs::MIN.to_unix_seconds_exact(), None);
    assert_eq!(
        UnixTimeNs::MIN.to_unix_millis_floor(),
        i64::MIN.div_euclid(1_000_000)
    );
    assert_eq!(UnixTimeNs::MAX.to_unix_millis_exact(), None);
    assert_eq!(
        UnixTimeNs::MAX.to_unix_millis_floor(),
        i64::MAX.div_euclid(1_000_000)
    );

    assert_eq!(
        UnixTimeNs::try_from_unix_millis(i64::MAX),
        Err(TimeError::Overflow)
    );
    assert_eq!(
        UnixTimeNs::try_from_unix_millis(i64::MIN),
        Err(TimeError::Overflow)
    );
}

#[test]
fn precision_typed_wrappers_quantize_and_require_lossless() {
    let aligned_ms = UnixTimeNs::try_from_unix_millis(-1_500).unwrap();
    assert_eq!(
        quantize_time(
            aligned_ms,
            TimePrecision::Milliseconds,
            PrecisionLossPolicy::Reject
        ),
        Ok(aligned_ms)
    );
    assert_eq!(
        require_lossless_time(aligned_ms, TimePrecision::Milliseconds),
        Ok(aligned_ms)
    );

    // 非整毫秒：Reject 与 require_lossless_time 均拒绝
    let unaligned_neg = UnixTimeNs::from_unix_nanos(-1_500_000_001);
    let err = quantize_time(
        unaligned_neg,
        TimePrecision::Milliseconds,
        PrecisionLossPolicy::Reject,
    )
    .unwrap_err();
    assert_eq!(err, TemporalError::Precision(PrecisionError::PrecisionLoss));
    assert_eq!(err.code(), "PREC_LOSS_REJECTED");

    let lossless_err =
        require_lossless_time(unaligned_neg, TimePrecision::Milliseconds).unwrap_err();
    assert_eq!(
        lossless_err,
        TemporalError::Precision(PrecisionError::PrecisionLoss)
    );

    // ExplicitTruncate 向零截断 vs ExplicitFloor 向负无穷取整
    assert_eq!(
        quantize_time(
            unaligned_neg,
            TimePrecision::Milliseconds,
            PrecisionLossPolicy::ExplicitTruncate
        ),
        Ok(UnixTimeNs::from_unix_nanos(-1_500_000_000))
    );
    assert_eq!(
        quantize_time(
            unaligned_neg,
            TimePrecision::Milliseconds,
            PrecisionLossPolicy::ExplicitFloor
        ),
        Ok(UnixTimeNs::from_unix_nanos(-1_501_000_000))
    );

    // 极值 floor 溢出传播为 TemporalError::Precision(PrecisionError::Overflow)
    let overflow_err = quantize_time(
        UnixTimeNs::MIN,
        TimePrecision::Seconds,
        PrecisionLossPolicy::ExplicitFloor,
    )
    .unwrap_err();
    assert_eq!(
        overflow_err,
        TemporalError::Precision(PrecisionError::Overflow)
    );
    assert_eq!(overflow_err.code(), "PREC_OVERFLOW");

    // 纳秒精度恒等无损
    for ts in [
        UnixTimeNs::MIN,
        UnixTimeNs::from_unix_nanos(-1),
        UnixTimeNs::UNIX_EPOCH,
        UnixTimeNs::MAX,
    ] {
        assert_eq!(
            require_lossless_time(ts, TimePrecision::Nanoseconds),
            Ok(ts)
        );
    }
}
