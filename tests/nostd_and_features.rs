//! Standalone `#![no_std]` + `alloc` + `bytes_vec` integration tests matching
//! CKB on-chain script build settings.

use molecule::prelude::*;
use molecule_integration_tests::{ckb_sample, molecule_root, run_moleculec, write_file};
use std::{path::Path, process::Command};
use tempfile::tempdir;

struct ProbeOutput {
    wire_hex: String,
    hex_string_out: String,
    display_out: String,
}

fn run_nostd_bytes_vec_probe() -> ProbeOutput {
    let tmp = tempdir().expect("tempdir");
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

    let mol_rust = molecule_root()
        .join("bindings/rust")
        .canonicalize()
        .expect("canonicalize molecule bindings/rust path");

    let cargo_toml = format!(
        r#"[workspace]

[package]
name = "molecule-nostd-probe"
version = "0.1.0"
edition = "2021"

[dependencies]
molecule = {{ path = "{}", default-features = false, features = ["bytes_vec"] }}
"#,
        mol_rust.display()
    );

    let lib_rs = r#"#![no_std]
extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use molecule::prelude::*;

#[allow(clippy::all, dead_code, unused_imports)]
pub mod ckb_sample {
    include!("ckb_sample.rs");
}

fn make_byte32(fill: u8) -> ckb_sample::Byte32 {
    ckb_sample::Byte32::new_builder()
        .set([Byte::new(fill); 32])
        .build()
}

fn make_u32(val: u32) -> ckb_sample::Uint32 {
    ckb_sample::Uint32::new_builder()
        .set(val.to_le_bytes().map(Byte::new))
        .build()
}

fn make_u64(val: u64) -> ckb_sample::Uint64 {
    ckb_sample::Uint64::new_builder()
        .set(val.to_le_bytes().map(Byte::new))
        .build()
}

fn make_bytes(data: &[u8]) -> ckb_sample::Bytes {
    let items: Vec<Byte> = data.iter().copied().map(Byte::new).collect();
    ckb_sample::Bytes::new_builder().set(items).build()
}

pub fn build_and_verify() -> (Vec<u8>, String, String) {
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
                .set(ckb_sample::PayloadUnion::Script(script))
                .build(),
        )
        .note(
            ckb_sample::BytesOpt::new_builder()
                .set(Some(make_bytes(b"nostd-ckb")))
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

    let wire = envelope.as_slice().to_vec();
    let reader = ckb_sample::EnvelopeReader::from_slice(&wire).expect("valid no_std Envelope");
    assert_eq!(reader.payload().item_id(), 100);
    assert_eq!(
        reader.output().capacity().as_slice(),
        &[0x00, 0x9d, 0x96, 0x6b, 0x01, 0x00, 0x00, 0x00]
    );
    assert!(
        ckb_sample::EnvelopeReader::from_slice(&wire[..wire.len() - 1]).is_err(),
        "truncated Envelope must fail in no_std"
    );

    let hex_out = molecule::hex_string(&wire);
    let disp = format!("{envelope}");
    (wire, hex_out, disp)
}
"#;

    let main_rs = r#"fn main() {
    let (wire, hex_out, disp) = molecule_nostd_probe::build_and_verify();
    let mut raw_hex = String::with_capacity(wire.len() * 2);
    for b in &wire {
        use std::fmt::Write;
        let _ = write!(&mut raw_hex, "{b:02x}");
    }
    println!("WIRE={raw_hex}");
    println!("HEX={hex_out}");
    println!("DISP={disp}");
}
"#;

    write_file(&tmp.path().join("Cargo.toml"), cargo_toml);
    write_file(&tmp.path().join("src/ckb_sample.rs"), &gen.stdout);
    write_file(&tmp.path().join("src/lib.rs"), lib_rs);
    write_file(&tmp.path().join("src/main.rs"), main_rs);

    let shared_target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/subcrates-nostd");
    let out = Command::new("cargo")
        .args(["run", "--quiet", "-j", "2", "--manifest-path"])
        .arg(tmp.path().join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &shared_target)
        .output()
        .expect("run cargo for no_std probe");
    assert!(
        out.status.success(),
        "no_std + bytes_vec probe failed ({}):\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).expect("UTF-8 stdout");
    let mut wire_hex = None;
    let mut hex_string_out = None;
    let mut display_out = None;
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("WIRE=") {
            wire_hex = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("HEX=") {
            hex_string_out = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("DISP=") {
            display_out = Some(rest.to_string());
        }
    }
    ProbeOutput {
        wire_hex: wire_hex.expect("WIRE line in probe output"),
        hex_string_out: hex_string_out.expect("HEX line in probe output"),
        display_out: display_out.expect("DISP line in probe output"),
    }
}

fn build_std_envelope() -> ckb_sample::Envelope {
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

    let script = ckb_sample::Script::new_builder()
        .code_hash(make_byte32(0x42))
        .hash_type(Byte::new(2))
        .args(make_bytes(&[0xde, 0xad, 0xbe, 0xef]))
        .build();
    let output_cell = ckb_sample::CellOutput::new_builder()
        .capacity(make_u64(6_100_000_000))
        .lock(script.clone())
        .build();
    ckb_sample::Envelope::new_builder()
        .version(make_u32(1))
        .output(output_cell)
        .payload(
            ckb_sample::Payload::new_builder()
                .set(ckb_sample::PayloadUnion::Script(script))
                .build(),
        )
        .note(
            ckb_sample::BytesOpt::new_builder()
                .set(Some(make_bytes(b"nostd-ckb")))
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
        .build()
}

// TEST-MAP: MOL-NOSTD-01
#[test]
fn mol_nostd_01_nostd_bytes_vec_builds_and_verifies_wire_and_hex() {
    let probe = run_nostd_bytes_vec_probe();
    assert!(!probe.wire_hex.is_empty());
    assert_eq!(
        probe.hex_string_out, probe.wire_hex,
        "no_std molecule::hex_string must match raw wire bytes nibble-for-nibble"
    );
    assert!(
        probe.display_out.contains("Envelope"),
        "Display output should format generated Envelope in no_std"
    );
}

// TEST-MAP: MOL-NOSTD-02
#[test]
fn mol_nostd_02_nostd_bytes_vec_matches_std_wire_hex_and_display() {
    let probe = run_nostd_bytes_vec_probe();
    let std_env = build_std_envelope();

    let mut std_wire_hex = String::with_capacity(std_env.as_slice().len() * 2);
    for b in std_env.as_slice() {
        use std::fmt::Write;
        let _ = write!(&mut std_wire_hex, "{b:02x}");
    }

    assert_eq!(
        probe.wire_hex, std_wire_hex,
        "no_std + bytes_vec wire bytes must match default std wire bytes bit-for-bit"
    );
    assert_eq!(
        probe.hex_string_out,
        molecule::hex_string(std_env.as_slice()),
        "no_std hex_string must match std faster-hex output bit-for-bit"
    );
    assert_eq!(
        probe.display_out,
        format!("{std_env}"),
        "no_std Display formatting must match std Display output bit-for-bit"
    );
}
