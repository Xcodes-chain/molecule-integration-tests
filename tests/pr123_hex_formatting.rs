//! Integration tests for [`nervosnetwork/molecule#123`](https://github.com/nervosnetwork/molecule/pull/123):
//! `chore(deps): upgrade faster-hex to 2.1 and use zero-alloc Hex formatting`.
//!
//! All tests run against the external `MOLECULE_ROOT` / `MOLECULEC_BIN_DIR`
//! checkout so the exact same suite fails (RED) against `master` and passes
//! (GREEN) against `pr-123`.

use molecule::prelude::*;
use molecule_integration_tests::{ckb_sample, molecule_root, run_moleculec, write_file};
use std::{path::Path, process::Command};
use tempfile::tempdir;

/// Independent lowercase hex oracle without calling `molecule` or `faster-hex`.
fn independent_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn run_pr123_probe(
    crate_name: &str,
    nostd: bool,
    extra_files: &[(&str, &[u8])],
    lib_rs: &str,
    main_rs: &str,
) -> String {
    let tmp = tempdir().expect("tempdir");
    let mol_rust = molecule_root()
        .join("bindings/rust")
        .canonicalize()
        .expect("canonicalize MOLECULE_ROOT/bindings/rust");

    let dep_line = if nostd {
        format!(
            r#"molecule = {{ path = "{}", default-features = false, features = ["bytes_vec"] }}"#,
            mol_rust.display()
        )
    } else {
        format!(r#"molecule = {{ path = "{}" }}"#, mol_rust.display())
    };

    let cargo_toml = format!(
        r#"[workspace]

[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2021"

[dependencies]
{dep_line}
"#
    );

    write_file(&tmp.path().join("Cargo.toml"), cargo_toml);
    for (rel, content) in extra_files {
        write_file(&tmp.path().join(rel), content);
    }
    write_file(&tmp.path().join("src/lib.rs"), lib_rs);
    write_file(&tmp.path().join("src/main.rs"), main_rs);

    let cache_subdir = if nostd {
        "target/subcrates-pr123-nostd"
    } else {
        "target/subcrates-pr123-std"
    };
    let shared_target = Path::new(env!("CARGO_MANIFEST_DIR")).join(cache_subdir);

    let out = Command::new("cargo")
        .args(["run", "--quiet", "-j", "2", "--manifest-path"])
        .arg(tmp.path().join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &shared_target)
        .output()
        .expect("invoke cargo run for pr123 probe");
    assert!(
        out.status.success(),
        "probe {crate_name} failed ({}):\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("UTF-8 probe stdout")
}

// TEST-MAP: MOL-PR123-01
#[test]
fn mol_pr123_01_codegen_emits_zero_alloc_fmt_hex_instead_of_hex_string() {
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/ckb_sample.mol");
    let out = run_moleculec(
        [
            "--language",
            "rust",
            "--schema-file",
            schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "moleculec --language rust failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let generated = String::from_utf8(out.stdout).expect("UTF-8 generated Rust");
    let compact: String = generated.chars().filter(|c| !c.is_whitespace()).collect();

    assert!(
        compact.contains("molecule::fmt_hex"),
        "expected generated Rust Display/LowerHex to call `molecule::fmt_hex`"
    );
    assert!(
        !compact.contains("molecule::hex_string") && !compact.contains("hex_string("),
        "generated Rust should no longer allocate intermediate strings via `hex_string`"
    );
}

// TEST-MAP: MOL-PR123-02
#[test]
fn mol_pr123_02_std_generated_bindings_display_and_lowerhex_across_lengths() {
    let tmp = tempdir().expect("tempdir");
    let schema = tmp.path().join("hex_lengths.mol");
    write_file(
        &schema,
        r#"
array Arr1 [byte; 1];
array Arr32 [byte; 32];
array Arr128 [byte; 128];
array Arr129 [byte; 129];
array Arr257 [byte; 257];
vector DynBytes <byte>;
"#,
    );

    let gen = run_moleculec(
        [
            "--language",
            "rust",
            "--schema-file",
            schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        gen.status.success(),
        "moleculec --language rust failed: {}",
        String::from_utf8_lossy(&gen.stderr)
    );

    let lib_rs = r#"
use molecule::prelude::*;

#[allow(clippy::all, dead_code, unused_imports)]
pub mod hex_lengths {
    include!("hex_lengths.rs");
}

pub fn pattern_bytes(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i as u8).wrapping_mul(37)).wrapping_add(13))
        .collect()
}

pub fn emit_all_cases() -> Vec<(String, String, String, String)> {
    let mut rows = Vec::new();

    macro_rules! check_arr {
        ($ty:ident, $len:expr) => {{
            let raw = pattern_bytes($len);
            let mut arr = [Byte::new(0); $len];
            for (dst, &b) in arr.iter_mut().zip(raw.iter()) {
                *dst = Byte::new(b);
            }
            let ent = hex_lengths::$ty::new_builder().set(arr).build();
            rows.push((
                format!("ARR:{}", stringify!($ty)),
                format!("{ent}"),
                format!("{ent:x}"),
                format!("{ent:#x}"),
            ));
            let rdr = ent.as_reader();
            rows.push((
                format!("ARR_RDR:{}", stringify!($ty)),
                format!("{rdr}"),
                format!("{rdr:x}"),
                format!("{rdr:#x}"),
            ));
        }};
    }

    check_arr!(Arr1, 1);
    check_arr!(Arr32, 32);
    check_arr!(Arr128, 128);
    check_arr!(Arr129, 129);
    check_arr!(Arr257, 257);

    for len in [0usize, 1, 32, 128, 129, 257, 4096] {
        let raw = pattern_bytes(len);
        let items: Vec<Byte> = raw.iter().copied().map(Byte::new).collect();
        let ent = hex_lengths::DynBytes::new_builder().set(items).build();
        rows.push((
            format!("VEC:{len}"),
            format!("{ent}"),
            format!("{ent:x}"),
            format!("{ent:#x}"),
        ));
        let rdr = ent.as_reader();
        rows.push((
            format!("VEC_RDR:{len}"),
            format!("{rdr}"),
            format!("{rdr:x}"),
            format!("{rdr:#x}"),
        ));
    }

    // Directly exercise molecule::fmt_hex so master fails cleanly on missing API.
    struct DirectHex<'a>(&'a [u8]);
    impl core::fmt::Display for DirectHex<'_> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            molecule::fmt_hex(self.0, f)
        }
    }
    let sample = pattern_bytes(257);
    let direct = format!("{}", DirectHex(&sample));
    rows.push(("DIRECT:257".to_string(), direct.clone(), direct.clone(), format!("0x{direct}")));
    rows
}
"#;

    let main_rs = r#"fn main() {
    for (label, disp, low, alt) in pr123_std_probe::emit_all_cases() {
        println!("{label}|{disp}|{low}|{alt}");
    }
}
"#;

    let stdout = run_pr123_probe(
        "pr123-std-probe",
        false,
        &[("src/hex_lengths.rs", &gen.stdout)],
        lib_rs,
        main_rs,
    );

    let pattern = |len: usize| -> Vec<u8> {
        (0..len)
            .map(|i| ((i as u8).wrapping_mul(37)).wrapping_add(13))
            .collect()
    };

    let mut checked = 0usize;
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts.len(), 4, "malformed probe line: {line}");
        let (label, disp, low, alt) = (parts[0], parts[1], parts[2], parts[3]);

        if let Some(ty) = label
            .strip_prefix("ARR:")
            .or_else(|| label.strip_prefix("ARR_RDR:"))
        {
            let is_reader = label.starts_with("ARR_RDR:");
            let len: usize = ty.strip_prefix("Arr").unwrap().parse().unwrap();
            let raw = pattern(len);
            let hex = independent_hex(&raw);
            let type_name = if is_reader {
                format!("{ty}Reader")
            } else {
                ty.to_string()
            };
            assert_eq!(
                disp,
                format!("{type_name}(0x{hex})"),
                "Display mismatch for {label}"
            );
            assert_eq!(low, hex, "LowerHex mismatch for {label}");
            assert_eq!(alt, format!("0x{hex}"), "Alt LowerHex mismatch for {label}");
            checked += 1;
        } else if let Some(len_str) = label
            .strip_prefix("VEC:")
            .or_else(|| label.strip_prefix("VEC_RDR:"))
        {
            let is_reader = label.starts_with("VEC_RDR:");
            let len: usize = len_str.parse().unwrap();
            let raw = pattern(len);
            let raw_hex = independent_hex(&raw);
            let mut wire = (len as u32).to_le_bytes().to_vec();
            wire.extend_from_slice(&raw);
            let wire_hex = independent_hex(&wire);
            let type_name = if is_reader {
                "DynBytesReader"
            } else {
                "DynBytes"
            };
            assert_eq!(
                disp,
                format!("{type_name}(0x{raw_hex})"),
                "Display mismatch for {label}"
            );
            assert_eq!(low, wire_hex, "LowerHex mismatch for {label}");
            assert_eq!(
                alt,
                format!("0x{wire_hex}"),
                "Alt LowerHex mismatch for {label}"
            );
            checked += 1;
        } else if label == "DIRECT:257" {
            let expected = independent_hex(&pattern(257));
            assert_eq!(disp, expected);
            assert_eq!(low, expected);
            assert_eq!(alt, format!("0x{expected}"));
            checked += 1;
        }
    }
    assert_eq!(
        checked, 25,
        "expected 5*2 arrays + 7*2 vectors + 1 direct case = 25 verified rows"
    );
}

// TEST-MAP: MOL-PR123-03
#[test]
fn mol_pr123_03_nostd_chunked_fmt_hex_and_hex_string_boundaries() {
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/ckb_sample.mol");
    let gen = run_moleculec(
        [
            "--language",
            "rust",
            "--schema-file",
            schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        gen.status.success(),
        "moleculec --language rust failed: {}",
        String::from_utf8_lossy(&gen.stderr)
    );

    let lib_rs = r#"#![no_std]
extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use core::fmt;
use molecule::prelude::*;

#[allow(clippy::all, dead_code, unused_imports)]
pub mod ckb_sample {
    include!("ckb_sample.rs");
}

struct FmtHexWrap<'a>(&'a [u8]);

impl fmt::LowerHex for FmtHexWrap<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            f.write_str("0x")?;
        }
        molecule::fmt_hex(self.0, f)
    }
}

pub fn run_nostd_hex_matrix() -> Vec<(usize, String, String, String, String)> {
    let mut rows = Vec::new();
    for len in [0usize, 1, 127, 128, 129, 255, 256, 257, 513] {
        let raw: Vec<u8> = (0..len)
            .map(|i| ((i as u8).wrapping_mul(53)).wrapping_add(7))
            .collect();
        let h_str = molecule::hex_string(&raw);
        let fmt_low = format!("{:x}", FmtHexWrap(&raw));
        let fmt_alt = format!("{:#x}", FmtHexWrap(&raw));

        let items: Vec<Byte> = raw.iter().copied().map(Byte::new).collect();
        let b_ent = ckb_sample::Bytes::new_builder().set(items).build();
        let b_disp = format!("{b_ent}");
        rows.push((len, h_str, fmt_low, fmt_alt, b_disp));
    }
    rows
}
"#;

    let main_rs = r#"fn main() {
    for (len, h_str, fmt_low, fmt_alt, b_disp) in pr123_nostd_probe::run_nostd_hex_matrix() {
        println!("{len}|{h_str}|{fmt_low}|{fmt_alt}|{b_disp}");
    }
}
"#;

    let stdout = run_pr123_probe(
        "pr123-nostd-probe",
        true,
        &[("src/ckb_sample.rs", &gen.stdout)],
        lib_rs,
        main_rs,
    );

    let expected_lens = [0usize, 1, 127, 128, 129, 255, 256, 257, 513];
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), expected_lens.len());

    for (line, &expected_len) in lines.iter().zip(expected_lens.iter()) {
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts.len(), 5, "malformed nostd line: {line}");
        let len: usize = parts[0].parse().unwrap();
        assert_eq!(len, expected_len);

        let raw: Vec<u8> = (0..len)
            .map(|i| ((i as u8).wrapping_mul(53)).wrapping_add(7))
            .collect();
        let expected_hex = independent_hex(&raw);

        assert_eq!(
            parts[1], expected_hex,
            "no_std hex_string mismatch at len={len}"
        );
        assert_eq!(
            parts[2], expected_hex,
            "no_std fmt_hex {{:x}} mismatch at len={len}"
        );
        assert_eq!(
            parts[3],
            format!("0x{expected_hex}"),
            "no_std fmt_hex {{:#x}} mismatch at len={len}"
        );
        assert_eq!(
            parts[4],
            format!("Bytes(0x{expected_hex})"),
            "no_std generated Bytes Display mismatch at len={len}"
        );
    }
}

// TEST-MAP: MOL-PR123-04
#[test]
fn mol_pr123_04_envelope_formatting_parity_with_master_baseline() {
    // 1. Capture baseline outputs from this crate's master-compiled bindings.
    let make_byte32 = |fill: u8| {
        ckb_sample::Byte32::new_builder()
            .set([Byte::new(fill); 32])
            .build()
    };
    let make_u32 = |val: u32| {
        ckb_sample::Uint32::new_builder()
            .set(val.to_le_bytes().map(Byte::new))
            .build()
    };
    let make_u64 = |val: u64| {
        ckb_sample::Uint64::new_builder()
            .set(val.to_le_bytes().map(Byte::new))
            .build()
    };
    let make_bytes = |data: &[u8]| {
        let items: Vec<Byte> = data.iter().copied().map(Byte::new).collect();
        ckb_sample::Bytes::new_builder().set(items).build()
    };

    let long_args: Vec<u8> = (0..300u16).map(|i| (i & 0xff) as u8).collect();
    let script = ckb_sample::Script::new_builder()
        .code_hash(make_byte32(0x42))
        .hash_type(Byte::new(2))
        .args(make_bytes(&long_args))
        .build();
    let output_cell = ckb_sample::CellOutput::new_builder()
        .capacity(make_u64(6_100_000_000))
        .lock(script.clone())
        .build();
    let master_env = ckb_sample::Envelope::new_builder()
        .version(make_u32(1))
        .output(output_cell)
        .payload(
            ckb_sample::Payload::new_builder()
                .set(ckb_sample::PayloadUnion::Script(script))
                .build(),
        )
        .note(
            ckb_sample::BytesOpt::new_builder()
                .set(Some(make_bytes(b"pr123-compat")))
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
                .push(make_bytes(b""))
                .push(make_bytes(b"chunk-two"))
                .build(),
        )
        .build();

    let master_rdr = master_env.as_reader();
    let expected = [
        ("ENT_DISP", format!("{master_env}")),
        ("ENT_LOW", format!("{master_env:x}")),
        ("ENT_ALT", format!("{master_env:#x}")),
        ("RDR_DISP", format!("{master_rdr}")),
        ("RDR_LOW", format!("{master_rdr:x}")),
        ("RDR_ALT", format!("{master_rdr:#x}")),
    ];

    // 2. Generate & run identical Envelope against target MOLECULE_ROOT (pr-123).
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/ckb_sample.mol");
    let gen = run_moleculec(
        [
            "--language",
            "rust",
            "--schema-file",
            schema.to_str().unwrap(),
        ],
        &[],
    );
    assert!(
        gen.status.success(),
        "moleculec --language rust failed: {}",
        String::from_utf8_lossy(&gen.stderr)
    );
    let gen_src = String::from_utf8(gen.stdout.clone()).expect("UTF-8 rust output");
    let compact: String = gen_src.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        compact.contains("molecule::fmt_hex"),
        "target checkout must emit molecule::fmt_hex for PR #123 parity verification"
    );

    let lib_rs = r#"
use molecule::prelude::*;

#[allow(clippy::all, dead_code, unused_imports)]
pub mod ckb_sample {
    include!("ckb_sample.rs");
}

pub fn format_envelope() -> Vec<(&'static str, String)> {
    let make_byte32 = |fill: u8| {
        ckb_sample::Byte32::new_builder()
            .set([Byte::new(fill); 32])
            .build()
    };
    let make_u32 = |val: u32| {
        ckb_sample::Uint32::new_builder()
            .set(val.to_le_bytes().map(Byte::new))
            .build()
    };
    let make_u64 = |val: u64| {
        ckb_sample::Uint64::new_builder()
            .set(val.to_le_bytes().map(Byte::new))
            .build()
    };
    let make_bytes = |data: &[u8]| {
        let items: Vec<Byte> = data.iter().copied().map(Byte::new).collect();
        ckb_sample::Bytes::new_builder().set(items).build()
    };

    let long_args: Vec<u8> = (0..300u16).map(|i| (i & 0xff) as u8).collect();
    let script = ckb_sample::Script::new_builder()
        .code_hash(make_byte32(0x42))
        .hash_type(Byte::new(2))
        .args(make_bytes(&long_args))
        .build();
    let output_cell = ckb_sample::CellOutput::new_builder()
        .capacity(make_u64(6_100_000_000))
        .lock(script.clone())
        .build();
    let env = ckb_sample::Envelope::new_builder()
        .version(make_u32(1))
        .output(output_cell)
        .payload(
            ckb_sample::Payload::new_builder()
                .set(ckb_sample::PayloadUnion::Script(script))
                .build(),
        )
        .note(
            ckb_sample::BytesOpt::new_builder()
                .set(Some(make_bytes(b"pr123-compat")))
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
                .push(make_bytes(b""))
                .push(make_bytes(b"chunk-two"))
                .build(),
        )
        .build();

    let rdr = env.as_reader();
    vec![
        ("ENT_DISP", format!("{env}")),
        ("ENT_LOW", format!("{env:x}")),
        ("ENT_ALT", format!("{env:#x}")),
        ("RDR_DISP", format!("{rdr}")),
        ("RDR_LOW", format!("{rdr:x}")),
        ("RDR_ALT", format!("{rdr:#x}")),
    ]
}
"#;

    let main_rs = r#"fn main() {
    for (k, v) in pr123_parity_probe::format_envelope() {
        println!("{k}={v}");
    }
}
"#;

    let stdout = run_pr123_probe(
        "pr123-parity-probe",
        false,
        &[("src/ckb_sample.rs", &gen.stdout)],
        lib_rs,
        main_rs,
    );

    let actual: Vec<(&str, &str)> = stdout
        .lines()
        .map(|l| l.split_once('=').expect("KEY=VAL line"))
        .collect();
    assert_eq!(actual.len(), expected.len());
    for ((ek, ev), (ak, av)) in expected.iter().zip(actual.iter()) {
        assert_eq!(ek, ak);
        assert_eq!(
            av, ev,
            "PR #123 formatted output drifted from master baseline for {ek}"
        );
    }
}
