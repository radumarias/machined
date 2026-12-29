> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Codec

Page version 2. Part of the [contracts](CONTRACTS.md). In the code: `minikv::codec`.

## 1. Goal

Turn records into bytes with a checksum, and back, so that damaged bytes are noticed and never taken for data.

## 2. Models and calls

<!-- made from codec.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Record {
    the number of the write
    the changes, in order
  }
  Record --> Op : holds a list of
  class Op {
    <<one of>>
    Put
    Delete
    PutUntil
  }
  class CodecError {
    <<one of>>
    Incomplete
    Corrupt
    TooLarge
  }
```

**Record:** One write: its number and what it changes.

| Part | What it is |
|---|---|
| `seq` | the number of the write |
| `ops` | the changes, in order |

**Op:** One change.

| One of | When |
|---|---|
| `Put` | This key gets this value. |
| `Delete` | This key goes away. |
| `PutUntil` | This key gets this value until a moment, `ends`. The moment is written as the milliseconds since the start of 1970, UTC. |

**CodecError:** Why bytes could not be read, or a value could not be turned into bytes.

| One of | When |
|---|---|
| `Incomplete` | The bytes stop before the frame ends. |
| `Corrupt` | These bytes are not what was written. |
| `TooLarge` | Something is over a limit, or a key is empty. |

| Fixed number | Value | What for |
|---|---:|---|
| `MAX_PAYLOAD` | 1,048,576 | The most bytes one frame can carry: 1 MiB. |
| `MAX_KEY` | 1,024 | The most bytes a key can have. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `crc32` | bytes | their checksum, a number that shows almost any change of the bytes | none | `123456789` gives `CBF43926`, the check value that is published for this checksum |
| `encode_frame` | a payload | a frame: the length, the checksum and the payload | TooLarge | `hi` gives 10 bytes: 4 for the length, 4 for the checksum, 2 for `hi` |
| `decode_frame` | bytes that start with a frame | the payload, and how many bytes the frame used | Incomplete, Corrupt | the frame of `hi` with other bytes after it gives `hi` and 10 |
| `encode_record` | a record | its bytes: the payload, without a frame | TooLarge | write 7, `[put milk 2]`, gives 24 bytes that start with the number 7 |
| `decode_record` | a payload | the record it holds | Corrupt | the bytes of write 7 give write 7 again. With one byte more at the end: Corrupt |

<!-- end of the generated part -->

Keys, values and payloads are bytes. The examples show them as words.

## 3. Rules

* <a id="c1"></a>**C1 v1 Round trip.** Decoding what was encoded gives back the same value, and `decode_frame` reports exactly the bytes the frame used, whatever follows it.
* <a id="c5"></a>**C5 v1 One form.** If `decode_record(b)` is `Ok(r)`, then `encode_record(&r)` is `b`. So trailing bytes, unknown tags, empty keys and keys over `MAX_KEY` are `Corrupt`.
* <a id="c6"></a>**C6 v1 Limits.** Encoding returns `TooLarge` for a payload over `MAX_PAYLOAD`, a key over `MAX_KEY` or an empty key.

## 4. Constraints

Layout, all integers little endian:

```
frame   = len:u32  crc:u32  payload[len]        crc = crc32(len bytes ++ payload)
record  = seq:u64  count:u32  op*count
op      = 1:u8  klen:u16  key  vlen:u32  value  (put)
        | 2:u8  klen:u16  key                   (delete)
        | 3:u8  klen:u16  key  vlen:u32  value  ends:u64  (put until)
```

The checksum is CRC-32/ISO-HDLC, as in zip and PNG.

## 5. When things fail

* <a id="c2"></a>**C2 v1 Total.** Decoding never panics, never reads out of bounds and never allocates more than the input justifies, for any bytes.
* <a id="c3"></a>**C3 v1 Short input.** Every strict prefix of a valid frame decodes to `Incomplete`.
* <a id="c4"></a>**C4 v1 Damage.** Changing any single byte of a frame's crc or payload gives `Corrupt`. A `len` above `MAX_PAYLOAD` is `Corrupt`, even in a short buffer.

## 6. Out of scope

Repairing damaged bytes, compression, and encryption.
