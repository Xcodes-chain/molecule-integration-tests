//! Integration tests for [`nervosnetwork/molecule#121`](https://github.com/nervosnetwork/molecule/pull/121):
//! `fix(codegen): atomically replace directory outputs and preserve file metadata`.
//!
//! Designed to work against the public `molecule_codegen::Compiler` API on both
//! `master` (expected RED on unfixed bugs) and `PR #121` (expected GREEN).

use molecule_codegen::{Compiler, IntermediateFormat, Language};
use molecule_integration_tests::write_file;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    thread,
    time::Duration,
};
use tempfile::tempdir;

fn compile_schema_to_dir(
    schema: &std::path::Path,
    out_dir: &std::path::Path,
) -> Result<(), String> {
    Compiler::new()
        .input_schema_file(schema)
        .generate_code(Language::Rust)
        .output_dir(out_dir)
        .run()
}

fn export_json_ir(schema: &std::path::Path) -> Vec<u8> {
    let dir = tempdir().expect("ir tempdir");
    Compiler::new()
        .input_schema_file(schema)
        .generate_intermediate(IntermediateFormat::JSON)
        .output_dir(dir.path())
        .run()
        .expect("export JSON IR");
    let stem = schema.file_stem().unwrap().to_str().unwrap();
    fs::read(dir.path().join(format!("{stem}.json"))).expect("read exported IR")
}

// TEST-MAP: MOL-PR121-01
#[test]
fn mol_pr121_01_identical_regeneration_is_noop_preserving_inode_and_mtime() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("noop.mol");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();
    write_file(&schema, "array Fixed4 [byte; 4];\n");

    compile_schema_to_dir(&schema, &out_dir).expect("initial compile");
    let out_file = out_dir.join("noop.rs");
    let before = fs::metadata(&out_file).expect("stat before");

    // Sleep so a destructive rewrite would measurably advance mtime.
    thread::sleep(Duration::from_millis(50));

    compile_schema_to_dir(&schema, &out_dir).expect("second identical compile");
    let after = fs::metadata(&out_file).expect("stat after");

    assert_eq!(
        before.ino(),
        after.ino(),
        "identical output should not replace the inode"
    );
    assert_eq!(
        (before.mtime(), before.mtime_nsec()),
        (after.mtime(), after.mtime_nsec()),
        "identical output should be a no-op without rewriting mtime"
    );
}

// TEST-MAP: MOL-PR121-02
#[test]
fn mol_pr121_02_atomic_replacement_updates_content_without_staging_leaks() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("atomic.mol");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();

    write_file(&schema, "array Alpha [byte; 4];\n");
    compile_schema_to_dir(&schema, &out_dir).expect("v1 compile");
    let out_file = out_dir.join("atomic.rs");
    let v1_content = fs::read_to_string(&out_file).unwrap();
    let v1_ino = fs::metadata(&out_file).unwrap().ino();
    assert!(v1_content.contains("Alpha"));

    write_file(&schema, "array Beta [byte; 8];\n");
    compile_schema_to_dir(&schema, &out_dir).expect("v2 compile");
    let v2_content = fs::read_to_string(&out_file).unwrap();
    let v2_ino = fs::metadata(&out_file).unwrap().ino();
    assert!(v2_content.contains("Beta"));
    assert!(!v2_content.contains("Alpha"));
    assert_ne!(
        v1_ino, v2_ino,
        "atomic rename replacement should publish a fresh inode"
    );

    // Ensure no leftover temporary staging files remain in out_dir.
    let entries: Vec<String> = fs::read_dir(&out_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["atomic.rs".to_string()]);
}

// TEST-MAP: MOL-PR121-03
#[test]
fn mol_pr121_03_rejects_multiply_linked_output_and_preserves_both_links() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("linked.mol");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();

    write_file(&schema, "array Orig [byte; 4];\n");
    compile_schema_to_dir(&schema, &out_dir).expect("initial compile");
    let out_file = out_dir.join("linked.rs");
    let orig_content = fs::read(&out_file).unwrap();

    // Create a second hard link (nlink == 2).
    let sibling_link = tmp.path().join("sibling_hardlink.rs");
    fs::hard_link(&out_file, &sibling_link).expect("create hard link");
    assert_eq!(fs::metadata(&out_file).unwrap().nlink(), 2);

    // Mutate schema and attempt regeneration: must be rejected without clobbering either link.
    write_file(&schema, "array Updated [byte; 8];\n");
    let err = compile_schema_to_dir(&schema, &out_dir)
        .expect_err("replacing multiply-linked output file must fail");
    assert!(
        err.contains("E_OUTPUT"),
        "expected E_OUTPUT error for hard-linked target, got: {err}"
    );
    assert_eq!(
        fs::read(&out_file).unwrap(),
        orig_content,
        "original output path must remain untouched on hard-link rejection"
    );
    assert_eq!(
        fs::read(&sibling_link).unwrap(),
        orig_content,
        "sibling hard link must remain untouched on hard-link rejection"
    );
}

// TEST-MAP: MOL-PR121-04
#[test]
fn mol_pr121_04_preserves_unix_permissions_across_atomic_replacement() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("perms.mol");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();

    let out_file = out_dir.join("perms.rs");
    write_file(&out_file, "// initial placeholder\n");
    fs::set_permissions(&out_file, fs::Permissions::from_mode(0o640)).expect("chmod 0640");
    assert_eq!(fs::metadata(&out_file).unwrap().mode() & 0o777, 0o640);

    write_file(&schema, "array PermsType [byte; 4];\n");
    compile_schema_to_dir(&schema, &out_dir).expect("replace with preserved mode");

    let new_content = fs::read_to_string(&out_file).unwrap();
    assert!(new_content.contains("PermsType"));
    let new_mode = fs::metadata(&out_file).unwrap().mode() & 0o777;
    assert_eq!(
        new_mode, 0o640,
        "atomic replacement must preserve existing file mode 0o640, got 0o{new_mode:o}"
    );
}

// TEST-MAP: MOL-PR121-05
#[test]
fn mol_pr121_05_replaces_symlink_target_while_preserving_symlink() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("sym.mol");
    let real_dir = tmp.path().join("real");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&real_dir).unwrap();
    fs::create_dir_all(&out_dir).unwrap();

    let real_target = real_dir.join("target.rs");
    write_file(&real_target, "// old target\n");
    let symlink_path = out_dir.join("sym.rs");
    std::os::unix::fs::symlink("../real/target.rs", &symlink_path).expect("create symlink");

    write_file(&schema, "array SymType [byte; 4];\n");
    compile_schema_to_dir(&schema, &out_dir).expect("compile through symlink");

    assert!(
        fs::symlink_metadata(&symlink_path)
            .unwrap()
            .file_type()
            .is_symlink(),
        "symlink in output dir must remain a symlink rather than being clobbered"
    );
    let target_content = fs::read_to_string(&real_target).unwrap();
    assert!(
        target_content.contains("SymType"),
        "symlink target file should receive the atomically replaced code"
    );
}

// TEST-MAP: MOL-PR121-06
#[test]
fn mol_pr121_06_rejects_path_traversal_namespace_from_ir() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("safe_name.mol");
    write_file(&schema, "array Safe [byte; 4];\n");

    let ir_bytes = export_json_ir(&schema);
    let mut ir_json: serde_json::Value = serde_json::from_slice(&ir_bytes).unwrap();
    ir_json["namespace"] = serde_json::Value::String("../escaped_output".to_string());
    let malicious_ir = serde_json::to_vec(&ir_json).unwrap();

    let nested_out = tmp.path().join("sandbox/out");
    fs::create_dir_all(&nested_out).unwrap();
    let escaped_path = tmp.path().join("sandbox/escaped_output.rs");

    let result = Compiler::new()
        .input_intermediate(IntermediateFormat::JSON, malicious_ir)
        .generate_code(Language::Rust)
        .output_dir(&nested_out)
        .run();

    assert!(
        result.is_err(),
        "path-traversal namespace in IR must be rejected"
    );
    let err = result.unwrap_err();
    assert!(
        err.contains("E_OUTPUT"),
        "expected E_OUTPUT error for invalid namespace, got: {err}"
    );
    assert!(
        !escaped_path.exists(),
        "escaped file must never be created outside output_dir"
    );
}

// TEST-MAP: MOL-PR121-07
#[test]
fn mol_pr121_07_intermediate_input_writes_to_output_dir_without_panicking() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("from_ir.mol");
    write_file(&schema, "array FromIr [byte; 4];\n");

    let ir_bytes = export_json_ir(&schema);
    let out_dir = tmp.path().join("out_from_ir");
    fs::create_dir_all(&out_dir).unwrap();

    Compiler::new()
        .input_intermediate(IntermediateFormat::JSON, ir_bytes)
        .generate_code(Language::Rust)
        .output_dir(&out_dir)
        .run()
        .expect("Input::Intermediate + Output::Directory must succeed without panicking");

    let out_file = out_dir.join("from_ir.rs");
    let generated = fs::read_to_string(&out_file).expect("generated file from IR");
    assert!(generated.contains("FromIr"));
}

// TEST-MAP: MOL-PR121-08
#[test]
fn mol_pr121_08_rejects_readonly_output_file_without_modifying_or_leaking() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("readonly.mol");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&out_dir).unwrap();

    write_file(&schema, "array ReadOnlyOrig [byte; 4];\n");
    compile_schema_to_dir(&schema, &out_dir).expect("initial compile");
    let out_file = out_dir.join("readonly.rs");
    let orig_content = fs::read(&out_file).unwrap();

    // Mark the existing output file read-only (0o444).
    fs::set_permissions(&out_file, fs::Permissions::from_mode(0o444)).expect("chmod 0444");
    assert_eq!(fs::metadata(&out_file).unwrap().mode() & 0o777, 0o444);

    // Mutate schema and attempt to replace the read-only target.
    write_file(&schema, "array ReadOnlyUpdated [byte; 8];\n");
    let res = compile_schema_to_dir(&schema, &out_dir);

    let after_content = fs::read(&out_file).unwrap();
    let after_mode = fs::metadata(&out_file).unwrap().mode() & 0o777;
    let entries: Vec<String> = fs::read_dir(&out_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();

    // Restore write bit before assertions so tempdir cleanup always succeeds.
    let _ = fs::set_permissions(&out_file, fs::Permissions::from_mode(0o644));

    let err = res.expect_err("replacing a read-only 0o444 output file must fail");
    assert!(
        err.contains("E_OUTPUT"),
        "expected E_OUTPUT error for read-only output file, got: {err}"
    );
    assert_eq!(
        after_content, orig_content,
        "read-only output file content must remain intact"
    );
    assert_eq!(
        after_mode, 0o444,
        "read-only output file mode must remain 0o444"
    );
    assert_eq!(
        entries,
        vec!["readonly.rs".to_string()],
        "no temporary staging files may leak after read-only rejection"
    );
}
