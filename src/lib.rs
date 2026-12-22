//! Shared helpers and generated bindings for the standalone `molecule`
//! single-module integration test suite.

use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[allow(clippy::all, dead_code, unused_imports)]
pub mod ckb_sample {
    include!(concat!(env!("OUT_DIR"), "/rust/ckb_sample.rs"));
}

#[allow(clippy::all, dead_code, unused_imports)]
pub mod ckb_sample_v2 {
    include!(concat!(env!("OUT_DIR"), "/rust/ckb_sample_v2.rs"));
}

#[allow(clippy::all, dead_code, unused_imports)]
pub mod ckb_sample_lazy {
    include!(concat!(env!("OUT_DIR"), "/lazy_reader/ckb_sample.rs"));
}

/// Root directory of the local `nervosnetwork/molecule` checkout under test.
/// Defaults to `../molecule` relative to this crate; override with `MOLECULE_ROOT`.
pub fn molecule_root() -> PathBuf {
    if let Ok(path) = env::var("MOLECULE_ROOT") {
        return PathBuf::from(path);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../molecule")
}

/// Directory containing compiled `moleculec` and `moleculec-*` binaries.
/// Defaults to `<molecule_root>/target/debug`; override with `MOLECULEC_BIN_DIR`.
pub fn molecule_bin_dir() -> PathBuf {
    if let Ok(path) = env::var("MOLECULEC_BIN_DIR") {
        return PathBuf::from(path);
    }
    molecule_root().join("target/debug")
}

/// Path to the `moleculec` CLI binary.
pub fn moleculec_bin() -> PathBuf {
    molecule_bin_dir().join("moleculec")
}

/// Path to the `bindings/c/include` header directory of the target checkout.
pub fn c_include_dir() -> PathBuf {
    molecule_root().join("bindings/c/include")
}

/// Execute `moleculec` with a controlled `PATH` prepending `extra_path_dirs`
/// and `molecule_bin_dir()` so built-in or mock plugins are resolved cleanly.
pub fn run_moleculec<I, S>(args: I, extra_path_dirs: &[&Path]) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let bin = moleculec_bin();
    assert!(
        bin.is_file(),
        "moleculec binary not found at {}; build it first with `cargo build -p moleculec` or set MOLECULEC_BIN_DIR",
        bin.display()
    );

    let mut path_entries: Vec<PathBuf> = extra_path_dirs.iter().map(|p| p.to_path_buf()).collect();
    path_entries.push(molecule_bin_dir());
    if let Some(sys_path) = env::var_os("PATH") {
        path_entries.extend(env::split_paths(&sys_path));
    }
    let joined_path = env::join_paths(path_entries).expect("join PATH entries");

    Command::new(&bin)
        .args(args)
        .env("PATH", joined_path)
        .output()
        .unwrap_or_else(|err| panic!("failed to spawn {}: {err}", bin.display()))
}

/// Lowercase hex-encoded SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Write a file, creating parent directories if needed.
pub fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directories");
    }
    fs::write(path, content).unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
}

/// Mark a script/binary executable (`0o755`) on Unix.
#[cfg(unix)]
pub fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path).expect("stat script").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).expect("chmod +x");
}

/// Compile and execute a standalone C program against Molecule C headers and
/// return its stdout. Fails with full compiler/runtime diagnostics on error.
pub fn compile_and_run_c(work_dir: &Path, c_source: &str, extra_includes: &[&Path]) -> String {
    let src_path = work_dir.join("harness.c");
    let exe_path = work_dir.join("harness");
    write_file(&src_path, c_source);

    let mut cmd = Command::new("gcc");
    cmd.arg("-std=c11")
        .arg("-Wall")
        .arg("-Wextra")
        .arg("-Wno-unused-parameter")
        .arg("-Werror")
        .arg("-I")
        .arg(c_include_dir());
    for inc in extra_includes {
        cmd.arg("-I").arg(inc);
    }
    let compile = cmd
        .arg(&src_path)
        .arg("-o")
        .arg(&exe_path)
        .output()
        .expect("invoke gcc");
    assert!(
        compile.status.success(),
        "gcc failed ({}):\nstdout:\n{}\nstderr:\n{}",
        compile.status,
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );

    let run = Command::new(&exe_path).output().expect("run C harness");
    assert!(
        run.status.success(),
        "C harness failed ({}):\nstdout:\n{}\nstderr:\n{}",
        run.status,
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).expect("UTF-8 stdout from C harness")
}
