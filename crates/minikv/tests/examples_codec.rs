//! Example tests for the codec: the kind an AI writes first. Rules C1 to C6.
use minikv::codec::*;

fn put(k: &[u8], v: &[u8]) -> Op {
    Op::Put { key: k.to_vec(), value: v.to_vec() }
}

// rule: C1 v1
#[test]
fn c1_crc_matches_the_published_check_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

// rule: C1 v1
#[test]
fn c1_a_frame_has_the_documented_bytes() {
    let frame = encode_frame(b"hi").unwrap();
    let mut expected = vec![2, 0, 0, 0];
    expected.extend(crc32(&[2, 0, 0, 0, b'h', b'i']).to_le_bytes());
    expected.extend(b"hi");
    assert_eq!(frame, expected);
    assert_eq!(decode_frame(&frame), Ok((&b"hi"[..], 10)));
}

// rule: C1 v1
#[test]
fn c1_a_record_has_the_documented_bytes() {
    let rec = Record { seq: 7, ops: vec![put(b"k", b"vv"), Op::Delete { key: b"x".to_vec() }] };
    let bytes = encode_record(&rec).unwrap();
    assert_eq!(bytes, [7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 1, 0, b'k', 2, 0, 0, 0, b'v', b'v', 2, 1, 0, b'x']);
    assert_eq!(decode_record(&bytes), Ok(rec));
}

// rule: C1 v1
#[test]
fn c1_frames_can_follow_each_other() {
    let mut buf = encode_frame(b"first").unwrap();
    buf.extend(encode_frame(b"").unwrap());
    let (a, used) = decode_frame(&buf).unwrap();
    assert_eq!(a, b"first");
    assert_eq!(decode_frame(&buf[used..]), Ok((&b""[..], 8)));
}

// rule: C3 v1
#[test]
fn c3_a_cut_frame_is_incomplete() {
    let frame = encode_frame(b"hello").unwrap();
    for cut in 0..frame.len() {
        assert_eq!(decode_frame(&frame[..cut]), Err(CodecError::Incomplete), "cut at {cut}");
    }
}

// rule: C4 v1
#[test]
fn c4_a_changed_byte_is_corrupt() {
    let mut frame = encode_frame(b"hello").unwrap();
    frame[9] ^= 1;
    assert_eq!(decode_frame(&frame), Err(CodecError::Corrupt));
}

// rule: C4 v1
#[test]
fn c4_an_absurd_length_is_corrupt() {
    assert_eq!(decode_frame(&[0xFF, 0xFF, 0xFF, 0xFF]), Err(CodecError::Corrupt));
}

// rule: C5 v1
#[test]
fn c5_trailing_bytes_are_corrupt() {
    let mut bytes = encode_record(&Record { seq: 1, ops: vec![put(b"k", b"v")] }).unwrap();
    bytes.push(0);
    assert_eq!(decode_record(&bytes), Err(CodecError::Corrupt));
}

// rule: C6 v1
#[test]
fn c6_limits() {
    assert!(encode_frame(&vec![0; MAX_PAYLOAD]).is_ok());
    assert_eq!(encode_frame(&vec![0; MAX_PAYLOAD + 1]), Err(CodecError::TooLarge));
    let with_key = |n: usize| encode_record(&Record { seq: 1, ops: vec![put(&vec![b'k'; n], b"")] });
    assert_eq!(with_key(0), Err(CodecError::TooLarge));
    assert!(with_key(MAX_KEY).is_ok());
    assert_eq!(with_key(MAX_KEY + 1), Err(CodecError::TooLarge));
}

/// `encode_record` never makes more than fits in a frame, so more has no form that could come back.
// rule: C1 v1, C5 v1, C6 v1
#[test]
fn c5_c6_a_record_fits_in_a_frame_to_the_last_byte() {
    let empty = encode_record(&Record { seq: 1, ops: vec![put(b"k", b"")] }).unwrap().len();
    let record = |len: usize| Record { seq: 1, ops: vec![put(b"k", &vec![0; len - empty])] };

    let full = record(MAX_PAYLOAD);
    let bytes = encode_record(&full).unwrap();
    assert_eq!(bytes.len(), MAX_PAYLOAD);
    assert!(decode_record(&bytes) == Ok(full), "C1: a full record doesn't come back");

    let over = record(MAX_PAYLOAD + 1);
    assert_eq!(encode_record(&over).map(|b| b.len()), Err(CodecError::TooLarge));
    // The same record as bytes, made by the reference, which has no limits of its own.
    let bytes = reference::encode_record(over.seq, &[testkit::to_ref(&over.ops[0])]);
    assert_eq!(bytes.len(), MAX_PAYLOAD + 1);
    assert_eq!(decode_record(&bytes).map(|r| r.seq), Err(CodecError::Corrupt));
}
