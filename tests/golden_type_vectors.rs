//! Feature 040 SHA-256 绑定跨语言黄金向量回归测试（零新增 Cargo 依赖）。
#![allow(
    clippy::missing_assert_message,
    clippy::panic_in_result_fn,
    reason = "黄金向量集成测试以断言直接核对每条向量结果"
)]

use std::collections::BTreeMap;
use std::str::FromStr;

use temporal::{
    CivilDate, PrecisionError, PrecisionLossPolicy, TemporalDraft, TemporalError, TemporalProfile,
    TimeError, TimeField, TimePrecision, UnixTimeNs, require_lossless_time, stored_to_unix_ns,
    unix_ns_to_stored,
};

const FIXTURE_BYTES: &[u8] = include_bytes!("fixtures/type-vectors.json");
const EXPECTED_FIXTURE_SHA256: &str =
    "b08ed0438acc0ed1125ec2cb9ec5366a657f33b14061dc47bfd755db4087fe02";
const EXPECTED_TOTAL_CASES: usize = 139;
const EXPECTED_TEMPORAL_CASES: usize = 59;

#[rustfmt::skip]
const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4, 0xab1c_5ed5,
    0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174,
    0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
    0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7, 0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967,
    0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85,
    0xa2bf_e8a1, 0xa81a_664b, 0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
    0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
];

#[expect(
    clippy::many_single_char_names,
    reason = "SHA-256 FIPS 180-4 标准工作寄存器命名"
)]
fn sha256_hex(input: &[u8]) -> String {
    #[rustfmt::skip]
    let mut h: [u32; 8] = [
        0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a,
        0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19,
    ];
    let mut buf = Vec::with_capacity(input.len() + 72);
    buf.extend_from_slice(input);
    buf.push(0x80);
    buf.resize((buf.len() + 8).div_ceil(64) * 64 - 8, 0);
    let bit_len = u64::try_from(input.len()).map_or(0, |n| n * 8);
    buf.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in buf.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (slot, word) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *slot = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = hh.wrapping_add(s1).wrapping_add((e & f) ^ ((!e) & g));
            let t1 = t1.wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (hh, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    h.iter().fold(String::with_capacity(64), |mut acc, word| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{word:08x}");
        acc
    })
}

type JsonMap = BTreeMap<String, Json>;
type ParseRes<T> = Result<T, String>;
type VecRes = Result<String, &'static str>;

enum Json {
    Null,
    Bool(bool),
    Num,
    Str(String),
    Arr(Vec<Json>),
    Obj(JsonMap),
}

fn as_str(v: &Json) -> Option<&str> {
    if let Json::Str(s) = v { Some(s) } else { None }
}
fn as_obj(v: &Json) -> Option<&JsonMap> {
    if let Json::Obj(m) = v { Some(m) } else { None }
}
fn get_str<'a>(m: &'a JsonMap, k: &str) -> Option<&'a str> {
    m.get(k).and_then(as_str)
}

struct JsonParser<'a>(&'a [u8]);

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> ParseRes<Json> {
        let mut p = Self(input.as_bytes());
        let v = p.val()?;
        let done = p.0.trim_ascii_start().is_empty();
        done.then_some(v).ok_or("trailing JSON".into())
    }
    fn eat(&mut self, ch: u8) -> ParseRes<()> {
        let s = self.0.trim_ascii_start();
        self.0 = s.strip_prefix(&[ch]).ok_or("unexpected token")?;
        Ok(())
    }
    fn val(&mut self) -> ParseRes<Json> {
        self.0 = self.0.trim_ascii_start();
        for (tok, out) in [
            (&b"true"[..], Json::Bool(true)),
            (&b"false"[..], Json::Bool(false)),
            (&b"null"[..], Json::Null),
        ] {
            if let Some(rest) = self.0.strip_prefix(tok) {
                self.0 = rest;
                return Ok(out);
            }
        }
        match self.0.first().copied() {
            Some(b'{') => {
                self.eat(b'{')?;
                let mut m = JsonMap::new();
                while !self.0.trim_ascii_start().starts_with(b"}") {
                    let k = self.str()?;
                    self.eat(b':')?;
                    if m.insert(k, self.val()?).is_some() {
                        return Err("dup key".into());
                    }
                    let Some(r) = self.0.trim_ascii_start().strip_prefix(b",") else {
                        break;
                    };
                    self.0 = r;
                }
                self.eat(b'}')?;
                Ok(Json::Obj(m))
            }
            Some(b'[') => {
                self.eat(b'[')?;
                let mut v = Vec::new();
                while !self.0.trim_ascii_start().starts_with(b"]") {
                    v.push(self.val()?);
                    let Some(r) = self.0.trim_ascii_start().strip_prefix(b",") else {
                        break;
                    };
                    self.0 = r;
                }
                self.eat(b']')?;
                Ok(Json::Arr(v))
            }
            Some(b'"') => self.str().map(Json::Str),
            Some(b'-' | b'0'..=b'9') => {
                let n = self
                    .0
                    .iter()
                    .take_while(|c| b"-+.eE0123456789".contains(c))
                    .count();
                self.0 = &self.0[n..];
                Ok(Json::Num)
            }
            other => Err(format!("unexpected {other:?}")),
        }
    }
    fn str(&mut self) -> ParseRes<String> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        while let Some((&c, rest)) = self.0.split_first() {
            self.0 = rest;
            if c == b'"' {
                return String::from_utf8(out).map_err(|e| e.to_string());
            }
            if c == b'\\' {
                let (&esc, after) = self.0.split_first().ok_or("eof escape")?;
                self.0 = after;
                let idx = b"\"\\/bfnrt"
                    .iter()
                    .position(|&k| k == esc)
                    .ok_or("bad escape")?;
                out.push(b"\"\\/\x08\x0c\n\r\t"[idx]);
            } else {
                out.push(c);
            }
        }
        Err("unterminated string".into())
    }
}

fn parse_strict_i64(val: &Json) -> Result<i64, &'static str> {
    let s = as_str(val).ok_or("INTEGER_SHAPE")?;
    if s == "0" {
        return Ok(0);
    }
    let mut b = s.strip_prefix('-').unwrap_or(s).bytes();
    match b.next() {
        Some(b'1'..=b'9') if b.all(|c| c.is_ascii_digit()) => {
            s.parse().map_err(|_| "INTEGER_RANGE")
        }
        _ => Err("INTEGER_SHAPE"),
    }
}

fn eval_scaled_to_ns(input: &Json, prec: TimePrecision) -> VecRes {
    type T = UnixTimeNs;
    type ExactFn = fn(T) -> Option<i64>;
    let raw = parse_strict_i64(input)?;
    let stored = stored_to_unix_ns(raw, prec);
    let (ts_res, back): (Result<T, TimeError>, ExactFn) = match prec {
        TimePrecision::Seconds => (T::try_from_unix_seconds(raw), T::to_unix_seconds_exact),
        TimePrecision::Milliseconds => (T::try_from_unix_millis(raw), T::to_unix_millis_exact),
        TimePrecision::Microseconds => (T::try_from_unix_micros(raw), T::to_unix_micros_exact),
        TimePrecision::Nanoseconds => (Ok(T::from_unix_nanos(raw)), |t| Some(t.as_unix_nanos())),
    };
    match ts_res {
        Ok(ts) => {
            assert_eq!((stored, back(ts)), (Ok(ts.as_unix_nanos()), Some(raw)));
            Ok(ts.as_unix_nanos().to_string())
        }
        Err(TimeError::Overflow) => {
            assert_eq!(stored, Err(PrecisionError::Overflow));
            Err("INTEGER_RANGE")
        }
        Err(_) => Err("UNEXPECTED_TIME_ERROR"),
    }
}

fn eval_pg_timestamp_lossless(input: &Json) -> VecRes {
    let ns = parse_strict_i64(input)?;
    let (ts, us) = (UnixTimeNs::from_unix_nanos(ns), TimePrecision::Microseconds);
    let lossless = require_lossless_time(ts, us);
    match unix_ns_to_stored(ns, us, PrecisionLossPolicy::Reject) {
        Ok(v) => {
            assert_eq!((ts.to_unix_micros_exact(), lossless), (Some(v), Ok(ts)));
            Ok(v.to_string())
        }
        Err(PrecisionError::PrecisionLoss) => {
            let err = Err(TemporalError::Precision(PrecisionError::PrecisionLoss));
            assert_eq!((ts.to_unix_micros_exact(), lossless), (None, err));
            Err("PRECISION_LOSS")
        }
        Err(_) => Err("UNEXPECTED_PRECISION_ERROR"),
    }
}

fn eval_civil_date(input: &Json) -> VecRes {
    let map = as_obj(input).ok_or("INVALID_DATE")?;
    if !map.keys().all(|k| k == "date" || k == "target_engine") {
        return Err("INVALID_DATE");
    }
    let raw = get_str(map, "date").ok_or("INVALID_DATE")?;
    let date = CivilDate::from_str(raw).map_err(|e| {
        assert_eq!(e, TemporalError::InvalidDate);
        "INVALID_DATE"
    })?;
    assert_eq!(date.to_string(), raw);
    match map.get("target_engine").map(as_str) {
        None | Some(Some("generic")) => Ok(date.to_string()),
        Some(Some("clickhouse_date32")) => {
            let min_date = CivilDate::try_new(1900, 1, 1).map_err(|_| "INVALID_DATE")?;
            let max_date = CivilDate::try_new(2299, 12, 31).map_err(|_| "INVALID_DATE")?;
            if (min_date..=max_date).contains(&date) {
                Ok(date.to_string())
            } else {
                Err("DATE_RANGE")
            }
        }
        _ => Err("INVALID_DATE"),
    }
}

fn check_event_field(field: &TimeField<UnixTimeNs>) {
    let na = TimeField::NotApplicable;
    let draft = TemporalDraft {
        event_time: field.clone(),
        observation_time: TimeField::NotApplicable,
        publication_time: na.clone(),
        received_time: TimeField::Known(UnixTimeNs::UNIX_EPOCH),
        revision_time: na.clone(),
        effective_time: na,
    };
    let res = draft.clone().validate(TemporalProfile::EventRecord);
    match field {
        TimeField::Known(ts) => {
            assert!(res.is_ok_and(|t| t.event_time() == &TimeField::Known(*ts)));
        }
        TimeField::Unknown => assert_eq!(res, Err(TemporalError::MissingRequiredRole)),
        TimeField::NotApplicable => assert_eq!(res, Err(TemporalError::RoleNotApplicable)),
    }
    assert!(draft.validate(TemporalProfile::SampledObservation).is_ok());
}

fn eval_time_state(input: &Json) -> VecRes {
    let m = as_obj(input).ok_or("TIME_STATE")?;
    match (get_str(m, "state"), m.len()) {
        (Some("known"), 2) => {
            let ns = parse_strict_i64(m.get("unix_ns").ok_or("TIME_STATE")?)?;
            check_event_field(&TimeField::Known(UnixTimeNs::from_unix_nanos(ns)));
            Ok(ns.to_string())
        }
        (Some("unknown"), 1) => {
            check_event_field(&TimeField::Unknown);
            Ok("unknown".into())
        }
        (Some("not_applicable"), 1) => {
            check_event_field(&TimeField::NotApplicable);
            Ok("not_applicable".into())
        }
        _ => Err("TIME_STATE"),
    }
}

fn eval_pit_state_5(input: &Json) -> VecRes {
    let m = as_obj(input).ok_or("PIT_STATE")?;
    let keys = ["state", "unix_ns", "raw_value", "reason"];
    if !m.keys().all(|k| keys.contains(&k.as_str())) {
        return Err("PIT_STATE");
    }
    let ne = |k| get_str(m, k).filter(|s| !s.is_empty());
    let no_ns = !m.contains_key("unix_ns");
    match get_str(m, "state").ok_or("PIT_STATE")? {
        "known" if get_str(m, "raw_value") != Some(".") => {
            let ns = parse_strict_i64(m.get("unix_ns").ok_or("PIT_STATE")?)?;
            check_event_field(&TimeField::Known(UnixTimeNs::from_unix_nanos(ns)));
            Ok(format!("known:{ns}"))
        }
        "unknown" if no_ns => {
            check_event_field(&TimeField::Unknown);
            match (m.contains_key("raw_value"), ne("raw_value")) {
                (true, Some(raw)) => Ok(format!("unknown:raw={raw}")),
                (false, _) => Ok("unknown".into()),
                _ => Err("PIT_STATE"),
            }
        }
        "not_applicable" if no_ns => {
            check_event_field(&TimeField::NotApplicable);
            Ok("not_applicable".into())
        }
        "retracted" if no_ns && ne("reason").is_some() => Ok("retracted".into()),
        "invalid" if no_ns && ne("raw_value").is_some() => Ok("invalid".into()),
        _ => Err("PIT_STATE"),
    }
}

#[test]
fn fixture_sha256_matches_canonical_contract() {
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(sha256_hex(b""), empty);
    assert_eq!(sha256_hex(FIXTURE_BYTES), EXPECTED_FIXTURE_SHA256);
}

#[test]
fn execute_all_temporal_golden_vectors() -> ParseRes<()> {
    assert_eq!(sha256_hex(FIXTURE_BYTES), EXPECTED_FIXTURE_SHA256);
    let root = JsonParser::parse(std::str::from_utf8(FIXTURE_BYTES).map_err(|e| e.to_string())?)?;
    let Some(Json::Arr(cases)) = as_obj(&root).and_then(|m| m.get("cases")) else {
        return Err("missing cases".into());
    };
    assert_eq!(cases.len(), EXPECTED_TOTAL_CASES);
    let (mut verified, mut skipped) = (0usize, 0usize);
    for case in cases {
        let obj = as_obj(case).ok_or("case must be object")?;
        let id = get_str(obj, "id").ok_or("missing id")?;
        let op = get_str(obj, "op").ok_or("missing op")?;
        let input = obj.get("input").ok_or("missing input")?;
        let exp = obj.get("expected").and_then(as_obj).ok_or("no expected")?;
        let Some(Json::Bool(exp_ok)) = exp.get("ok") else {
            return Err("missing expected.ok".into());
        };
        let actual = match op {
            "unix_ns" => parse_strict_i64(input)
                .map(|n| UnixTimeNs::from_unix_nanos(n).as_unix_nanos().to_string()),
            "millis_to_ns" => eval_scaled_to_ns(input, TimePrecision::Milliseconds),
            "seconds_to_ns" => eval_scaled_to_ns(input, TimePrecision::Seconds),
            "micros_to_ns" => eval_scaled_to_ns(input, TimePrecision::Microseconds),
            "pg_timestamp_lossless" => eval_pg_timestamp_lossless(input),
            "civil_date" => eval_civil_date(input),
            "time_state" => eval_time_state(input),
            "pit_state_5" => eval_pit_state_5(input),
            "decimal_wire" | "fixed_projection" | "uint64" | "unit_convert" | "proto_presence"
            | "approx_finite" | "currency_asset" | "redis_lex_i64" | "json_strict_wire" => {
                skipped += 1;
                continue;
            }
            other => return Err(format!("unclassified op {other} in {id}")),
        };
        let want = if *exp_ok {
            Ok(get_str(exp, "value").ok_or("missing value")?)
        } else {
            Err(get_str(exp, "error").ok_or("missing error")?)
        };
        assert_eq!(actual.as_deref(), want.as_deref(), "case {id} ({op})");
        verified += 1;
    }
    assert_eq!(verified, EXPECTED_TEMPORAL_CASES);
    assert_eq!(verified + skipped, EXPECTED_TOTAL_CASES);
    Ok(())
}
