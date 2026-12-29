//! Property tests for the codec: each rule, for any input. proptest shrinks a failure
//! to a small case and saves it in `proptest-regressions/`.
use minikv::codec::*;
use proptest::collection::vec;
use proptest::prelude::*;

fn op() -> impl Strategy<Value = Op> {
    let key = prop_oneof![9 => vec(any::<u8>(), 1..12), 1 => vec(any::<u8>(), MAX_KEY - 2..=MAX_KEY)];
    let value = prop_oneof![9 => vec(any::<u8>(), 0..40), 1 => vec(any::<u8>(), 65_000..70_000)];
    prop_oneof![
        3 => (key.clone(), value).prop_map(|(key, value)| Op::Put { key, value }),
        1 => key.clone().prop_map(|key| Op::Delete { key }),
        1 => (key, vec(any::<u8>(), 0..40), any::<u64>()).prop_map(|(key, value, ends)| Op::PutUntil { key, value, ends }),
    ]
}

fn record() -> impl Strategy<Value = Record> {
    (any::<u64>(), vec(op(), 0..6)).prop_map(|(seq, ops)| Record { seq, ops })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    // rule: C1 v1
    #[test]
    fn c1_record_round_trip(rec in record()) {
        prop_assert_eq!(decode_record(&encode_record(&rec).unwrap()), Ok(rec));
    }

    // rule: C1 v1
    #[test]
    fn c1_frame_round_trip_whatever_follows(payload in vec(any::<u8>(), 0..300), after in vec(any::<u8>(), 0..50)) {
        let mut buf = encode_frame(&payload).unwrap();
        let used = buf.len();
        buf.extend(after);
        prop_assert_eq!(decode_frame(&buf), Ok((&payload[..], used)));
    }

    // rule: C2 v1
    #[test]
    fn c2_any_bytes_decode_without_a_panic(bytes in vec(any::<u8>(), 0..200)) {
        let _ = decode_frame(&bytes);
        let _ = decode_record(&bytes);
    }

    // rule: C3 v1
    #[test]
    fn c3_every_prefix_is_incomplete(payload in vec(any::<u8>(), 0..100), cut in any::<prop::sample::Index>()) {
        let frame = encode_frame(&payload).unwrap();
        prop_assert_eq!(decode_frame(&frame[..cut.index(frame.len())]), Err(CodecError::Incomplete));
    }

    // rule: C4 v1
    #[test]
    fn c4_any_changed_byte_is_corrupt(payload in vec(any::<u8>(), 0..100), at in any::<prop::sample::Index>(), flip in 1..=255u8) {
        let mut frame = encode_frame(&payload).unwrap();
        let at = 4 + at.index(frame.len() - 4);
        frame[at] ^= flip;
        prop_assert_eq!(decode_frame(&frame), Err(CodecError::Corrupt));
    }

    // rule: C4 v1
    #[test]
    fn c4_a_length_over_the_limit_is_corrupt(len in MAX_PAYLOAD as u32 + 1.., rest in vec(any::<u8>(), 0..20)) {
        let mut buf = len.to_le_bytes().to_vec();
        buf.extend(rest);
        prop_assert_eq!(decode_frame(&buf), Err(CodecError::Corrupt));
    }

    /// Valid bytes with a few changes reach deeper than random bytes do.
    // rule: C5 v1
    #[test]
    fn c5_what_decodes_has_one_form(rec in record(), changes in vec((any::<prop::sample::Index>(), any::<u8>()), 0..3), extra in vec(any::<u8>(), 0..2)) {
        let mut bytes = encode_record(&rec).unwrap();
        for (at, byte) in changes {
            let i = at.index(bytes.len());
            bytes[i] = byte;
        }
        bytes.extend(extra);
        if let Ok(rec) = decode_record(&bytes) {
            prop_assert_eq!(encode_record(&rec), Ok(bytes));
        }
    }

    // rule: C5 v1, C6 v1
    #[test]
    fn c5_c6_key_limits(len in prop_oneof![Just(0usize), MAX_KEY - 1..MAX_KEY + 3], put in any::<bool>()) {
        let key = vec![7u8; len];
        let op = if put { Op::Put { key, value: vec![1] } } else { Op::Delete { key } };
        let ok = (1..=MAX_KEY).contains(&len);
        prop_assert_eq!(encode_record(&Record { seq: 1, ops: vec![op.clone()] }).is_ok(), ok);
        // The same bytes, made by the reference, which has no limits of its own.
        let bytes = reference::encode_record(1, &[testkit::to_ref(&op)]);
        prop_assert_eq!(decode_record(&bytes).is_ok(), ok);
    }
}
