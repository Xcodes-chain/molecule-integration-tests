#!/usr/bin/env bash
set -euo pipefail

# Runner for the standalone `molecule` single-module integration test suite.
# Uses isolated temporary git worktrees and bounded `-j 2` builds so the main
# `../molecule` checkout stays untouched on `master` and memory stays safe.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SUITE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
MOLECULE_DIR="${MOLECULE_ROOT:-$(cd "$SUITE_DIR/../molecule" && pwd)}"
JOBS="${CARGO_BUILD_JOBS:-2}"

MODE="${1:-all}"

WORKTREES=()
cleanup() {
    for wt in "${WORKTREES[@]}"; do
        if [ -d "$wt" ]; then
            git -C "$MOLECULE_DIR" worktree remove --force "$wt" >/dev/null 2>&1 || rm -rf "$wt"
        fi
    done
}
trap cleanup EXIT

make_worktree() {
    local ref="$1"
    local wt
    wt="$(mktemp -d "/tmp/molecule-wt-${ref}-XXXXXX")"
    rm -rf "$wt"
    git -C "$MOLECULE_DIR" worktree add --detach "$wt" "$ref" >/dev/null 2>&1
    echo "$wt"
}

build_moleculec() {
    local wt="$1"
    local target_dir="$2"
    echo "[build] moleculec @ $(git -C "$wt" rev-parse --short HEAD) -> $target_dir"
    CARGO_TARGET_DIR="$target_dir" cargo build --manifest-path "$wt/Cargo.toml" -p moleculec -j "$JOBS"
}

run_baseline() {
    echo "=== [1/4] Baseline single-module integration tests (master) ==="
    local target_dir="$MOLECULE_DIR/target"
    build_moleculec "$MOLECULE_DIR" "$target_dir"
    MOLECULE_ROOT="$MOLECULE_DIR" \
    MOLECULEC_BIN_DIR="$target_dir/debug" \
    cargo test --manifest-path "$SUITE_DIR/Cargo.toml" -j "$JOBS" \
        --test baseline_wire_and_runtime \
        --test lazy_reader_integration \
        --test baseline_codegen_cli \
        --test nostd_and_features \
        --test downstream_ckb_schemas \
        -- --nocapture
}

run_pr121() {
    echo "=== [2/4] PR #121 (nervosnetwork/molecule#121) red/green validation ==="
    local base_target="$MOLECULE_DIR/target"
    build_moleculec "$MOLECULE_DIR" "$base_target"

    echo "--- [PR #121 RED check] Running pr121_atomic_output against master (expect failures on unfixed bugs) ---"
    set +e
    MOLECULE_ROOT="$MOLECULE_DIR" \
    MOLECULEC_BIN_DIR="$base_target/debug" \
    cargo test --manifest-path "$SUITE_DIR/Cargo.toml" -j "$JOBS" \
        --test pr121_atomic_output -- --nocapture
    local red_rc=$?
    set -e
    echo "[PR #121 master exit code: $red_rc (non-zero expected)]"
    if [ "$red_rc" -eq 0 ]; then
        echo "ERROR: PR #121 RED check unexpectedly passed against master" >&2
        exit 1
    fi

    local wt
    wt="$(make_worktree pr-121)"
    WORKTREES+=("$wt")
    local pr_target="$SUITE_DIR/target/pr121"
    local pr_crate_copy
    pr_crate_copy="$(mktemp -d /tmp/molecule-it-pr121-XXXXXX)"
    WORKTREES+=("$pr_crate_copy")
    cp -a "$SUITE_DIR/Cargo.toml" "$SUITE_DIR/build.rs" "$SUITE_DIR/schemas" "$SUITE_DIR/src" "$SUITE_DIR/tests" "$pr_crate_copy/"
    sed -i "s|\.\./molecule|$wt|g" "$pr_crate_copy/Cargo.toml"

    echo "--- [PR #121 GREEN check] Running baseline + pr121_atomic_output against pr-121 ---"
    local pr_bin_target="$SUITE_DIR/target/pr121-bin"
    build_moleculec "$wt" "$pr_bin_target"
    CARGO_TARGET_DIR="$pr_target" \
    MOLECULE_ROOT="$wt" \
    MOLECULEC_BIN_DIR="$pr_bin_target/debug" \
    cargo test --manifest-path "$pr_crate_copy/Cargo.toml" -j "$JOBS" \
        --test baseline_wire_and_runtime \
        --test lazy_reader_integration \
        --test baseline_codegen_cli \
        --test pr121_atomic_output \
        -- --nocapture
}

run_pr122() {
    echo "=== [3/4] PR #122 (nervosnetwork/molecule#122) red/green validation ==="
    local base_target="$MOLECULE_DIR/target"
    build_moleculec "$MOLECULE_DIR" "$base_target"

    echo "--- [PR #122 RED check] Running pr122_integer_ir_plugin against master moleculec (expect failures) ---"
    set +e
    MOLECULE_ROOT="$MOLECULE_DIR" \
    MOLECULEC_BIN_DIR="$base_target/debug" \
    cargo test --manifest-path "$SUITE_DIR/Cargo.toml" -j "$JOBS" \
        --test pr122_integer_ir_plugin -- --nocapture
    local red_rc=$?
    set -e
    echo "[PR #122 master exit code: $red_rc (non-zero expected)]"
    if [ "$red_rc" -eq 0 ]; then
        echo "ERROR: PR #122 RED check unexpectedly passed against master" >&2
        exit 1
    fi

    local wt
    wt="$(make_worktree pr-122)"
    WORKTREES+=("$wt")
    local pr_bin_target="$SUITE_DIR/target/pr122-bin"
    build_moleculec "$wt" "$pr_bin_target"

    echo "--- [PR #122 GREEN check] Running baseline_codegen_cli + pr122_integer_ir_plugin against pr-122 moleculec ---"
    MOLECULE_ROOT="$wt" \
    MOLECULEC_BIN_DIR="$pr_bin_target/debug" \
    cargo test --manifest-path "$SUITE_DIR/Cargo.toml" -j "$JOBS" \
        --test baseline_codegen_cli \
        --test pr122_integer_ir_plugin \
        -- --nocapture
}

run_pr123() {
    echo "=== [4/4] PR #123 (nervosnetwork/molecule#123) red/green validation ==="
    local base_target="$MOLECULE_DIR/target"
    build_moleculec "$MOLECULE_DIR" "$base_target"

    echo "--- [PR #123 RED check] Running pr123_hex_formatting against master (expect failures) ---"
    set +e
    MOLECULE_ROOT="$MOLECULE_DIR" \
    MOLECULEC_BIN_DIR="$base_target/debug" \
    cargo test --manifest-path "$SUITE_DIR/Cargo.toml" -j "$JOBS" \
        --test pr123_hex_formatting -- --nocapture
    local red_rc=$?
    set -e
    echo "[PR #123 master exit code: $red_rc (non-zero expected)]"
    if [ "$red_rc" -eq 0 ]; then
        echo "ERROR: PR #123 RED check unexpectedly passed against master" >&2
        exit 1
    fi

    local wt
    wt="$(make_worktree pr-123)"
    WORKTREES+=("$wt")
    local pr_bin_target="$SUITE_DIR/target/pr123-bin"
    build_moleculec "$wt" "$pr_bin_target"

    echo "--- [PR #123 GREEN check] Running nostd_and_features + downstream_ckb_schemas + pr123_hex_formatting against pr-123 ---"
    MOLECULE_ROOT="$wt" \
    MOLECULEC_BIN_DIR="$pr_bin_target/debug" \
    cargo test --manifest-path "$SUITE_DIR/Cargo.toml" -j "$JOBS" \
        --test nostd_and_features \
        --test downstream_ckb_schemas \
        --test pr123_hex_formatting \
        -- --nocapture
}

case "$MODE" in
    baseline) run_baseline ;;
    pr121)    run_pr121 ;;
    pr122)    run_pr122 ;;
    pr123)    run_pr123 ;;
    all)
        run_baseline
        run_pr121
        run_pr122
        run_pr123
        ;;
    *)
        echo "Usage: $0 [baseline|pr121|pr122|pr123|all]" >&2
        exit 2
        ;;
esac
