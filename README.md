# Molecule Single-Module Integration Tests

External single-module integration test suite for [`nervosnetwork/molecule`](https://github.com/nervosnetwork/molecule), designed outside the `molecule` Cargo workspace to validate:

1. **Core Molecule component baseline** (canonical wire framing, strict vs compatible verification, Rust/C cross-binding interoperability, `lazy_reader` short-read & bounded access, `moleculec` CLI & codegen).
2. **Upstream open PR integration validation**:
   - [`nervosnetwork/molecule#121`](https://github.com/nervosnetwork/molecule/pull/121): atomic same-directory output replacement, hard-link safety, permission preservation, symlink target replacement, namespace traversal rejection, and `Input::Intermediate` directory output.
   - [`nervosnetwork/molecule#122`](https://github.com/nervosnetwork/molecule/pull/122): explicit `integer` schema syntax (18 canonical specs), SHA-256 metadata sidecars (`--type-metadata`), IR v2 & `--wire-only` legacy equivalence, `--check-integer-contract`, and bounded CLI plugin capability negotiation & timeout enforcement.

## Layout

- `schemas/`: self-contained CKB-like Molecule schemas compiled via `build.rs`
- `src/lib.rs`: shared test harness helpers (`moleculec` runner, C compiler harness, SHA-256)
- `tests/baseline_wire_and_runtime.rs`: `MOL-WIRE-01..06`
- `tests/lazy_reader_integration.rs`: `MOL-LAZY-01..04`
- `tests/baseline_codegen_cli.rs`: `MOL-CLI-01..04`
- `tests/pr121_atomic_output.rs`: `MOL-PR121-01..07`
- `tests/pr122_integer_ir_plugin.rs`: `MOL-PR122-01..08`
- `docs/test-plan.md`: specification and `TEST-MAP` matrix
- `scripts/run-molecule-tests.sh`: isolated worktree runner with `master` (RED) vs PR (GREEN) verification

## Quick Start

```bash
# Run baseline against ../molecule (master)
./scripts/run-molecule-tests.sh baseline

# Run red/green verification for PR #121 (master vs pr-121)
./scripts/run-molecule-tests.sh pr121

# Run red/green verification for PR #122 (master vs pr-122)
./scripts/run-molecule-tests.sh pr122

# Run the entire suite (baseline + PR #121 + PR #122)
./scripts/run-molecule-tests.sh all
```
