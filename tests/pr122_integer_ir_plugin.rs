//! Black-box CLI integration tests for [`nervosnetwork/molecule#122`](https://github.com/nervosnetwork/molecule/pull/122):
//! `feat(compiler): add explicit integer syntax, metadata sidecars, IR v2, and CLI plugin protocol`.
//!
//! Because every test drives the real `moleculec` binary (located via
//! `MOLECULEC_BIN_DIR` or `../molecule/target/debug`), the exact same suite can be
//! run against `master` (expected RED) and `PR #122` (expected GREEN).

use molecule_integration_tests::{make_executable, run_moleculec, sha256_hex, write_file};
use serde_json::{json, Value};
use std::{
    fs,
    time::{Duration, Instant},
};
use tempfile::tempdir;

// TEST-MAP: MOL-PR122-01
#[test]
fn mol_pr122_01_all_18_canonical_integer_specs_compile_to_ir_v2() {
    let tmp = tempdir().expect("tempdir");
    let specs = [
        ("U8", "u8", 8, false, "little", 1),
        ("I8", "i8", 8, true, "little", 1),
        ("U16", "u16", 16, false, "little", 2),
        ("I16", "i16", 16, true, "little", 2),
        ("U16Be", "u16be", 16, false, "big", 2),
        ("I16Be", "i16be", 16, true, "big", 2),
        ("U32", "u32", 32, false, "little", 4),
        ("I32", "i32", 32, true, "little", 4),
        ("U32Be", "u32be", 32, false, "big", 4),
        ("I32Be", "i32be", 32, true, "big", 4),
        ("U64", "u64", 64, false, "little", 8),
        ("I64", "i64", 64, true, "little", 8),
        ("U64Be", "u64be", 64, false, "big", 8),
        ("I64Be", "i64be", 64, true, "big", 8),
        ("U128", "u128", 128, false, "little", 16),
        ("I128", "i128", 128, true, "little", 16),
        ("U128Be", "u128be", 128, false, "big", 16),
        ("I128Be", "i128be", 128, true, "big", 16),
    ];

    let mut schema_src = String::new();
    for (name, spec, ..) in specs {
        schema_src.push_str(&format!("integer {name} = {spec};\n"));
    }
    schema_src.push_str("table AllInts {\n    a: U64,\n    b: I64Be,\n    c: U128Be,\n}\n");

    let schema_path = tmp.path().join("all_ints.mol");
    write_file(&schema_path, &schema_src);

    let out = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            schema_path.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "moleculec failed on 18 integer specs: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let ir: Value = serde_json::from_slice(&out.stdout).expect("parse IR v2 JSON");
    assert_eq!(ir["ir_version"], json!(2));
    assert_eq!(ir["required_features"], json!(["logical-integer-v1"]));

    let logical = ir["logical_types"].as_array().expect("logical_types array");
    assert_eq!(logical.len(), 18);

    // Every declared integer must appear with exact bits/signed/byte_order AND downgrade to [byte; N] in wire_ir.
    let wire_decls = ir["wire_ir"]["declarations"]
        .as_array()
        .expect("wire_ir.declarations array");
    for (name, _, bits, signed, order, byte_width) in specs {
        let lt = logical
            .iter()
            .find(|entry| entry["name"] == json!(name))
            .unwrap_or_else(|| panic!("missing logical_types entry for {name}"));
        assert_eq!(lt["kind"], json!("integer"));
        assert_eq!(lt["schema"], json!("all_ints.mol"));
        assert_eq!(lt["bits"], json!(bits));
        assert_eq!(lt["signed"], json!(signed));
        assert_eq!(lt["byte_order"], json!(order));

        let wire = wire_decls
            .iter()
            .find(|d| d["name"] == json!(name))
            .unwrap_or_else(|| panic!("missing wire_ir declaration for {name}"));
        assert_eq!(wire["type"], json!("array"));
        assert_eq!(wire["item"], json!("byte"));
        assert_eq!(wire["item_count"], json!(byte_width));
    }
}

// TEST-MAP: MOL-PR122-02
#[test]
fn mol_pr122_02_rejects_invalid_integer_specs() {
    let tmp = tempdir().expect("tempdir");
    let invalid_cases = [
        ("u8be", "E_INT_TYPE"),
        ("i8be", "E_INT_TYPE"),
        ("u24", "E_INT_WIDTH"),
        ("u256", "E_INT_WIDTH"),
        ("u08", "E_INT_TYPE"),
        ("f64", "E_INT_TYPE"),
    ];

    for (bad_spec, expected_code) in invalid_cases {
        let schema = tmp.path().join(format!("bad_{bad_spec}.mol"));
        write_file(&schema, format!("integer Bad = {bad_spec};\n"));
        let out = run_moleculec(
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
            !out.status.success(),
            "invalid integer spec {bad_spec} must fail"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(expected_code),
            "expected {expected_code} for {bad_spec}, got: {stderr}"
        );
    }
}

// TEST-MAP: MOL-PR122-03
#[test]
fn mol_pr122_03_legacy_ir_compatibility_and_wire_only_export() {
    let tmp = tempdir().expect("tempdir");
    let legacy_schema = tmp.path().join("legacy.mol");
    write_file(
        &legacy_schema,
        "array Uint64 [byte; 8];\ntable Boxed { val: Uint64, }\n",
    );

    // Plain legacy schema without integers exports wire IR v1 (no `ir_version` envelope).
    let legacy_out = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            legacy_schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(legacy_out.status.success());
    let legacy_ir: Value = serde_json::from_slice(&legacy_out.stdout).unwrap();
    assert!(
        legacy_ir.get("ir_version").is_none(),
        "plain schema must retain legacy v1 wire IR shape, got: {legacy_ir}"
    );
    assert_eq!(legacy_ir["namespace"], json!("legacy"));

    // Integer schema with `--wire-only` omits semantic extensions and matches legacy wire decls.
    let int_schema = tmp.path().join("legacy_int.mol");
    write_file(
        &int_schema,
        "integer Uint64 = u64;\ntable Boxed { val: Uint64, }\n",
    );
    let wire_only = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--wire-only",
            "--schema-file",
            int_schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        wire_only.status.success(),
        "--wire-only failed: {}",
        String::from_utf8_lossy(&wire_only.stderr)
    );
    let wire_ir: Value = serde_json::from_slice(&wire_only.stdout).unwrap();
    assert!(wire_ir.get("ir_version").is_none());
    assert!(wire_ir["declarations"].is_array());
    assert_eq!(wire_ir["declarations"], legacy_ir["declarations"]);

    // `--wire-only` combined with non-`-` language must be rejected.
    let invalid_flag = run_moleculec(
        [
            "--language",
            "rust",
            "--wire-only",
            "--schema-file",
            int_schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!invalid_flag.status.success());
    assert!(
        String::from_utf8_lossy(&invalid_flag.stderr).contains("--wire-only requires --language -")
    );
}

// TEST-MAP: MOL-PR122-04
#[test]
fn mol_pr122_04_sha256_metadata_sidecar_validation_and_negative_cases() {
    let tmp = tempdir().expect("tempdir");
    let schema_content = "array Capacity [byte; 8];\narray IndexBe [byte; 4];\ntable Header { cap: Capacity, idx: IndexBe, }\n";
    let schema_path = tmp.path().join("sidecar_demo.mol");
    write_file(&schema_path, schema_content);
    let digest = sha256_hex(schema_content.as_bytes());

    let valid_meta = tmp.path().join("sidecar_demo.meta.json");
    write_file(
        &valid_meta,
        serde_json::to_string_pretty(&json!({
            "metadata_version": 1,
            "schema": "sidecar_demo.mol",
            "schema_sha256": digest,
            "integers": [
                { "type": "Capacity", "bits": 64, "signed": false, "byte_order": "little" },
                { "type": "IndexBe", "bits": 32, "signed": false, "byte_order": "big" }
            ]
        }))
        .unwrap(),
    );

    let out = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            schema_path.to_str().unwrap(),
            "--type-metadata",
            valid_meta.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "valid metadata sidecar failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sidecar_ir: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(sidecar_ir["ir_version"], json!(2));
    assert_eq!(sidecar_ir["logical_types"].as_array().unwrap().len(), 2);

    // Compare against native `integer` declaration: logical_types & wire_ir must match!
    let native_path = tmp.path().join("native_demo.mol");
    write_file(
        &native_path,
        "integer Capacity = u64;\ninteger IndexBe = u32be;\ntable Header { cap: Capacity, idx: IndexBe, }\n",
    );
    let native_out = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            native_path.to_str().unwrap(),
        ],
        &[],
    );
    assert!(native_out.status.success());
    let native_ir: Value = serde_json::from_slice(&native_out.stdout).unwrap();
    assert!(sidecar_ir["wire_ir"]["declarations"].is_array());
    assert_eq!(
        sidecar_ir["wire_ir"]["declarations"],
        native_ir["wire_ir"]["declarations"]
    );

    // Negative 1: SHA-256 mismatch (tampered schema) -> E_META_SCHEMA.
    let bad_hash_meta = tmp.path().join("bad_hash.meta.json");
    write_file(
        &bad_hash_meta,
        serde_json::to_string(&json!({
            "metadata_version": 1,
            "schema": "sidecar_demo.mol",
            "schema_sha256": "0".repeat(64),
            "integers": [
                { "type": "Capacity", "bits": 64, "signed": false, "byte_order": "little" }
            ]
        }))
        .unwrap(),
    );
    let bad_hash = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            schema_path.to_str().unwrap(),
            "--type-metadata",
            bad_hash_meta.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!bad_hash.status.success());
    assert!(String::from_utf8_lossy(&bad_hash.stderr).contains("E_META_SCHEMA"));

    // Negative 2: Wrong width (annotating 8-byte Capacity as u32) -> rejected.
    let bad_width_meta = tmp.path().join("bad_width.meta.json");
    write_file(
        &bad_width_meta,
        serde_json::to_string(&json!({
            "metadata_version": 1,
            "schema": "sidecar_demo.mol",
            "schema_sha256": digest,
            "integers": [
                { "type": "Capacity", "bits": 32, "signed": false, "byte_order": "little" }
            ]
        }))
        .unwrap(),
    );
    let bad_width = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            schema_path.to_str().unwrap(),
            "--type-metadata",
            bad_width_meta.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!bad_width.status.success());

    // Negative 3: Non-array target (`Header` is a table) -> E_INT_TARGET.
    let bad_target_meta = tmp.path().join("bad_target.meta.json");
    write_file(
        &bad_target_meta,
        serde_json::to_string(&json!({
            "metadata_version": 1,
            "schema": "sidecar_demo.mol",
            "schema_sha256": digest,
            "integers": [
                { "type": "Header", "bits": 64, "signed": false, "byte_order": "little" }
            ]
        }))
        .unwrap(),
    );
    let bad_target = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            schema_path.to_str().unwrap(),
            "--type-metadata",
            bad_target_meta.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!bad_target.status.success());
    assert!(String::from_utf8_lossy(&bad_target.stderr).contains("E_INT_TARGET"));

    // Negative 4: Unknown JSON field in sidecar -> E_META_JSON.
    let bad_json_meta = tmp.path().join("bad_json.meta.json");
    write_file(
        &bad_json_meta,
        serde_json::to_string(&json!({
            "metadata_version": 1,
            "schema": "sidecar_demo.mol",
            "schema_sha256": digest,
            "unexpected_extra_field": true,
            "integers": []
        }))
        .unwrap(),
    );
    let bad_json = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            schema_path.to_str().unwrap(),
            "--type-metadata",
            bad_json_meta.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!bad_json.status.success());
    assert!(String::from_utf8_lossy(&bad_json.stderr).contains("E_META_JSON"));
}

// TEST-MAP: MOL-PR122-05
#[test]
fn mol_pr122_05_multifile_import_graph_preserves_integer_owner_attribution() {
    let tmp = tempdir().expect("tempdir");
    let common = tmp.path().join("common_ints.mol");
    let root = tmp.path().join("tx_envelope.mol");
    write_file(&common, "integer Amount = u64;\ninteger Fee = u32;\n");
    write_file(
        &root,
        "import common_ints;\ninteger Nonce = u64be;\ntable Tx { amount: Amount, fee: Fee, nonce: Nonce, }\n",
    );

    let out = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            root.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "multi-file integer graph failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ir: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(ir["ir_version"], json!(2));

    let logical = ir["logical_types"].as_array().unwrap();
    let owner_of = |name: &str| -> String {
        logical
            .iter()
            .find(|e| e["name"] == json!(name))
            .unwrap_or_else(|| panic!("missing logical type {name}"))["schema"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(owner_of("Amount"), "common_ints.mol");
    assert_eq!(owner_of("Fee"), "common_ints.mol");
    assert_eq!(owner_of("Nonce"), "tx_envelope.mol");
    assert!(
        ir["sources"]["modules"].as_array().unwrap().len() >= 2,
        "sources graph should contain both root and imported modules"
    );
}

// TEST-MAP: MOL-PR122-06
#[test]
fn mol_pr122_06_integer_contract_check_detects_endian_sign_width_and_drop_drift() {
    let tmp = tempdir().expect("tempdir");
    let v1_schema = tmp.path().join("contract.mol");
    write_file(
        &v1_schema,
        "integer Cap = u64;\ninteger Delta = i32be;\ntable Msg { cap: Cap, delta: Delta, }\n",
    );

    // Export published IR v2 contract.
    let published = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            v1_schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(published.status.success());
    let contract_path = tmp.path().join("published_v2.json");
    write_file(&contract_path, &published.stdout);

    // Matching schema passes `--check-integer-contract`.
    let ok = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            v1_schema.to_str().unwrap(),
            "--check-integer-contract",
            contract_path.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        ok.status.success(),
        "matching contract should pass: {}",
        String::from_utf8_lossy(&ok.stderr)
    );

    // Drifts that must all fail with `E_INT_CONTRACT`:
    let drifts = [
        (
            "endian_drift.mol",
            "integer Cap = u64be;\ninteger Delta = i32be;\ntable Msg { cap: Cap, delta: Delta, }\n",
        ),
        (
            "sign_drift.mol",
            "integer Cap = i64;\ninteger Delta = i32be;\ntable Msg { cap: Cap, delta: Delta, }\n",
        ),
        (
            "width_drift.mol",
            "integer Cap = u32;\ninteger Delta = i32be;\ntable Msg { cap: Cap, delta: Delta, }\n",
        ),
        (
            "dropped_int.mol",
            "integer Cap = u64;\ntable Msg { cap: Cap, }\n",
        ),
    ];

    for (name, body) in drifts {
        let p = tmp.path().join(name);
        write_file(&p, body);
        let res = run_moleculec(
            [
                "--language",
                "-",
                "--format",
                "json",
                "--schema-file",
                p.to_str().unwrap(),
                "--check-integer-contract",
                contract_path.to_str().unwrap(),
            ],
            &[],
        );
        assert!(
            !res.status.success(),
            "contract drift {name} should fail verification"
        );
        let stderr = String::from_utf8_lossy(&res.stderr);
        assert!(
            stderr.contains("E_INT_CONTRACT"),
            "expected E_INT_CONTRACT for {name}, got: {stderr}"
        );
    }
}

// TEST-MAP: MOL-PR122-07
#[test]
fn mol_pr122_07_cli_plugin_capability_negotiation_and_v1_fallback() {
    let tmp = tempdir().expect("tempdir");
    let bin_dir = tmp.path().join("bin");
    fs::create_dir_all(&bin_dir).unwrap();

    // 1. Full v2 mock plugin: responds to --capabilities and echoes stdin IR prefixed with marker.
    let v2_plugin = bin_dir.join("moleculec-mockv2");
    write_file(
        &v2_plugin,
        r#"#!/bin/sh
if [ "$1" = "--capabilities" ]; then
  cat <<'EOF'
{"capabilities_version":1,"ir_versions":[1,2],"formats":["json"],"features":["logical-integer-v1"],"api_flavor":"mock-v2","integers":[{"bits":64,"signed":false,"byte_order":"little"},{"bits":128,"signed":false,"byte_order":"big"}]}
EOF
  exit 0
fi
if [ "$1" = "--format" ]; then
  echo "JSON"
  exit 0
fi
printf "// MOCK_V2_GENERATED\n"
cat
"#,
    );
    make_executable(&v2_plugin);

    // 2. Legacy v1-only plugin: handles --format, rejects --capabilities.
    let v1_plugin = bin_dir.join("moleculec-mockv1");
    write_file(
        &v1_plugin,
        r#"#!/bin/sh
if [ "$1" = "--format" ]; then
  echo "JSON"
  exit 0
fi
if [ "$1" = "--capabilities" ]; then
  echo "unknown flag --capabilities" >&2
  exit 2
fi
printf "// MOCK_V1_GENERATED\n"
cat
"#,
    );
    make_executable(&v1_plugin);

    // 3. Partial v2 plugin: declares logical-integer-v1 but omits u128be.
    let partial_plugin = bin_dir.join("moleculec-mockpartial");
    write_file(
        &partial_plugin,
        r#"#!/bin/sh
if [ "$1" = "--capabilities" ]; then
  cat <<'EOF'
{"capabilities_version":1,"ir_versions":[1,2],"formats":["json"],"features":["logical-integer-v1"],"api_flavor":"mock-partial","integers":[{"bits":64,"signed":false,"byte_order":"little"}]}
EOF
  exit 0
fi
exit 1
"#,
    );
    make_executable(&partial_plugin);

    let int_schema = tmp.path().join("with_ints.mol");
    write_file(
        &int_schema,
        "integer Cap = u64;\ninteger Big = u128be;\ntable T { cap: Cap, big: Big, }\n",
    );
    let plain_schema = tmp.path().join("plain.mol");
    write_file(&plain_schema, "array Raw8 [byte; 8];\n");

    // Full v2 plugin succeeds on integer schema and receives IR v2 JSON on stdin.
    let ok_v2 = run_moleculec(
        [
            "--language",
            "mockv2",
            "--schema-file",
            int_schema.to_str().unwrap(),
        ],
        &[bin_dir.as_path()],
    );
    assert!(
        ok_v2.status.success(),
        "full v2 mock plugin failed: {}",
        String::from_utf8_lossy(&ok_v2.stderr)
    );
    let stdout_v2 = String::from_utf8(ok_v2.stdout).unwrap();
    assert!(stdout_v2.starts_with("// MOCK_V2_GENERATED\n"));
    let echoed_ir: Value =
        serde_json::from_str(stdout_v2.trim_start_matches("// MOCK_V2_GENERATED\n"))
            .expect("v2 plugin stdin should be valid JSON IR v2");
    assert_eq!(echoed_ir["ir_version"], json!(2));

    // Legacy v1 plugin works on plain schema (wire fallback).
    let ok_v1_plain = run_moleculec(
        [
            "--language",
            "mockv1",
            "--schema-file",
            plain_schema.to_str().unwrap(),
        ],
        &[bin_dir.as_path()],
    );
    assert!(
        ok_v1_plain.status.success(),
        "v1 plugin should work on plain schema: {}",
        String::from_utf8_lossy(&ok_v1_plain.stderr)
    );

    // Legacy v1 plugin MUST be rejected on integer schema with E_PLUGIN_CAPABILITY.
    let fail_v1_int = run_moleculec(
        [
            "--language",
            "mockv1",
            "--schema-file",
            int_schema.to_str().unwrap(),
        ],
        &[bin_dir.as_path()],
    );
    assert!(!fail_v1_int.status.success());
    assert!(
        String::from_utf8_lossy(&fail_v1_int.stderr).contains("E_PLUGIN_CAPABILITY"),
        "expected E_PLUGIN_CAPABILITY for v1 plugin on integer schema, got: {}",
        String::from_utf8_lossy(&fail_v1_int.stderr)
    );

    // Partial v2 plugin missing u128be MUST be rejected with E_PLUGIN_CAPABILITY.
    let fail_partial = run_moleculec(
        [
            "--language",
            "mockpartial",
            "--schema-file",
            int_schema.to_str().unwrap(),
        ],
        &[bin_dir.as_path()],
    );
    assert!(!fail_partial.status.success());
    let partial_err = String::from_utf8_lossy(&fail_partial.stderr);
    assert!(
        partial_err.contains("E_PLUGIN_CAPABILITY") && partial_err.contains("Big"),
        "expected E_PLUGIN_CAPABILITY naming unsupported type Big, got: {partial_err}"
    );
}

// TEST-MAP: MOL-PR122-08
#[test]
fn mol_pr122_08_bounded_plugin_timeout_kills_hanging_plugin() {
    let tmp = tempdir().expect("tempdir");
    let bin_dir = tmp.path().join("bin");
    fs::create_dir_all(&bin_dir).unwrap();

    let hang_plugin = bin_dir.join("moleculec-mockhang");
    write_file(
        &hang_plugin,
        r#"#!/bin/sh
if [ "$1" = "--capabilities" ]; then
  cat <<'EOF'
{"capabilities_version":1,"ir_versions":[1,2],"formats":["json"],"features":["logical-integer-v1"],"api_flavor":"mock-hang","integers":[{"bits":64,"signed":false,"byte_order":"little"}]}
EOF
  exit 0
fi
exec sleep 30
"#,
    );
    make_executable(&hang_plugin);

    let schema = tmp.path().join("hang.mol");
    write_file(&schema, "integer Cap = u64;\n");

    let start = Instant::now();
    let res = run_moleculec(
        [
            "--language",
            "mockhang",
            "--plugin-timeout",
            "1",
            "--schema-file",
            schema.to_str().unwrap(),
        ],
        &[bin_dir.as_path()],
    );
    let elapsed = start.elapsed();

    assert!(!res.status.success(), "hanging plugin must fail on timeout");
    assert!(
        elapsed < Duration::from_secs(8),
        "plugin timeout=1s should abort promptly, took {elapsed:?}"
    );
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(
        stderr.contains("E_PLUGIN_GENERATION") && stderr.to_lowercase().contains("timed out"),
        "expected E_PLUGIN_GENERATION timeout diagnostic, got: {stderr}"
    );
}
