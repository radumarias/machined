//! C2, C5: any bytes decode without a panic, and what decodes has exactly one form.
#![no_main]
use libfuzzer_sys::fuzz_target;
use minikv::codec::*;

// rule: C1 v1, C2 v1, C5 v1
fuzz_target!(|data: &[u8]| {
    if let Ok(rec) = decode_record(data) {
        assert_eq!(encode_record(&rec).as_deref(), Ok(data));
    }
    match decode_frame(data) {
        Ok((payload, used)) => assert_eq!(encode_frame(payload).unwrap(), &data[..used]),
        Err(CodecError::Incomplete) if data.len() >= 4 => {
            let len = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
            assert!(len <= MAX_PAYLOAD && data.len() < len + 8);
        }
        Err(_) => {}
    }
    // A random checksum is never right, so give the payload a right one and go deeper.
    let frame = encode_frame(data).unwrap();
    assert_eq!(decode_frame(&frame), Ok((data, frame.len())));
});
