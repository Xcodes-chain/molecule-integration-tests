# Molecule Single-Module Integration Test Plan

- **Component under test**: [`nervosnetwork/molecule`](https://github.com/nervosnetwork/molecule) (runtime `molecule`, codegen `molecule-codegen`, CLI `moleculec` + built-in plugins `moleculec-rust` / `moleculec-c` / `moleculec-rust-lazy-reader`, C headers `bindings/c/include/`)
- **Authoritative review specs**: see [`reviews/README.md`](../reviews/README.md) (`ai-test-agent` `Spec → 测试树 → 用例` format, enforced by `scripts/check_test_design.py` and `scripts/check_test_map.py --require-complete`).
- **Upstream PR targets**:
  - [`nervosnetwork/molecule#121`](https://github.com/nervosnetwork/molecule/pull/121) (`fix(codegen): atomically replace directory outputs and preserve file metadata`)
  - [`nervosnetwork/molecule#122`](https://github.com/nervosnetwork/molecule/pull/122) (`feat(compiler): add explicit integer syntax, metadata sidecars, IR v2, and CLI plugin protocol`)
  - [`nervosnetwork/molecule#123`](https://github.com/nervosnetwork/molecule/pull/123) (`chore(deps): upgrade faster-hex to 2.1 and use zero-alloc Hex formatting`)
  - Plus regression coverage for merged PRs [`nervosnetwork/molecule#118`](https://github.com/nervosnetwork/molecule/pull/118) and [`nervosnetwork/molecule#120`](https://github.com/nervosnetwork/molecule/pull/120).

## Case Matrix (`TEST-MAP` — 39 Cases)

| Case ID | Suite File | Review Spec | Scope / PR |
| --- | --- | --- | --- |
| `MOL-WIRE-01..07` | `tests/baseline_wire_and_runtime.rs` | `reviews/wire/canonical-and-compat.md` | Baseline wire, Rust↔C interop, C `molecule_integer.inc` (`#120`) |
| `MOL-NOSTD-01..02` | `tests/nostd_and_features.rs` | `reviews/wire/canonical-and-compat.md` | Real `#![no_std]` + `alloc` + `bytes_vec` build & `std` parity |
| `MOL-CKB-01..02` | `tests/downstream_ckb_schemas.rs` | `reviews/wire/canonical-and-compat.md` | Frozen downstream CKB `blockchain.mol` + `extensions.mol` contract |
| `MOL-LAZY-01..04` | `tests/lazy_reader_integration.rs` | `reviews/lazy-reader/bounded-access.md` | `lazy_reader` short-read, bounds, generated lazy bindings (`#118`, `#120`) |
| `MOL-CLI-01..04` | `tests/baseline_codegen_cli.rs` | `reviews/cli/codegen-and-plugins.md` | `moleculec` CLI, deterministic IR, plugins, C11 syntax |
| `MOL-PR121-01..08` | `tests/pr121_atomic_output.rs` | `reviews/output/atomic-replace.md` | PR `#121` atomic replacement, hardlinks, perms, symlinks, IR traversal, `0o444` |
| `MOL-PR122-01..08` | `tests/pr122_integer_ir_plugin.rs` | `reviews/cli/codegen-and-plugins.md` | PR `#122` 18 integer specs, sidecars, IR v2, contract checks, plugin protocol/timeout |
| `MOL-PR123-01..04` | `tests/pr123_hex_formatting.rs` | `reviews/cli/codegen-and-plugins.md` | PR `#123` `faster-hex 2.1`, `molecule::fmt_hex`, `no_std` chunking, `master` parity |
