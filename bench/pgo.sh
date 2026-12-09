#!/bin/sh
# A profile-guided build, trained on bench/run.sh and bench/long.sh (generic
# scripts, short runs and one long one, nothing of any one user's script;
# PGO_SHORT=1: bench/run.sh alone), for the same portable target as
# `cargo build --release`.  Needs the llvm-tools of the toolchain
# (rustup component add llvm-tools).  The binary: target-pgo/release/sedes
#   bench/pgo.sh
set -e
cd "$(dirname "$0")/.."
D=$PWD/target-pgo/prof; rm -rf "$D"; mkdir -p "$D"
P=$(find "$(rustc --print sysroot)" -name llvm-profdata | head -1)
[ -x "$P" ] || { echo "llvm-profdata not found: rustup component add llvm-tools"; exit 1; }
RUSTFLAGS="-Cprofile-generate=$D" cargo build --release --target-dir target-pgo
cp target-pgo/release/sedes "$D/sedes-gen"
LLVM_PROFILE_FILE="$D/b-%p.profraw" bench/run.sh "$D/sedes-gen" > "$D/train.log" 2>/dev/null
# (and one long run, so that the profile is not only of short ones)
[ -n "$PGO_SHORT" ] || LLVM_PROFILE_FILE="$D/l-%p.profraw" bench/long.sh "$D/sedes-gen" >> "$D/train.log" 2>/dev/null
grep -q DIFFERENT "$D/train.log" && { echo "the instrumented binary differs from GNU sed"; exit 1; }
"$P" merge -o "$D/sedes.profdata" "$D"/*.profraw
rm -f "$D"/*.profraw
RUSTFLAGS="-Cprofile-use=$D/sedes.profdata" cargo build --release --target-dir target-pgo
echo "target-pgo/release/sedes"
