# Molecule Test Project Instructions (`ai-test-agent` Compliant)

Paths and commands are repository-relative unless stated otherwise.

## Target

- Product repository: [`nervosnetwork/molecule`](https://github.com/nervosnetwork/molecule)
- Default local checkout: `../molecule` (override with `MOLECULE_ROOT`)
- Compiled CLI binaries: `../molecule/target/debug` (override with `MOLECULEC_BIN_DIR`)
- Full multi-matrix agent design: [`docs/molecule-test-agent-framework.md`](docs/molecule-test-agent-framework.md)

| Location | Responsibility |
| --- | --- |
| `reviews/` | Central `ai-test-agent` test intent (`Spec → 测试树 → 用例`) and `reviews/README.md` module map |
| `schemas/` | Self-contained CKB-like schemas and frozen downstream CKB schema snapshots |
| `tests/` | Executable Rust, C11 (`gcc`), `no_std`, and CLI integration suites mapped via `// TEST-MAP: MOL-*` |
| `src/lib.rs` | Shared CLI runner, C11 compiler harness, SHA-256, and generated bindings |
| `scripts/` | Worktree red-green runner (`run-molecule-tests.sh`) and bundled `ai-test-agent` checkers |

## Case preferences

- Exercise real external boundaries: public `molecule` / `molecule-codegen` APIs, real `moleculec` CLI & plugin binaries, real `gcc -std=c11` compilation against `bindings/c/include/`, real `no_std` + `bytes_vec` compilation, and real POSIX filesystem semantics.
- Every high-risk Case must state an **independent oracle** (hand-calculated LE/BE wire literals, Rust ↔ C bidirectional cross-binding equality, POSIX `stat` invariants, frozen legacy IR goldens, or mock plugin stdin/timeout observations). A second call to the same implementation is not an independent oracle.
- Do not write tests requiring privileged OS capabilities (`CAP_SYS_ADMIN` / `CAP_SETFCAP` xattrs) or non-Linux OS APIs (`fcopyfile`, FreeBSD `extattr`, Windows `JobObject`) on an unprivileged Linux host; list those as untestable (`[not_applicable]`) and route them via Gate 2 (`@mention` / upstream unit tests).
- Never weaken assertions or patch product source to make tests pass. Keep `../molecule` clean on `master` and run PR red/green overlays via isolated `git worktree` checkouts.
- Public-repo safety redline (Gate 0): never commit undisclosed security PoCs or private repository references into this public repository or public upstream PR comments.

## Workflow & Gates

- Follow `ai-test-agent` two-human-gate workflow (`G1` design after independent Reviewer B approval; `G2` first representative automated Case confirmation; then batch implementation and verification).
- Every review document uses `导读 → 需要你决定 → 用例 → 测试树 → Spec → 验证设计` with stable Case IDs (`MOL-*`). `[x]` in review tables indicates `TEST-MAP` association only, not execution pass.
- Record human corrections in `reviews/review-feedback.md` using the `ai-test-agent` format.

## Verify

```bash
for f in reviews/*/*.md; do python3 scripts/check_test_design.py --review "$f"; done
python3 scripts/check_test_map.py --require-complete
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
./scripts/run-molecule-tests.sh all
```
