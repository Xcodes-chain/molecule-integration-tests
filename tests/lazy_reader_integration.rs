use molecule::{
    integer::{
        read_array_item, read_fixed_field, read_fixvec_item, read_optional_wire_bytes,
        read_wire_bytes, IntegerError,
    },
    lazy_reader::{AccessError, Cursor, Error as LazyError, Read, MAX_CACHE_SIZE},
    prelude::*,
};
use molecule_integration_tests::{ckb_sample, ckb_sample_lazy};
use std::{cell::Cell, rc::Rc};

struct FragmentedSource {
    data: Vec<u8>,
    max_chunk: usize,
    calls: Rc<Cell<usize>>,
}

impl Read for FragmentedSource {
    fn read(&self, buf: &mut [u8], offset: usize) -> Result<usize, LazyError> {
        self.calls.set(self.calls.get() + 1);
        let tail = self
            .data
            .get(offset..)
            .ok_or(LazyError::OutOfBound(offset, self.data.len()))?;
        let n = tail.len().min(buf.len()).min(self.max_chunk);
        buf[..n].copy_from_slice(&tail[..n]);
        Ok(n)
    }
}

struct ZeroStallSource {
    calls: Rc<Cell<usize>>,
}

impl Read for ZeroStallSource {
    fn read(&self, _buf: &mut [u8], _offset: usize) -> Result<usize, LazyError> {
        let count = self.calls.get() + 1;
        self.calls.set(count);
        assert!(
            count <= 8,
            "lazy_reader looped infinitely on zero-byte short read"
        );
        Ok(0)
    }
}

fn fragmented_cursor(data: Vec<u8>, max_chunk: usize) -> (Cursor, Rc<Cell<usize>>) {
    let calls = Rc::new(Cell::new(0));
    let size = data.len();
    (
        Cursor::new(
            size,
            Box::new(FragmentedSource {
                data,
                max_chunk,
                calls: calls.clone(),
            }),
        ),
        calls,
    )
}

// TEST-MAP: MOL-LAZY-01
#[test]
fn mol_lazy_01_short_read_retry_and_zero_byte_stall_termination() {
    // Both cached (<= MAX_CACHE_SIZE) and uncached (> MAX_CACHE_SIZE) reads must retry short chunks.
    for len in [17, MAX_CACHE_SIZE + 29] {
        let expected: Vec<u8> = (0..len).map(|i| ((i * 31) & 0xff) as u8).collect();
        let (cursor, calls) = fragmented_cursor(expected.clone(), 1);
        let mut actual = vec![0u8; len];
        cursor
            .read_exact_at(0, &mut actual)
            .expect("1-byte fragmented source should retry to completion");
        assert_eq!(actual, expected);
        assert!(calls.get() >= len);
    }

    // Returning Ok(0) when bytes are still needed must fail deterministically without hanging.
    let calls = Rc::new(Cell::new(0));
    let stall_cursor = Cursor::new(
        16,
        Box::new(ZeroStallSource {
            calls: calls.clone(),
        }),
    );
    let mut dst = [0u8; 8];
    let err = stall_cursor
        .read_exact_at(0, &mut dst)
        .expect_err("zero-byte stall must return error");
    assert!(
        matches!(
            err,
            AccessError::NoProgress {
                completed: 0,
                required: 8
            }
        ),
        "expected NoProgress error on zero-byte stall, got {err:?}"
    );
    assert!(calls.get() <= 2);
}

// TEST-MAP: MOL-LAZY-02
#[test]
fn mol_lazy_02_bounded_cursor_and_malformed_offset_rejection() {
    let (cursor, calls) = fragmented_cursor(vec![0xab; MAX_CACHE_SIZE + 64], 4);
    let sub = cursor.slice_exact(32, 64).expect("valid sub-slice");

    // Reading past logical slice bounds must fail before performing any I/O.
    let mut buf = [0x55u8; 65];
    assert!(matches!(
        sub.read_exact_at(0, &mut buf),
        Err(AccessError::Bounds { .. })
    ));
    assert!(buf.iter().all(|&b| b == 0x55));
    assert_eq!(calls.get(), 0);

    // Offset arithmetic overflow must be rejected.
    assert!(matches!(
        cursor.slice_exact(usize::MAX - 4, 8),
        Err(AccessError::Overflow)
    ));

    // Malformed 2-item DynVec whose second item offset (99) exceeds total_size (16).
    let mut bad_dynvec = Vec::new();
    bad_dynvec.extend_from_slice(&16u32.to_le_bytes()); // total_size = 16
    bad_dynvec.extend_from_slice(&12u32.to_le_bytes()); // offset0 = 12 -> 2 items
    bad_dynvec.extend_from_slice(&99u32.to_le_bytes()); // offset1 = 99 > total_size
    bad_dynvec.extend_from_slice(&0u32.to_le_bytes()); // padding to reach 16 bytes
    let (bad_cursor, _) = fragmented_cursor(bad_dynvec, 2);
    let lazy_vec: ckb_sample_lazy::BytesVec = bad_cursor.into();
    assert!(
        lazy_vec.verify(false).is_err(),
        "lazy BytesVec verify must reject out-of-bounds item offset"
    );
}

// TEST-MAP: MOL-LAZY-03
#[test]
fn mol_lazy_03_generated_rust_lazy_reader_traversal_over_fragmented_source() {
    let make_b32 = |v: u8| {
        ckb_sample::Byte32::new_builder()
            .set([Byte::new(v); 32])
            .build()
    };
    let make_u32 = |v: u32| {
        ckb_sample::Uint32::new_builder()
            .set(v.to_le_bytes().map(Byte::new))
            .build()
    };
    let make_u64 = |v: u64| {
        ckb_sample::Uint64::new_builder()
            .set(v.to_le_bytes().map(Byte::new))
            .build()
    };
    let make_bytes = |s: &[u8]| {
        ckb_sample::Bytes::new_builder()
            .set(s.iter().copied().map(Byte::new).collect())
            .build()
    };

    let lock = ckb_sample::Script::new_builder()
        .code_hash(make_b32(0x33))
        .hash_type(Byte::new(1))
        .args(make_bytes(b"lazy-args"))
        .build();
    let envelope = ckb_sample::Envelope::new_builder()
        .version(make_u32(9))
        .output(
            ckb_sample::CellOutput::new_builder()
                .capacity(make_u64(6_100_000_000))
                .lock(lock.clone())
                .build(),
        )
        .payload(
            ckb_sample::Payload::new_builder()
                .set(ckb_sample::PayloadUnion::Script(lock))
                .build(),
        )
        .note(
            ckb_sample::BytesOpt::new_builder()
                .set(Some(make_bytes(b"note-text")))
                .build(),
        )
        .amounts(
            ckb_sample::Uint64Vec::new_builder()
                .push(make_u64(100))
                .push(make_u64(200))
                .build(),
        )
        .chunks(
            ckb_sample::BytesVec::new_builder()
                .push(make_bytes(b"alpha"))
                .push(make_bytes(b"beta"))
                .build(),
        )
        .build();

    let (cursor, calls) = fragmented_cursor(envelope.as_slice().to_vec(), 1);
    let lazy_env: ckb_sample_lazy::Envelope = cursor.into();
    lazy_env
        .verify(false)
        .expect("lazy Envelope strict verify should succeed");

    let ver = lazy_env.version().unwrap();
    assert_eq!(ver, 9u32);

    let cap = lazy_env.output().unwrap().capacity().unwrap();
    assert_eq!(cap, 6_100_000_000u64);

    let args_bytes: Vec<u8> = lazy_env
        .output()
        .unwrap()
        .lock()
        .unwrap()
        .args()
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(args_bytes, b"lazy-args");

    let note_bytes: Vec<u8> = lazy_env.note().unwrap().unwrap().try_into().unwrap();
    assert_eq!(note_bytes, b"note-text");

    let second_amount = lazy_env.amounts().unwrap().get(1).unwrap();
    assert_eq!(second_amount, 200u64);

    let second_chunk: Vec<u8> = lazy_env
        .chunks()
        .unwrap()
        .get(1)
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(second_chunk, b"beta");

    match lazy_env.payload().unwrap() {
        ckb_sample_lazy::Payload::Script(s) => {
            let payload_args: Vec<u8> = s.args().unwrap().try_into().unwrap();
            assert_eq!(payload_args, b"lazy-args");
        }
        _ => panic!("expected lazy Payload::Script (ID 100)"),
    }
    assert!(
        calls.get() > 10,
        "expected fragmented reads to be exercised"
    );
}

// TEST-MAP: MOL-LAZY-04
#[test]
fn mol_lazy_04_integer_lazy_cursor_helpers_over_fragmented_source() {
    // 1. Exact scalar & optional scalar over 1-byte fragmented source.
    let (u64_cur, _) = fragmented_cursor(6_100_000_000u64.to_le_bytes().to_vec(), 1);
    assert_eq!(
        read_wire_bytes::<8>(&u64_cur).unwrap(),
        [0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        read_optional_wire_bytes::<8>(&Cursor::from([])).unwrap(),
        None
    );
    assert_eq!(
        read_optional_wire_bytes::<8>(&u64_cur).unwrap(),
        Some([0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00])
    );

    // 2. Struct fixed-field read (offset 4 in 12-byte struct).
    let mut struct_bytes = Vec::new();
    struct_bytes.extend_from_slice(&0x11223344u32.to_be_bytes());
    struct_bytes.extend_from_slice(&(-2i64).to_be_bytes());
    let (struct_cur, _) = fragmented_cursor(struct_bytes, 1);
    assert_eq!(
        read_fixed_field::<8>(&struct_cur, 12, 4).unwrap(),
        [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]
    );
    assert!(matches!(
        read_fixed_field::<8>(&struct_cur, 16, 4),
        Err(IntegerError::Size {
            expected: 16,
            actual: 12
        })
    ));

    // 3. Array item & fixvec item over 1-byte fragmented source.
    let arr_bytes = [0x00, 0x01, 0x00, 0x02, 0x00, 0x03];
    let (arr_cur, _) = fragmented_cursor(arr_bytes.to_vec(), 1);
    assert_eq!(read_array_item::<2>(&arr_cur, 3, 2).unwrap(), [0x00, 0x03]);
    assert!(matches!(
        read_array_item::<2>(&arr_cur, 3, 3),
        Err(IntegerError::Access(AccessError::Read(
            LazyError::OutOfBound(3, 3)
        )))
    ));

    let mut fixvec = Vec::new();
    fixvec.extend_from_slice(&2u32.to_le_bytes());
    fixvec.extend_from_slice(&0x01020304u32.to_be_bytes());
    fixvec.extend_from_slice(&0x05060708u32.to_be_bytes());
    let (fv_cur, _) = fragmented_cursor(fixvec, 1);
    assert_eq!(
        read_fixvec_item::<4>(&fv_cur, 1).unwrap(),
        [0x05, 0x06, 0x07, 0x08]
    );
    assert!(matches!(
        read_fixvec_item::<0>(&fv_cur, 0),
        Err(IntegerError::ZeroWidth)
    ));
}
