//! Kani proofs: small functions, every input up to a size. Given, not written by the author agent.
//! Run: `cargo kani -p minikv`
use crate::codec::*;

/// Kani tries every value of these bytes at once, up to `N` of them.
fn any_slice<const N: usize>(bytes: &[u8; N]) -> &[u8] {
    let len: usize = kani::any();
    kani::assume(len <= N);
    &bytes[..len]
}

/// C2, C4: no panic, no overflow and no read out of bounds for any input of up to 12 bytes.
// rule: C2 v1
#[kani::proof]
#[kani::unwind(14)]
fn c2_decode_frame_is_total() {
    let bytes: [u8; 12] = kani::any();
    let buf = any_slice(&bytes);
    if let Ok((payload, used)) = decode_frame(buf) {
        assert!(used == payload.len() + 8 && used <= buf.len());
    }
}

// rule: C2 v1
#[kani::proof]
#[kani::unwind(22)]
fn c2_decode_record_is_total() {
    let bytes: [u8; 20] = kani::any();
    let _ = decode_record(any_slice(&bytes));
}

/// C1, C3: round trip and prefixes for any payload of up to 3 bytes.
// rule: C1 v1, C3 v1
#[kani::proof]
#[kani::unwind(14)]
fn c1_c3_frames() {
    let bytes: [u8; 3] = kani::any();
    let payload = any_slice(&bytes);
    let frame = encode_frame(payload).unwrap();
    let cut: usize = kani::any();
    kani::assume(cut <= frame.len());
    if cut == frame.len() {
        assert!(decode_frame(&frame) == Ok((payload, frame.len())));
    } else {
        assert!(decode_frame(&frame[..cut]) == Err(CodecError::Incomplete));
    }
}
