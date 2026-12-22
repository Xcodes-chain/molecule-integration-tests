# Molecule Single-Module Integration Tests

External single-module integration test suite for [`nervosnetwork/molecule`](https://github.com/nervosnetwork/molecule), following the [`nervosnetwork/ai-test-agent`](https://github.com/nervosnetwork/ai-test-agent) methodology (`Spec → 测试树 → 用例`, independent oracles, and automated `TEST-MAP` enforcement).

It sits intentionally outside the `molecule` Cargo workspace to validate:

1. **Core Molecule component baseline** (canonical wire framing, strict vs compatible verification, Rust ↔ C11 cross-binding interop, C `molecule_integer.inc` runtime helpers, real `#![no_std]` + `bytes_vec` parity, frozen downstream CKB `blockchain.mol` + `extensions.mol` contracts, `lazy_reader` short-read & bounded access, `moleculec` CLI & codegen).
2. **Upstream open PR red/green integration validation**:
   - [`nervosnetwork/molecule#121`](https://github.com/nervosnetwork/molecule/pull/121): atomic same-directory output replacement, hard-link safety, permission preservation, symlink target replacement, namespace traversal rejection, `Input::Intermediate` directory output, and read-only `0o444` rejection.
   - [`nervosnetwork/molecule#122`](https://github.com/nervosnetwork/molecule/pull/122): explicit `integer` schema syntax (18 canonical specs), SHA-256 metadata sidecars (`--type-metadata`), IR v2 & `--wire-only` legacy equivalence, `--check-integer-contract`, and bounded CLI plugin capability negotiation & timeout enforcement.
   - [`nervosnetwork/molecule#123`](https://github.com/nervosnetwork/molecule/pull/123): `faster-hex 2.1` upgrade & zero-alloc `molecule::fmt_hex` formatting across `std`, `#![no_std]` + `bytes_vec` (256-byte chunked stack buffer), and byte-for-byte parity with `master`.

## Layout

- `AGENTS.md`: Molecule test-agent preferences, oracle rules, and `Gate 0 → Gate 1 → Gate 2` workflow
- `docs/molecule-test-agent-framework.md`: six-matrix Molecule Test Agent framework architecture
- `reviews/`: `ai-test-agent` review specs (`Spec → 测试树 → 用例`) checked by CI
- `schemas/`: self-contained CKB-like schemas + frozen `schemas/downstream/{blockchain,extensions}.mol`
- `src/lib.rs`: shared test harness helpers (`moleculec` runner, C11 compiler harness, SHA-256)
- `tests/baseline_wire_and_runtime.rs`: `MOL-WIRE-01..07`
- `tests/nostd_and_features.rs`: `MOL-NOSTD-01..02`
- `tests/downstream_ckb_schemas.rs`: `MOL-CKB-01..02`
- `tests/lazy_reader_integration.rs`: `MOL-LAZY-01..04`
- `tests/baseline_codegen_cli.rs`: `MOL-CLI-01..04`
- `tests/pr121_atomic_output.rs`: `MOL-PR121-01..08`
- `tests/pr122_integer_ir_plugin.rs`: `MOL-PR122-01..08`
- `tests/pr123_hex_formatting.rs`: `MOL-PR123-01..04`
- `scripts/check_test_design.py`, `scripts/check_test_map.py`, `scripts/run_with_evidence.py`: vendored `ai-test-agent` compliance & evidence checkers
- `scripts/run-molecule-tests.sh`: isolated worktree runner with `master` (RED) vs PR (GREEN) verification

## Quick Start

```bash
# Verify ai-test-agent review structure and 100% TEST-MAP coverage
for f in reviews/*/*.md; do python3 scripts/check_test_design.py --review "$f"; done
python3 scripts/check_test_map.py --require-complete

# Run baseline against ../molecule (master)
./scripts/run-molecule-tests.sh baseline

# Run red/green verification for PR #121, PR #122, or PR #123
./scripts/run-molecule-tests.sh pr121
./scripts/run-molecule-tests.sh pr122
./scripts/run-molecule-tests.sh pr123

# Run the entire suite (39 integration cases across baseline + PR #121 + PR #122 + PR #123)
./scripts/run-molecule-tests.sh all
```
