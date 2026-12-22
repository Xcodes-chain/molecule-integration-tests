use molecule_codegen::{Compiler, IntermediateFormat, Language};
use molecule_integration_tests::{c_include_dir, run_moleculec, write_file};
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

// TEST-MAP: MOL-CLI-01
#[test]
fn mol_cli_01_multifile_import_ir_export_and_recover() {
    let tmp = tempdir().expect("tempdir");
    let base_schema = tmp.path().join("base.mol");
    let root_schema = tmp.path().join("root.mol");
    write_file(
        &base_schema,
        "array Byte32 [byte; 32];\nvector Bytes <byte>;\n",
    );
    write_file(
        &root_schema,
        "import base;\ntable Record {\n    id: Byte32,\n    data: Bytes,\n}\n",
    );

    // JSON IR export is deterministic and recovers back to a valid AST.
    let json_1 = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            root_schema.to_str().unwrap(),
        ],
        &[],
    );
    let json_2 = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            root_schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        json_1.status.success(),
        "json IR export failed: {}",
        String::from_utf8_lossy(&json_1.stderr)
    );
    assert_eq!(
        json_1.stdout, json_2.stdout,
        "JSON IR must be deterministic"
    );
    let parsed: serde_json::Value = serde_json::from_slice(&json_1.stdout).expect("valid JSON IR");
    assert!(parsed.is_object(), "expected JSON object IR, got {parsed}");
    IntermediateFormat::JSON
        .recover(&json_1.stdout)
        .expect("IntermediateFormat::JSON::recover should succeed");

    // YAML IR export also succeeds and recovers.
    let yaml = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "yaml",
            "--schema-file",
            root_schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        yaml.status.success(),
        "yaml IR export failed: {}",
        String::from_utf8_lossy(&yaml.stderr)
    );
    IntermediateFormat::YAML
        .recover(&yaml.stdout)
        .expect("IntermediateFormat::YAML::recover should succeed");
}

// TEST-MAP: MOL-CLI-02
#[test]
fn mol_cli_02_builtin_plugins_match_library_compiler_output() {
    let tmp = tempdir().expect("tempdir");
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/ckb_sample.mol");

    for (lang_flag, lang_enum, ext) in [
        ("rust", Language::Rust, "rs"),
        ("c", Language::C, "h"),
        ("rust-lazy-reader", Language::RustLazyReader, "rs"),
    ] {
        let cli_out = run_moleculec(
            [
                "--language",
                lang_flag,
                "--schema-file",
                schema.to_str().unwrap(),
            ],
            &[],
        );
        assert!(
            cli_out.status.success(),
            "moleculec --language {lang_flag} failed: {}",
            String::from_utf8_lossy(&cli_out.stderr)
        );

        let api_dir = tmp.path().join(lang_flag);
        fs::create_dir_all(&api_dir).unwrap();
        Compiler::new()
            .input_schema_file(&schema)
            .generate_code(lang_enum)
            .output_dir(&api_dir)
            .run()
            .unwrap();
        let api_bytes = fs::read(api_dir.join(format!("ckb_sample.{ext}"))).unwrap();

        assert_eq!(
            cli_out.stdout, api_bytes,
            "CLI plugin output for {lang_flag} diverged from library Compiler output"
        );
    }
}

// TEST-MAP: MOL-CLI-03
#[test]
fn mol_cli_03_negative_cli_and_schema_diagnostics() {
    let tmp = tempdir().expect("tempdir");

    // 1. Missing schema file.
    let missing = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            tmp.path().join("does_not_exist.mol").to_str().unwrap(),
        ],
        &[],
    );
    assert!(!missing.status.success());

    // 2. Syntax error in schema.
    let bad_syntax = tmp.path().join("bad_syntax.mol");
    write_file(&bad_syntax, "table Broken { field: byte ");
    let out_syntax = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            bad_syntax.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!out_syntax.status.success());

    // 3. Undefined type reference.
    let undef = tmp.path().join("undef.mol");
    write_file(&undef, "table UsesMissing { x: NoSuchType, }\n");
    let out_undef = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            undef.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!out_undef.status.success());

    // 4. Cyclic import.
    let cyc_a = tmp.path().join("cyc_a.mol");
    let cyc_b = tmp.path().join("cyc_b.mol");
    write_file(&cyc_a, "import cyc_b;\narray A [byte; 2];\n");
    write_file(&cyc_b, "import cyc_a;\narray B [byte; 2];\n");
    let out_cyc = run_moleculec(
        [
            "--language",
            "-",
            "--format",
            "json",
            "--schema-file",
            cyc_a.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!out_cyc.status.success());

    // 5. Invalid CLI flag combinations & missing plugin.
    let valid = tmp.path().join("valid.mol");
    write_file(&valid, "array A [byte; 4];\n");
    let bad_combo = run_moleculec(
        [
            "--language",
            "rust",
            "--format",
            "json",
            "--schema-file",
            valid.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!bad_combo.status.success());

    let no_plugin = run_moleculec(
        [
            "--language",
            "definitely-nonexistent-plugin",
            "--schema-file",
            valid.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!no_plugin.status.success());
    assert!(
        String::from_utf8_lossy(&no_plugin.stderr).contains("no such plugin"),
        "expected missing plugin diagnostic, got: {}",
        String::from_utf8_lossy(&no_plugin.stderr)
    );
}

// TEST-MAP: MOL-CLI-04
#[test]
fn mol_cli_04_generated_c_header_compiles_cleanly_under_strict_c11() {
    let tmp = tempdir().expect("tempdir");
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/ckb_sample.mol");

    let out = run_moleculec(
        ["--language", "c", "--schema-file", schema.to_str().unwrap()],
        &[],
    );
    assert!(out.status.success());
    write_file(&tmp.path().join("ckb_sample.h"), &out.stdout);
    let probe_c = tmp.path().join("probe.c");
    write_file(
        &probe_c,
        "#include \"ckb_sample.h\"\nint ok(void) { return 0; }\n",
    );

    let cc = Command::new("gcc")
        .args([
            "-fsyntax-only",
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Wno-unused-parameter",
            "-Werror",
            "-I",
            c_include_dir().to_str().unwrap(),
            "-I",
            tmp.path().to_str().unwrap(),
            probe_c.to_str().unwrap(),
        ])
        .output()
        .expect("run gcc syntax check");
    assert!(
        cc.status.success(),
        "gcc strict C11 syntax check failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
}
