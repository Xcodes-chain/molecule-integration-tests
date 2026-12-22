//! Downstream CKB production schema contract tests (`blockchain.mol` and
//! `extensions.mol`) verifying codegen stability, IR recovery, C11 compilation,
//! and strict canonical wire verification.

use molecule_codegen::IntermediateFormat;
use molecule_integration_tests::{c_include_dir, compile_and_run_c, run_moleculec, write_file};
use std::{path::Path, process::Command};
use tempfile::tempdir;

// TEST-MAP: MOL-CKB-01
#[test]
fn mol_ckb_01_downstream_ckb_schemas_codegen_ir_and_c11_syntax() {
    let tmp = tempdir().expect("tempdir");
    let schemas_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/downstream");
    let blockchain = schemas_dir.join("blockchain.mol");
    let extensions = schemas_dir.join("extensions.mol");

    for (name, schema) in [("blockchain", &blockchain), ("extensions", &extensions)] {
        // 1. Rust target
        let rust_out = run_moleculec(
            [
                "--language",
                "rust",
                "--schema-file",
                schema.to_str().unwrap(),
            ],
            &[],
        );
        assert!(
            rust_out.status.success(),
            "{name}.mol --language rust failed: {}",
            String::from_utf8_lossy(&rust_out.stderr)
        );
        let rust_src = String::from_utf8(rust_out.stdout).expect("UTF-8 rust output");
        assert!(!rust_src.is_empty(), "{name}.mol generated empty Rust");

        // 2. Lazy-reader target
        let lazy_out = run_moleculec(
            [
                "--language",
                "rust-lazy-reader",
                "--schema-file",
                schema.to_str().unwrap(),
            ],
            &[],
        );
        assert!(
            lazy_out.status.success(),
            "{name}.mol --language rust-lazy-reader failed: {}",
            String::from_utf8_lossy(&lazy_out.stderr)
        );
        assert!(
            !lazy_out.stdout.is_empty(),
            "{name}.mol generated empty lazy-reader code"
        );

        // 3. Deterministic JSON IR export + lossless AST recovery
        let ir1 = run_moleculec(
            [
                "--language",
                "-",
                "--format",
                "json",
                "--schema-file",
                schema.to_str().unwrap(),
            ],
            &[],
        );
        let ir2 = run_moleculec(
            [
                "--language",
                "-",
                "--format",
                "json",
                "--schema-file",
                schema.to_str().unwrap(),
            ],
            &[],
        );
        assert!(
            ir1.status.success() && ir2.status.success(),
            "{name}.mol JSON IR export failed: {}",
            String::from_utf8_lossy(&ir1.stderr)
        );
        assert_eq!(
            ir1.stdout, ir2.stdout,
            "{name}.mol JSON IR must be deterministic across repeated runs"
        );
        let ast = IntermediateFormat::JSON
            .recover(&ir1.stdout)
            .unwrap_or_else(|e| panic!("recover {name}.mol JSON IR failed: {e}"));
        assert_eq!(ast.namespace(), name);

        // 4. C target
        let c_out = run_moleculec(
            ["--language", "c", "--schema-file", schema.to_str().unwrap()],
            &[],
        );
        assert!(
            c_out.status.success(),
            "{name}.mol --language c failed: {}",
            String::from_utf8_lossy(&c_out.stderr)
        );
        write_file(&tmp.path().join(format!("{name}.h")), &c_out.stdout);
    }

    // Verify both generated C headers pass strict C11 syntax checking.
    // Note: empty tables (such as CKB `table InIBD {}` in `extensions.mol`) emit
    // `if (field_count < 0)` on unsigned `mol_num_t`, triggering `-Wtype-limits`.
    for header in ["blockchain.h", "extensions.h"] {
        let header_path = tmp.path().join(header);
        let gcc = Command::new("gcc")
            .args([
                "-x",
                "c",
                "-fsyntax-only",
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Wno-unused-parameter",
                "-Wno-type-limits",
                "-Werror",
                "-I",
            ])
            .arg(c_include_dir())
            .arg("-I")
            .arg(tmp.path())
            .arg(&header_path)
            .output()
            .expect("invoke gcc");
        assert!(
            gcc.status.success(),
            "gcc failed on downstream {header}:\n{}",
            String::from_utf8_lossy(&gcc.stderr)
        );
    }
}

// TEST-MAP: MOL-CKB-02
#[test]
fn mol_ckb_02_downstream_blockchain_c_strict_wire_verification() {
    let tmp = tempdir().expect("tempdir");
    let blockchain =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/downstream/blockchain.mol");

    let c_out = run_moleculec(
        [
            "--language",
            "c",
            "--schema-file",
            blockchain.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        c_out.status.success(),
        "moleculec --language c on blockchain.mol failed: {}",
        String::from_utf8_lossy(&c_out.stderr)
    );
    write_file(&tmp.path().join("blockchain.h"), &c_out.stdout);

    // Independently hand-assemble canonical CKB wire bytes from docs/encoding_spec.md:
    // 1) Bytes args = [len=4 LE][0xaa, 0xbb, 0xcc, 0xdd] (8 bytes)
    let mut args_wire = Vec::new();
    args_wire.extend_from_slice(&4u32.to_le_bytes());
    args_wire.extend_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);

    // 2) Script table: 3 fields (code_hash: 32B, hash_type: 1B, args: 8B)
    // Header: [total_size=57, off0=16, off1=48, off2=49]
    let mut script_wire = Vec::new();
    script_wire.extend_from_slice(&57u32.to_le_bytes());
    script_wire.extend_from_slice(&16u32.to_le_bytes());
    script_wire.extend_from_slice(&48u32.to_le_bytes());
    script_wire.extend_from_slice(&49u32.to_le_bytes());
    script_wire.extend_from_slice(&[0x9bu8; 32]);
    script_wire.push(0x01);
    script_wire.extend_from_slice(&args_wire);
    assert_eq!(script_wire.len(), 57);

    // 3) OutPoint struct: [tx_hash: 32B][index=3 LE: 4B] (36 bytes)
    let mut outpoint_wire = vec![0x77u8; 32];
    outpoint_wire.extend_from_slice(&3u32.to_le_bytes());
    assert_eq!(outpoint_wire.len(), 36);

    // 4) CellOutput table: 3 fields (capacity: 8B, lock: 57B, type_: ScriptOpt None = 0B)
    // Header: [total_size=81, off0=16, off1=24, off2=81]
    let mut cell_output_wire = Vec::new();
    cell_output_wire.extend_from_slice(&81u32.to_le_bytes());
    cell_output_wire.extend_from_slice(&16u32.to_le_bytes());
    cell_output_wire.extend_from_slice(&24u32.to_le_bytes());
    cell_output_wire.extend_from_slice(&81u32.to_le_bytes());
    cell_output_wire.extend_from_slice(&6_100_000_000u64.to_le_bytes());
    cell_output_wire.extend_from_slice(&script_wire);
    assert_eq!(cell_output_wire.len(), 81);

    let fmt_bytes = |bs: &[u8]| -> String {
        bs.iter()
            .map(|b| format!("0x{b:02x}"))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let c_src = format!(
        r#"
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "blockchain.h"

static const uint8_t SCRIPT_WIRE[] = {{ {script_bytes} }};
static const uint8_t OUTPOINT_WIRE[] = {{ {outpoint_bytes} }};
static const uint8_t CELL_OUTPUT_WIRE[] = {{ {cell_output_bytes} }};

int main(void) {{
    mol_seg_t script_seg = {{ (uint8_t *)SCRIPT_WIRE, sizeof(SCRIPT_WIRE) }};
    if (MolReader_Script_verify(&script_seg, false) != MOL_OK) return 1;

    mol_seg_t op_seg = {{ (uint8_t *)OUTPOINT_WIRE, sizeof(OUTPOINT_WIRE) }};
    if (MolReader_OutPoint_verify(&op_seg, false) != MOL_OK) return 2;
    mol_seg_t op_idx = MolReader_OutPoint_get_index(&op_seg);
    if (op_idx.size != 4 || op_idx.ptr[0] != 3 || op_idx.ptr[1] != 0) return 3;

    mol_seg_t cell_seg = {{ (uint8_t *)CELL_OUTPUT_WIRE, sizeof(CELL_OUTPUT_WIRE) }};
    if (MolReader_CellOutput_verify(&cell_seg, false) != MOL_OK) return 4;

    // Truncated CellOutput must be rejected strictly.
    mol_seg_t trunc_cell = {{ (uint8_t *)CELL_OUTPUT_WIRE, sizeof(CELL_OUTPUT_WIRE) - 1 }};
    if (MolReader_CellOutput_verify(&trunc_cell, false) == MOL_OK) return 5;

    mol_seg_t cap = MolReader_CellOutput_get_capacity(&cell_seg);
    static const uint8_t EXPECTED_CAP[8] = {{0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00}};
    if (cap.size != 8 || memcmp(cap.ptr, EXPECTED_CAP, 8) != 0) return 6;

    mol_seg_t lock = MolReader_CellOutput_get_lock(&cell_seg);
    mol_seg_t code_hash = MolReader_Script_get_code_hash(&lock);
    mol_seg_t hash_type = MolReader_Script_get_hash_type(&lock);
    mol_seg_t args = MolReader_Script_get_args(&lock);
    mol_seg_t raw_args = MolReader_Bytes_raw_bytes(&args);
    if (code_hash.size != 32 || code_hash.ptr[0] != 0x9b || code_hash.ptr[31] != 0x9b) return 7;
    if (hash_type.size != 1 || hash_type.ptr[0] != 0x01) return 8;
    if (raw_args.size != 4 || raw_args.ptr[0] != 0xaa || raw_args.ptr[3] != 0xdd) return 9;

    mol_seg_t type_opt = MolReader_CellOutput_get_type_(&cell_seg);
    if (!MolReader_ScriptOpt_is_none(&type_opt)) return 10;

    // Rebuild Script via C builder and assert byte-for-byte identity with hand-assembled wire.
    uint8_t ch[32];
    memset(ch, 0x9b, sizeof(ch));
    mol_builder_t args_b;
    MolBuilder_Bytes_init(&args_b);
    MolBuilder_Bytes_push(&args_b, 0xaa);
    MolBuilder_Bytes_push(&args_b, 0xbb);
    MolBuilder_Bytes_push(&args_b, 0xcc);
    MolBuilder_Bytes_push(&args_b, 0xdd);
    mol_seg_res_t args_res = MolBuilder_Bytes_build(args_b);
    if (args_res.errno != MOL_OK) return 11;

    mol_builder_t script_b;
    MolBuilder_Script_init(&script_b);
    MolBuilder_Script_set_code_hash(&script_b, ch, sizeof(ch));
    MolBuilder_Script_set_hash_type(&script_b, 0x01);
    MolBuilder_Script_set_args(&script_b, args_res.seg.ptr, args_res.seg.size);
    mol_seg_res_t script_res = MolBuilder_Script_build(script_b);
    free(args_res.seg.ptr);
    if (script_res.errno != MOL_OK) return 12;

    int mismatch = (script_res.seg.size != sizeof(SCRIPT_WIRE)) ||
                   (memcmp(script_res.seg.ptr, SCRIPT_WIRE, sizeof(SCRIPT_WIRE)) != 0);
    free(script_res.seg.ptr);
    if (mismatch) return 13;

    printf("CKB_DOWNSTREAM_WIRE_OK\n");
    return 0;
}}
"#,
        script_bytes = fmt_bytes(&script_wire),
        outpoint_bytes = fmt_bytes(&outpoint_wire),
        cell_output_bytes = fmt_bytes(&cell_output_wire),
    );

    let stdout = compile_and_run_c(tmp.path(), &c_src, &[tmp.path()]);
    assert_eq!(stdout.trim(), "CKB_DOWNSTREAM_WIRE_OK");
}
