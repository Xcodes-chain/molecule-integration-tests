use molecule::{
    error::VerificationError,
    integer::{pack_fixvec, wire_bytes, IntegerError},
    prelude::*,
    NUMBER_SIZE,
};
use molecule_integration_tests::{
    ckb_sample, ckb_sample_v2, compile_and_run_c, run_moleculec, write_file,
};
use std::path::Path;
use tempfile::tempdir;

fn make_byte32(fill: u8) -> ckb_sample::Byte32 {
    let raw = [Byte::new(fill); 32];
    ckb_sample::Byte32::new_builder().set(raw).build()
}

fn make_u32(val: u32) -> ckb_sample::Uint32 {
    let bytes = val.to_le_bytes().map(Byte::new);
    ckb_sample::Uint32::new_builder().set(bytes).build()
}

fn make_u64(val: u64) -> ckb_sample::Uint64 {
    let bytes = val.to_le_bytes().map(Byte::new);
    ckb_sample::Uint64::new_builder().set(bytes).build()
}

fn make_bytes(data: &[u8]) -> ckb_sample::Bytes {
    let items: Vec<Byte> = data.iter().copied().map(Byte::new).collect();
    ckb_sample::Bytes::new_builder().set(items).build()
}

// TEST-MAP: MOL-WIRE-01
#[test]
fn mol_wire_01_fixed_primitives_and_struct_canonical_bytes() {
    // Independent oracle: 61 CKB = 6,100,000,000 shannons in little-endian.
    let cap_61_ckb = make_u64(6_100_000_000);
    let expected_cap = [0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00];
    assert_eq!(cap_61_ckb.as_slice(), &expected_cap);
    assert!(ckb_sample::Uint64Reader::from_slice(&expected_cap).is_ok());

    // Truncated and oversized fixed arrays must fail TotalSize verification.
    assert!(matches!(
        ckb_sample::Uint64Reader::from_slice(&expected_cap[..7]),
        Err(VerificationError::TotalSizeNotMatch(_, 8, 7))
    ));
    let mut oversized = expected_cap.to_vec();
    oversized.push(0x00);
    assert!(matches!(
        ckb_sample::Uint64Reader::from_slice(&oversized),
        Err(VerificationError::TotalSizeNotMatch(_, 8, 9))
    ));

    // Struct OutPoint has no length header: 32-byte hash followed directly by 4-byte LE index.
    let out_point = ckb_sample::OutPoint::new_builder()
        .tx_hash(make_byte32(0x11))
        .index(make_u32(7))
        .build();
    let mut expected_op = vec![0x11u8; 32];
    expected_op.extend_from_slice(&[0x07, 0x00, 0x00, 0x00]);
    assert_eq!(out_point.as_slice(), expected_op.as_slice());
    let reader = ckb_sample::OutPointReader::from_slice(&expected_op).expect("valid OutPoint");
    assert_eq!(reader.index().as_slice(), &[0x07, 0x00, 0x00, 0x00]);
    assert!(ckb_sample::OutPointReader::from_slice(&expected_op[..35]).is_err());
}

// TEST-MAP: MOL-WIRE-02
#[test]
fn mol_wire_02_fixvec_and_dynvec_framing_and_malformed_offsets() {
    // FixVec: 4-byte item count followed by raw elements.
    let b = make_bytes(b"ckb");
    assert_eq!(b.as_slice(), &[3, 0, 0, 0, b'c', b'k', b'b']);
    let empty_b = make_bytes(&[]);
    assert_eq!(empty_b.as_slice(), &[0, 0, 0, 0]);
    assert!(ckb_sample::BytesReader::from_slice(&[0, 0, 0, 0]).is_ok());
    // Declared 4 items but only 3 bytes follow.
    assert!(ckb_sample::BytesReader::from_slice(&[4, 0, 0, 0, 1, 2, 3]).is_err());

    // DynVec: [total_size][offset0][offset1][item0][item1]
    let vec_entity = ckb_sample::BytesVec::new_builder()
        .push(make_bytes(b"ab"))
        .push(make_bytes(b"cde"))
        .build();
    let wire = vec_entity.as_slice().to_vec();
    // total_size = 4 (total) + 8 (2 offsets) + 6 ("ab") + 7 ("cde") = 25
    assert_eq!(wire.len(), 25);
    assert_eq!(&wire[0..4], &25u32.to_le_bytes());
    assert_eq!(&wire[4..8], &12u32.to_le_bytes());
    assert_eq!(&wire[8..12], &18u32.to_le_bytes());
    assert!(ckb_sample::BytesVecReader::from_slice(&wire).is_ok());

    // Empty DynVec is exactly 4 bytes containing total_size = 4.
    let empty_dyn = ckb_sample::BytesVec::default();
    assert_eq!(empty_dyn.as_slice(), &4u32.to_le_bytes());
    assert!(ckb_sample::BytesVecReader::from_slice(&4u32.to_le_bytes()).is_ok());

    // Non-monotonic offsets (offset1 < offset0) must fail verification.
    let mut non_mono = wire.clone();
    non_mono[8..12].copy_from_slice(&11u32.to_le_bytes());
    assert!(ckb_sample::BytesVecReader::from_slice(&non_mono).is_err());

    // Out-of-bounds offset (> total_size) must fail verification.
    let mut oob = wire.clone();
    oob[8..12].copy_from_slice(&99u32.to_le_bytes());
    assert!(ckb_sample::BytesVecReader::from_slice(&oob).is_err());

    // Mismatched total_size header must fail verification.
    let mut bad_total = wire;
    bad_total[0..4].copy_from_slice(&24u32.to_le_bytes());
    assert!(ckb_sample::BytesVecReader::from_slice(&bad_total).is_err());
}

// TEST-MAP: MOL-WIRE-03
#[test]
fn mol_wire_03_table_strict_vs_compatible_verification() {
    let v2 = ckb_sample_v2::ScriptV2::new_builder()
        .code_hash(
            ckb_sample_v2::Byte32::new_builder()
                .set([Byte::new(0xaa); 32])
                .build(),
        )
        .hash_type(Byte::new(2))
        .args(
            ckb_sample_v2::Bytes::new_builder()
                .set(vec![Byte::new(0xde), Byte::new(0xad)])
                .build(),
        )
        .extra_tag(
            ckb_sample_v2::Bytes::new_builder()
                .set(vec![Byte::new(0xbe), Byte::new(0xef)])
                .build(),
        )
        .build();
    let v2_bytes = v2.as_slice();

    // Strict verification against 3-field `Script` must reject the extra trailing field.
    assert!(matches!(
        ckb_sample::ScriptReader::from_slice(v2_bytes),
        Err(VerificationError::FieldCountNotMatch(_, 3, 4))
    ));

    // Compatible verification accepts trailing unknown fields and exposes known fields cleanly.
    let compat = ckb_sample::ScriptReader::from_compatible_slice(v2_bytes)
        .expect("compatible table decode should allow extra trailing field");
    assert_eq!(compat.code_hash().raw_data(), &[0xaa; 32]);
    assert_eq!(u8::from(compat.hash_type()), 2);
    assert_eq!(compat.args().raw_data(), &[0xde, 0xad]);
    assert!(compat.has_extra_fields());

    // Corrupting the 4th field's offset beyond total_size must fail even in compatible mode.
    let mut corrupt = v2_bytes.to_vec();
    let fourth_offset_pos = NUMBER_SIZE * 4;
    corrupt[fourth_offset_pos..fourth_offset_pos + 4].copy_from_slice(&9999u32.to_le_bytes());
    assert!(ckb_sample::ScriptReader::from_compatible_slice(&corrupt).is_err());
}

// TEST-MAP: MOL-WIRE-04
#[test]
fn mol_wire_04_option_and_custom_id_union_verification() {
    // Option: empty slice => None, valid inner => Some, malformed inner => Err.
    let none = ckb_sample::Uint64Opt::default();
    assert!(none.as_slice().is_empty());
    let none_reader = ckb_sample::Uint64OptReader::from_slice(&[]).expect("empty option");
    assert!(none_reader.is_none());

    let some = ckb_sample::Uint64Opt::new_builder()
        .set(Some(make_u64(42)))
        .build();
    assert_eq!(some.as_slice(), &42u64.to_le_bytes());
    assert!(ckb_sample::Uint64OptReader::from_slice(&[1, 2, 3]).is_err());

    // Union with custom item ID `Script: 100`.
    let script = ckb_sample::Script::new_builder()
        .code_hash(make_byte32(0x22))
        .hash_type(Byte::new(1))
        .args(make_bytes(b"ok"))
        .build();
    let payload = ckb_sample::Payload::new_builder()
        .set(ckb_sample::PayloadUnion::Script(script.clone()))
        .build();
    // Wire starts with 4-byte LE item ID 100 (0x64).
    assert_eq!(&payload.as_slice()[..4], &100u32.to_le_bytes());
    assert_eq!(&payload.as_slice()[4..], script.as_slice());

    let reader = ckb_sample::PayloadReader::from_slice(payload.as_slice()).expect("valid union");
    assert_eq!(reader.item_id(), 100);
    match reader.to_enum() {
        ckb_sample::PayloadUnionReader::Script(s) => assert_eq!(s.args().raw_data(), b"ok"),
        other => panic!("expected Script union variant, got {other:?}"),
    }

    // Unknown item ID (e.g. 2 or 101) and <4-byte truncated unions must be rejected.
    let mut bad_id = payload.as_slice().to_vec();
    bad_id[..4].copy_from_slice(&101u32.to_le_bytes());
    assert!(matches!(
        ckb_sample::PayloadReader::from_slice(&bad_id),
        Err(VerificationError::UnknownItem(_, 3, 101))
    ));
    assert!(ckb_sample::PayloadReader::from_slice(&[100, 0, 0]).is_err());
}

// TEST-MAP: MOL-WIRE-05
#[test]
fn mol_wire_05_integer_runtime_helpers_and_independent_literals() {
    // Independent wire literals for LE, BE, and two's-complement signed values.
    let cap = 6_100_000_000u64.to_le_bytes();
    assert_eq!(
        wire_bytes::<8>(&cap).unwrap(),
        &[0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00]
    );
    let be_256 = 256u32.to_be_bytes();
    assert_eq!(wire_bytes::<4>(&be_256).unwrap(), &[0x00, 0x00, 0x01, 0x00]);
    let neg_two_be = (-2i64).to_be_bytes();
    assert_eq!(
        wire_bytes::<8>(&neg_two_be).unwrap(),
        &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]
    );

    // Size mismatch returns IntegerError::Size.
    assert!(matches!(
        wire_bytes::<8>(&[1, 2, 3]),
        Err(IntegerError::Size {
            expected: 8,
            actual: 3
        })
    ));

    // pack_fixvec packs LE count header followed by exact-width elements.
    let packed = pack_fixvec(&[0x0102u16, 0x0304u16], |v| v.to_be_bytes()).unwrap();
    assert_eq!(packed.as_ref(), &[2, 0, 0, 0, 0x01, 0x02, 0x03, 0x04]);
    assert!(matches!(
        pack_fixvec::<u8, 0>(&[1], |_| []),
        Err(IntegerError::ZeroWidth)
    ));
}

// TEST-MAP: MOL-WIRE-06
#[test]
fn mol_wire_06_rust_and_c_bindings_cross_wire_interop() {
    let tmp = tempdir().expect("tempdir");
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/ckb_sample.mol");

    // Generate C header via real `moleculec --language c` CLI.
    let out = run_moleculec(
        ["--language", "c", "--schema-file", schema.to_str().unwrap()],
        &[],
    );
    assert!(
        out.status.success(),
        "moleculec --language c failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let header_path = tmp.path().join("ckb_sample.h");
    write_file(&header_path, &out.stdout);

    // Build a full Envelope in Rust.
    let script = ckb_sample::Script::new_builder()
        .code_hash(make_byte32(0x42))
        .hash_type(Byte::new(2))
        .args(make_bytes(&[0xde, 0xad, 0xbe, 0xef]))
        .build();
    let output_cell = ckb_sample::CellOutput::new_builder()
        .capacity(make_u64(6_100_000_000))
        .lock(script.clone())
        .build();
    let envelope = ckb_sample::Envelope::new_builder()
        .version(make_u32(1))
        .output(output_cell)
        .payload(
            ckb_sample::Payload::new_builder()
                .set(ckb_sample::PayloadUnion::Script(script.clone()))
                .build(),
        )
        .note(
            ckb_sample::BytesOpt::new_builder()
                .set(Some(make_bytes(b"hello")))
                .build(),
        )
        .amounts(
            ckb_sample::Uint64Vec::new_builder()
                .push(make_u64(10))
                .push(make_u64(20))
                .build(),
        )
        .chunks(
            ckb_sample::BytesVec::new_builder()
                .push(make_bytes(b"p1"))
                .push(make_bytes(b"p2"))
                .build(),
        )
        .build();

    let env_hex_bytes: Vec<String> = envelope
        .as_slice()
        .iter()
        .map(|b| format!("0x{b:02x}"))
        .collect();
    let script_hex_bytes: Vec<String> = script
        .as_slice()
        .iter()
        .map(|b| format!("0x{b:02x}"))
        .collect();

    // C11 harness: verify Rust Envelope strictly, inspect fields, rebuild Script, compare bytes.
    let c_src = format!(
        r#"
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "ckb_sample.h"

static const uint8_t RUST_ENVELOPE[] = {{ {env_bytes} }};
static const uint8_t RUST_SCRIPT[] = {{ {script_bytes} }};

int main(void) {{
    mol_seg_t env_seg = {{ (uint8_t *)RUST_ENVELOPE, sizeof(RUST_ENVELOPE) }};
    if (MolReader_Envelope_verify(&env_seg, false) != MOL_OK) {{
        fprintf(stderr, "C verify failed on Rust Envelope\n");
        return 1;
    }}

    mol_seg_t payload = MolReader_Envelope_get_payload(&env_seg);
    mol_union_t u = MolReader_Payload_unpack(&payload);
    if (u.item_id != 100) {{
        fprintf(stderr, "unexpected union item_id: %u\n", u.item_id);
        return 2;
    }}

    mol_seg_t out_cell = MolReader_Envelope_get_output(&env_seg);
    mol_seg_t cap = MolReader_CellOutput_get_capacity(&out_cell);
    if (cap.size != 8 || cap.ptr[0] != 0x00 || cap.ptr[1] != 0x9d || cap.ptr[4] != 0x01) {{
        fprintf(stderr, "unexpected capacity bytes\n");
        return 3;
    }}

    mol_seg_t lock = MolReader_CellOutput_get_lock(&out_cell);
    mol_seg_t args = MolReader_Script_get_args(&lock);
    mol_seg_t raw_args = MolReader_Bytes_raw_bytes(&args);
    if (raw_args.size != 4 || raw_args.ptr[0] != 0xde || raw_args.ptr[3] != 0xef) {{
        fprintf(stderr, "unexpected lock args\n");
        return 4;
    }}

    // Rebuild Script in C and verify bit-for-bit equality with Rust encoding.
    uint8_t code_hash[32];
    memset(code_hash, 0x42, sizeof(code_hash));
    mol_builder_t args_b;
    MolBuilder_Bytes_init(&args_b);
    MolBuilder_Bytes_push(&args_b, 0xde);
    MolBuilder_Bytes_push(&args_b, 0xad);
    MolBuilder_Bytes_push(&args_b, 0xbe);
    MolBuilder_Bytes_push(&args_b, 0xef);
    mol_seg_res_t args_res = MolBuilder_Bytes_build(args_b);
    if (args_res.errno != MOL_OK) {{
        return 5;
    }}

    mol_builder_t script_b;
    MolBuilder_Script_init(&script_b);
    MolBuilder_Script_set_code_hash(&script_b, code_hash, sizeof(code_hash));
    MolBuilder_Script_set_hash_type(&script_b, 2);
    MolBuilder_Script_set_args(&script_b, args_res.seg.ptr, args_res.seg.size);
    mol_seg_res_t script_res = MolBuilder_Script_build(script_b);
    free(args_res.seg.ptr);
    if (script_res.errno != MOL_OK) {{
        return 6;
    }}

    int mismatch = (script_res.seg.size != sizeof(RUST_SCRIPT)) ||
                   (memcmp(script_res.seg.ptr, RUST_SCRIPT, sizeof(RUST_SCRIPT)) != 0);
    free(script_res.seg.ptr);
    if (mismatch) {{
        fprintf(stderr, "C-built Script does not match Rust Script wire bytes\n");
        return 7;
    }}

    printf("C_RUST_INTEROP_OK\n");
    return 0;
}}
"#,
        env_bytes = env_hex_bytes.join(", "),
        script_bytes = script_hex_bytes.join(", "),
    );

    let stdout = compile_and_run_c(tmp.path(), &c_src, &[tmp.path()]);
    assert_eq!(stdout.trim(), "C_RUST_INTEROP_OK");
}

// TEST-MAP: MOL-WIRE-07
#[test]
fn mol_wire_07_c_molecule_integer_inc_helpers() {
    let tmp = tempdir().expect("tempdir");

    let c_src = r#"
#include <stdio.h>
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#define MOLECULEC_VERSION 7000
#define MOLECULE_API_VERSION_MIN 5000
#include "molecule_integer.inc"

int main(void) {
    // 1. 1/2/4/8-byte LE & BE read/write against hardcoded canonical wire bytes.
    uint8_t b1[1] = {0xab};
    mol_seg_t s1 = {b1, 1};
    uint64_t v = 0;
    if (mol_integer_read_u64(&s1, 1, true, &v) != MOL_OK || v != 0xabULL) return 1;
    if (mol_integer_read_u64(&s1, 1, false, &v) != MOL_OK || v != 0xabULL) return 2;

    uint8_t b2_le[2] = {0x02, 0x01};
    uint8_t b2_be[2] = {0x01, 0x02};
    mol_seg_t s2_le = {b2_le, 2}, s2_be = {b2_be, 2};
    if (mol_integer_read_u64(&s2_le, 2, true, &v) != MOL_OK || v != 0x0102ULL) return 3;
    if (mol_integer_read_u64(&s2_be, 2, false, &v) != MOL_OK || v != 0x0102ULL) return 4;

    uint8_t b4_be[4] = {0x00, 0x00, 0x01, 0x00};
    mol_seg_t s4_be = {b4_be, 4};
    if (mol_integer_read_u64(&s4_be, 4, false, &v) != MOL_OK || v != 256ULL) return 5;

    uint8_t cap_le[8] = {0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00};
    mol_seg_t s8_le = {cap_le, 8};
    if (mol_integer_read_u64(&s8_le, 8, true, &v) != MOL_OK || v != 6100000000ULL) return 6;

    uint8_t out8[8] = {0};
    mol_seg_t s_out8 = {out8, 8};
    if (mol_integer_write_u64(6100000000ULL, 8, true, &s_out8) != MOL_OK) return 7;
    if (memcmp(out8, cap_le, 8) != 0) return 8;

    // 2. 16-byte limb read/write (LE & BE) plus overlapping source/destination buffer.
    uint8_t w16_le[16] = {
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
        0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10
    };
    mol_seg_t s16_le = {w16_le, 16};
    uint64_t limbs[2] = {0, 0};
    if (mol_integer_read_limbs(&s16_le, 2, true, limbs) != MOL_OK) return 9;
    if (limbs[0] != 0x0807060504030201ULL || limbs[1] != 0x100f0e0d0c0b0a09ULL) return 10;

    uint8_t w16_be[16] = {0};
    mol_seg_t s16_be = {w16_be, 16};
    if (mol_integer_write_limbs(limbs, 2, false, &s16_be) != MOL_OK) return 11;
    uint8_t expected_be[16] = {
        0x10, 0x0f, 0x0e, 0x0d, 0x0c, 0x0b, 0x0a, 0x09,
        0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01
    };
    if (memcmp(w16_be, expected_be, 16) != 0) return 12;

    uint64_t overlap[2] = {0x0123456789abcdefULL, 0xfedcba9876543210ULL};
    mol_seg_t overlap_seg = {(uint8_t *)overlap, 16};
    if (mol_integer_write_limbs(overlap, 2, false, &overlap_seg) != MOL_OK) return 13;
    if (mol_integer_read_limbs(&overlap_seg, 2, false, overlap) != MOL_OK) return 14;
    if (overlap[0] != 0x0123456789abcdefULL || overlap[1] != 0xfedcba9876543210ULL) return 15;

    // 3. Unsigned and two's-complement signed 128-bit comparison.
    mol_uint128_t u_zero = {{0ULL, 0ULL}};
    mol_uint128_t u_one  = {{1ULL, 0ULL}};
    mol_uint128_t u_hi   = {{0ULL, 1ULL}};
    mol_uint128_t u_max  = {{UINT64_MAX, UINT64_MAX}};
    if (mol_uint128_compare(u_zero, u_zero) != 0) return 16;
    if (mol_uint128_compare(u_zero, u_one) >= 0) return 17;
    if (mol_uint128_compare(u_one, u_hi) >= 0) return 18;
    if (mol_uint128_compare(u_max, u_hi) <= 0) return 19;

    mol_int128_t i_min  = {{0ULL, (uint64_t)1 << 63}};
    mol_int128_t i_m2   = {{UINT64_MAX - 1ULL, UINT64_MAX}};
    mol_int128_t i_m1   = {{UINT64_MAX, UINT64_MAX}};
    mol_int128_t i_zero = {{0ULL, 0ULL}};
    mol_int128_t i_pos1 = {{1ULL, 0ULL}};
    mol_int128_t i_max  = {{UINT64_MAX, ((uint64_t)1 << 63) - 1ULL}};
    if (mol_int128_compare(i_min, i_m2) >= 0) return 20;
    if (mol_int128_compare(i_m2, i_m1) >= 0) return 21;
    if (mol_int128_compare(i_m1, i_zero) >= 0) return 22;
    if (mol_int128_compare(i_zero, i_pos1) >= 0) return 23;
    if (mol_int128_compare(i_pos1, i_max) >= 0) return 24;
    if (mol_int128_compare(i_m1, i_m1) != 0) return 25;

    // 4. Error handling: size mismatch -> MOL_ERR_TOTAL_SIZE; bad width/count/overflow -> MOL_ERR_DATA.
    if (mol_integer_read_u64(&s4_be, 8, true, &v) != MOL_ERR_TOTAL_SIZE) return 26;
    if (mol_integer_write_u64(1ULL, 4, true, &s_out8) != MOL_ERR_TOTAL_SIZE) return 27;
    if (mol_integer_read_limbs(&s8_le, 2, true, limbs) != MOL_ERR_TOTAL_SIZE) return 28;
    if (mol_integer_write_limbs(limbs, 2, true, &s_out8) != MOL_ERR_TOTAL_SIZE) return 29;
    if (mol_integer_read_u64(&s1, 0, true, &v) != MOL_ERR_DATA) return 30;
    if (mol_integer_read_u64(&s8_le, 9, true, &v) != MOL_ERR_DATA) return 31;
    if (mol_integer_write_u64(0x100ULL, 1, true, &s1) != MOL_ERR_DATA) return 32;
    if (mol_integer_write_u64(0x10000ULL, 2, true, &s2_le) != MOL_ERR_DATA) return 33;
    if (mol_integer_read_limbs(&s16_le, 0, true, limbs) != MOL_ERR_DATA) return 34;
    if (mol_integer_read_limbs(&s16_le, 3, true, limbs) != MOL_ERR_DATA) return 35;

    printf("C_INTEGER_INC_OK\n");
    return 0;
}
"#;

    let stdout = compile_and_run_c(tmp.path(), c_src, &[]);
    assert_eq!(stdout.trim(), "C_INTEGER_INC_OK");
}
