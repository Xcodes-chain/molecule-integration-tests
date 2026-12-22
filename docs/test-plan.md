# Molecule Single-Module Integration Test Plan

- **Component under test**: [`nervosnetwork/molecule`](https://github.com/nervosnetwork/molecule) (runtime `molecule`, codegen `molecule-codegen`, CLI `moleculec` + built-in plugins `moleculec-rust` / `moleculec-c` / `moleculec-rust-lazy-reader`, C headers `bindings/c/include/`)
- **Harness style**: Standalone external crate (`molecule-integration-tests`) outside the `molecule` workspace, verifying public APIs, generated Rust/C/lazy-reader bindings, and real CLI processes.
- **Upstream PR targets**:
  - [`nervosnetwork/molecule#121`](https://github.com/nervosnetwork/molecule/pull/121) (`fix(codegen): atomically replace directory outputs and preserve file metadata`)
  - [`nervosnetwork/molecule#122`](https://github.com/nervosnetwork/molecule/pull/122) (`feat(compiler): add explicit integer syntax, metadata sidecars, IR v2, and CLI plugin protocol`)
  - Plus regression coverage for merged PRs [`nervosnetwork/molecule#118`](https://github.com/nervosnetwork/molecule/pull/118) and [`nervosnetwork/molecule#120`](https://github.com/nervosnetwork/molecule/pull/120).

## Case Matrix (`TEST-MAP`)

| Case ID | Suite File | Scope / PR | Verification Focus & Independent Oracle |
| --- | --- | --- | --- |
| `MOL-WIRE-01` | `tests/baseline_wire_and_runtime.rs` | Baseline | Fixed types (`Uint32`, `Uint64`, `Byte32`, `OutPoint` struct) match hardcoded LE wire literals; truncated/oversized inputs rejected. |
| `MOL-WIRE-02` | `tests/baseline_wire_and_runtime.rs` | Baseline | `FixVec` & `DynVec` framing (count vs byte offsets, empty vectors, non-monotonic & out-of-bounds offset rejection, total_size mismatch). |
| `MOL-WIRE-03` | `tests/baseline_wire_and_runtime.rs` | Baseline | `Table` strict (`from_slice`) vs compatible (`from_compatible_slice`) verification on `ScriptV2` extra trailing field + malformed trailing field rejection. |
| `MOL-WIRE-04` | `tests/baseline_wire_and_runtime.rs` | Baseline | `Option` empty/present/corrupt inner & `Union` default IDs (`0`, `1`) and custom ID (`100`), unknown ID and `<4`-byte truncation rejection. |
| `MOL-WIRE-05` | `tests/baseline_wire_and_runtime.rs` | Baseline (`#120`) | `molecule::integer` helpers (`wire_bytes`, `pack_fixvec`, `IntegerError::Size`/`ZeroWidth`) checked against hardcoded LE/BE/signed wire literals (`61 CKB`, `-2 i64be`, `256 u32be`). |
| `MOL-WIRE-06` | `tests/baseline_wire_and_runtime.rs` | Baseline (Rust↔C) | `moleculec --language c` generates C header compiled with `gcc -std=c11 -Wall -Wextra -Werror`; C verifies & decodes Rust-encoded `Envelope`, rebuilds `Script`, and matches Rust bytes bit-for-bit. |
| `MOL-LAZY-01` | `tests/lazy_reader_integration.rs` | Baseline (`#120`) | Fragmented `Read` (1 byte/call) retries transparently across cached (`<=2048`) and uncached (`>2048`) reads; zero-byte EOF stall fails deterministically without hanging. |
| `MOL-LAZY-02` | `tests/lazy_reader_integration.rs` | Baseline (`#117`/`#120`) | Bounded `Cursor` slicing (`slice_exact`, `offset + size` overflow, out-of-bounds `DynVec`/`Table` offsets) fails before out-of-range reads. |
| `MOL-LAZY-03` | `tests/lazy_reader_integration.rs` | Baseline (`#118`/`#120`) | Real generated `rust-lazy-reader` bindings traverse nested `Envelope` (`CellOutput`, `Script`, custom union `100`, `BytesOpt`, `Uint64Vec`, `BytesVec`) over 1-byte fragmented `Read`. |
| `MOL-LAZY-04` | `tests/lazy_reader_integration.rs` | Baseline (`#120`) | `molecule::integer` lazy helpers (`read_wire_bytes`, `read_optional_wire_bytes`, `read_fixed_field`, `read_array_item`, `read_fixvec_item`) on fragmented `Read` + error paths. |
| `MOL-CLI-01` | `tests/baseline_codegen_cli.rs` | Baseline | `moleculec --language - --format json/yaml` on multi-file `import` schema graph; deterministic export & `IntermediateFormat::recover` round-trip. |
| `MOL-CLI-02` | `tests/baseline_codegen_cli.rs` | Baseline | Built-in plugins (`rust`, `c`, `rust-lazy-reader`) match `molecule_codegen::Compiler` direct API output. |
| `MOL-CLI-03` | `tests/baseline_codegen_cli.rs` | Baseline | Negative CLI & schema diagnostics (missing file, syntax error, undefined type, cyclic import, invalid `--format` combo, missing plugin). |
| `MOL-CLI-04` | `tests/baseline_codegen_cli.rs` | Baseline | Generated C header from `moleculec --language c` passes `gcc -fsyntax-only -std=c11 -Wall -Wextra -Werror`. |
| `MOL-PR121-01` | `tests/pr121_atomic_output.rs` | PR `#121` | Identical regeneration via `Compiler::output_dir` is a no-op preserving inode & mtime. |
| `MOL-PR121-02` | `tests/pr121_atomic_output.rs` | PR `#121` | Content change replaces file atomically with complete new output and zero leftover staging files. |
| `MOL-PR121-03` | `tests/pr121_atomic_output.rs` | PR `#121` | Multiply-linked (`nlink > 1`) output target is rejected (`E_OUTPUT`) with both hard links untouched (`master` RED, `PR #121` GREEN). |
| `MOL-PR121-04` | `tests/pr121_atomic_output.rs` | PR `#121` | Custom Unix permission bits (`0o640`) are preserved across atomic replacement (`PR #121` GREEN). |
| `MOL-PR121-05` | `tests/pr121_atomic_output.rs` | PR `#121` | Replacing through a symlink updates the symlink target atomically while keeping the symlink itself intact. |
| `MOL-PR121-06` | `tests/pr121_atomic_output.rs` | PR `#121` | Crafted IR with path-traversal namespace (`../escape`) is rejected (`E_OUTPUT`) without writing outside `out_dir` (`master` RED, `PR #121` GREEN). |
| `MOL-PR121-07` | `tests/pr121_atomic_output.rs` | PR `#121` | `Input::Intermediate` + `Output::Directory` writes `<namespace>.rs` cleanly without panicking (`master` RED, `PR #121` GREEN). |
| `MOL-PR122-01` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | All 18 canonical `integer Name = <spec>;` specs compile to IR v2 JSON with exact `logical_types` and byte-array `wire_ir` downgrade (`master` RED, `PR #122` GREEN). |
| `MOL-PR122-02` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | Invalid integer specs (`u8be`, `i8be`, `u24`, `u256`, `u08`, `f64`) fail with `E_INT_TYPE` / `E_INT_WIDTH`. |
| `MOL-PR122-03` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | Plain legacy schema preserves wire v1 IR; `--wire-only` strips semantic extensions on integer schema; `--wire-only` with non-`-` language rejected. |
| `MOL-PR122-04` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | `--type-metadata` SHA-256 sidecar matches native `integer` IR; tampered schema (`E_META_SCHEMA`), width mismatch, non-array target (`E_INT_TARGET`), unknown JSON field (`E_META_JSON`) rejected. |
| `MOL-PR122-05` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | Multi-file `import` schema graph preserves per-schema owner attribution in `sources` and `logical_types`. |
| `MOL-PR122-06` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | `--check-integer-contract` accepts matching IR v2 and rejects endianness, signedness, width, or missing-type drift with `E_INT_CONTRACT`. |
| `MOL-PR122-07` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | Custom CLI plugin capability negotiation: full v2 succeeds, v1 fallback works only for plain schema and rejects integers (`E_PLUGIN_CAPABILITY`), partial v2 missing `u128be` rejected (`E_PLUGIN_CAPABILITY`). |
| `MOL-PR122-08` | `tests/pr122_integer_ir_plugin.rs` | PR `#122` | `--plugin-timeout 1` kills a hanging mock plugin cleanly within bounded time without leaving orphan processes. |
