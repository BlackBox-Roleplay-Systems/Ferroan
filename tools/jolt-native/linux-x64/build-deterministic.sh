#!/usr/bin/env bash
# Copyright (c) 2026 Legion Builds
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Derived for Ferroan from
#   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/native/linux-x64/
#   build-deterministic.sh (its lines 2-6 are the notice above)
#   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
# The body below is that file's, with the two source commits changed and extra
# checks added; the ported part stays available under MPL-2.0
# (docs/PORTING.md's MPL-2.0 row and D162, which keeps every Ferroan SPDX
# identifier MIT and so puts this notice in comments beside that line).
# Ferroan changes: Copyright (c) 2026 Ferroan contributors.
# SPDX-License-Identifier: MIT
#
# Rebuild the linux-x64 libjoltc.so this repository records but does not
# commit, from the pinned joltc and Jolt commits: the two the
# JoltPhysics.Native 1.3.0 package ships, which is the joltc Pin10's Jolt
# backend binds (JoltPhysicsSharp 2.26.0).
#
#   build-deterministic.sh <scratch-dir> [joltc-src] [jolt-src]
#
# The recipe is the Pin9 deterministic 5.6 rebuild's
# (Source/OpenSim.Region.PhysicsModules.Jolt.Backend/native/linux-x64/
# build-deterministic.sh at 41f18f983b): the same CMake options, the same
# SSE2-only instruction floor, the same fmodf symver pin, the same strip. Only
# the two source commits differ. PROVENANCE.txt records the toolchain that
# produced the recorded bytes; the bytes depend on it, so the SHA-256 check at
# the end fails on a toolchain that differs, and that is the check telling you
# so, not a wrong build.
#
# What Git carries is the recipe, the symver header, the record and the
# decision - not the 2.7 MB library. So the library is a build output here and
# nowhere in the tree: the script writes it to
# <scratch-dir>/libjoltc.so, prints its SHA-256 and size, and refuses to finish
# unless both are the record's. The scratch directory must be outside this
# repository's working tree, which the check below enforces rather than asks
# for: a build that put its output where a commit could pick it up would be
# one `git add -A` away from the artifact D-Q153's landing keeps out of the
# public history.
#
# The scratch directory is created if needed and holds the CMake build (and,
# when the source paths are omitted, the two checkouts). Nothing under it is
# part of this repository. Source paths given as arguments are only read: the
# script never configures, fetches in or writes to a checkout it was handed,
# so a pinned reference checkout stays read-only.
#
# joltc's CMakeLists.txt caches CMAKE_OSX_ARCHITECTURES as "x86_64;arm64".
# That value matches "arm64", and Jolt then skips every x86 instruction-set
# flag. The configure step below forces the cache empty so the SSE2 flags are
# actually applied. A stale build directory is removed first, because a cached
# architecture is not overwritten.

set -euo pipefail

ROOT=$(cd "$(dirname "$0")" && pwd)
SYMVER="$ROOT/glibc-fmodf-symver.h"
JOLTC_COMMIT=b6057a04ce0bf01997c0cd8f6b34ca9a87f405d2
JOLT_COMMIT=cf16769bb0ede9c45d57d06068ff0689e9702f5c
# The record: PROVENANCE.txt and the decision carry the same two numbers.
EXPECTED_SHA=3afbf34508d824a2272658b17b8ec58a5b95b3721812972714124ed40ae8aee5
EXPECTED_SIZE=2709968

if [[ $# -lt 1 || $# -gt 3 ]]; then
    echo "usage: $0 <scratch-dir> [joltc-src] [jolt-src]" >&2
    exit 2
fi

SCRATCH=$(mkdir -p "$1" && cd "$1" && pwd -P)
JOLTC_SRC=${2:-}
JOLT_SRC=${3:-}

if [[ ! -f "$SYMVER" ]]; then
    echo "missing symver header: $SYMVER" >&2
    exit 1
fi

# The library is not in this repository and must not end up in one. The scratch
# directory therefore sits outside this repository's working tree, and the
# check is on the resolved path rather than on the argument's spelling: a
# worktree reached through a symlink is the same directory Git prints, and a
# string comparison of the two would let the artifact through. An ignored
# path inside the tree is refused too - `.scratch/` is where a log goes, not
# where a 2.7 MB library and its gigabytes of objects go.
#
# The check needs a work tree to compare against, and it fails open when there
# is none: `rev-parse --show-toplevel` answers nothing for a script run from a
# copy outside any repository, and the `|| true` lets that through. A guard that
# can skip itself quietly is the shape this script's own instruction guard was
# fixed for, so the skip is said out loud here, and the README and D-Q153 say
# what the check guarantees - a run from a checkout - instead of reading as a
# guarantee about every run.
REPO_TOP=$(git -C "$ROOT" rev-parse --show-toplevel 2>/dev/null || true)
if [[ -n "$REPO_TOP" ]]; then
    REPO_TOP=$(cd "$REPO_TOP" && pwd -P)
    case "$SCRATCH/" in
        "$REPO_TOP"/*)
            echo "the scratch directory $SCRATCH is inside this repository's working tree ($REPO_TOP)." >&2
            echo "The library is a build output this repository records but does not commit, so" >&2
            echo "nothing it produces may sit where a commit could pick it up. Put the scratch" >&2
            echo "directory on the build disk, outside the worktree." >&2
            exit 1
            ;;
    esac
else
    echo "note: $ROOT is not inside a resolvable Git work tree, so the in-tree scratch check is skipped." >&2
    echo "This run will not refuse a scratch directory that sits inside some repository's working tree; put it on the build disk." >&2
fi

# A bounded download: the pinned commit and nothing else. `git init` plus a
# depth-1 fetch of that one commit is the whole transfer - no history, no other
# refs, no recursive submodule fetch - where a plain clone of either project
# carries years of commits the recipe never reads. Measured on 22 December
# 2026 with the same commands: 1.3 MB for the joltc checkout at
# b6057a04ce. The checkout is then verified against the pinned commit below,
# before anything configures it, so a fetch that answered another commit fails
# here and not in the compiler.
fetch_pinned() {
    local url=$1 dest=$2 commit=$3
    if [[ -e "$dest" && ! -d "$dest/.git" ]]; then
        echo "$dest exists and is not a Git checkout; the script neither uses nor removes it" >&2
        exit 1
    fi
    if [[ ! -d "$dest/.git" ]]; then
        git init -q "$dest"
        git -C "$dest" remote add origin "$url"
    fi
    git -C "$dest" fetch --depth 1 origin "$commit"
    git -C "$dest" checkout -q --detach FETCH_HEAD
}

if [[ -z "$JOLTC_SRC" ]]; then
    JOLTC_SRC="$SCRATCH/joltc"
    fetch_pinned https://github.com/amerkoleci/joltc.git "$JOLTC_SRC" "$JOLTC_COMMIT"
fi
if [[ -z "$JOLT_SRC" ]]; then
    JOLT_SRC="$SCRATCH/JoltPhysics"
    fetch_pinned https://github.com/jrouwe/JoltPhysics.git "$JOLT_SRC" "$JOLT_COMMIT"
fi

# Read-only for a checkout the caller handed over: the commands below only ask
# it what it is at, and a reference checkout is never fetched in or moved. The
# named failure first, because `rev-parse HEAD` on a path that is not a checkout
# reports an ambiguous argument instead of what happened.
for src in "$JOLTC_SRC" "$JOLT_SRC"; do
    if ! git -C "$src" rev-parse --git-dir >/dev/null 2>&1; then
        echo "source $src is not a Git checkout; pass a checkout at the pinned commit, or let the script fetch one" >&2
        exit 1
    fi
done

got_joltc=$(git -C "$JOLTC_SRC" rev-parse HEAD)
got_jolt=$(git -C "$JOLT_SRC" rev-parse HEAD)
if [[ "$got_joltc" != "$JOLTC_COMMIT" || "$got_jolt" != "$JOLT_COMMIT" ]]; then
    echo "source commits are $got_joltc and $got_jolt; this file is built from $JOLTC_COMMIT and $JOLT_COMMIT" >&2
    exit 1
fi

echo "compiler: $(gcc --version | head -1)"
echo "linker: $(ld --version | head -1)"
echo "cmake: $(cmake --version | head -1)"
echo "strip: $(strip --version | head -1)"
echo "glibc: $(ldd --version | head -1)"

# -include needs an absolute path. The path is not in the stripped file.
FLAGS="-include $SYMVER"
BUILD="$SCRATCH/cmake-build"
rm -rf "$BUILD"

cmake -S "$JOLTC_SRC" -B "$BUILD" -G "Unix Makefiles" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_OSX_ARCHITECTURES="" \
    -DJOLT_PHYSICS_ROOT="$JOLT_SRC" \
    -DCROSS_PLATFORM_DETERMINISTIC=ON \
    -DDOUBLE_PRECISION=OFF \
    -DUSE_ASSERTS=OFF \
    -DDEBUG_RENDERER_IN_DEBUG_AND_RELEASE=OFF \
    -DDEBUG_RENDERER_IN_DISTRIBUTION=OFF \
    -DPROFILER_IN_DEBUG_AND_RELEASE=OFF \
    -DPROFILER_IN_DISTRIBUTION=OFF \
    -DFLOATING_POINT_EXCEPTIONS_ENABLED=OFF \
    -DGENERATE_DEBUG_SYMBOLS=OFF \
    -DINTERPROCEDURAL_OPTIMIZATION=OFF \
    -DENABLE_ALL_WARNINGS=OFF \
    -DJPH_USE_DX12=OFF \
    -DJPH_USE_VK=OFF \
    -DJPH_USE_MTL=OFF \
    -DUSE_SSE4_1=OFF \
    -DUSE_SSE4_2=OFF \
    -DUSE_AVX=OFF \
    -DUSE_AVX2=OFF \
    -DUSE_AVX512=OFF \
    -DUSE_LZCNT=OFF \
    -DUSE_TZCNT=OFF \
    -DUSE_F16C=OFF \
    -DUSE_FMADD=OFF \
    -DJPH_SAMPLES=OFF \
    -DJPH_TESTS=OFF \
    -DCMAKE_C_FLAGS="$FLAGS" \
    -DCMAKE_CXX_FLAGS="$FLAGS"

# Reads one option back from CMakeCache.txt and prints its value, and turns
# the two ways an option can be ignored into a named failure. CMake stores a
# -D value the project never consumed as KEY:UNINITIALIZED=value and only
# warns, so a renamed or misspelled option would satisfy an "expected OFF"
# check while the build applied the new name's default; and a key the project
# does not declare at all used to end the script with no message, because a
# failing command substitution in an assignment stops it under set -e before
# the loop could name the key. Measured 18 Dec 2026 with a toy project: an
# option() entry reads KEY:BOOL=OFF, a set(... CACHE STRING) reads
# KEY:STRING=value, and an undeclared -D reads KEY:UNINITIALIZED=value.
cache_option() {
    local line type
    if ! line=$(awk -F= -v k="$1" '
            index($1, k) == 1 && substr($1, length(k) + 1, 1) == ":" {
                print $0
                found = 1
            }
            END { if (!found) exit 1 }
        ' "$BUILD/CMakeCache.txt"); then
        echo "$1 is not in CMakeCache.txt, so the project does not declare that option at these commits" >&2
        return 1
    fi
    type=${line#*:}
    if [[ "${type%%=*}" == "UNINITIALIZED" ]]; then
        echo "$1 is UNINITIALIZED in the cache: CMake was passed it but the project does not consume it, so the build did not apply it" >&2
        return 1
    fi
    printf '%s\n' "${line#*=}"
}
# Every option the configure above passes as a typed cache entry is read back
# here and checked against the value the script asked for, so no -D can be
# silently ignored: a name the project does not declare ends the script through
# cache_option's own two messages. Measured in the real cache at these two
# commits on 22 December 2026, all twenty-four BOOL entries below are
# :BOOL=OFF, CMAKE_BUILD_TYPE is :STRING=Release and both flag strings are
# :STRING carrying the forced-include argument, so these checks ask for what the
# build actually has.
# JOLT_PHYSICS_ROOT is the one exception and is deliberately not read back
# through cache_option: it is :UNINITIALIZED in that same cache, because joltc
# consumes it with `if (DEFINED JOLT_PHYSICS_ROOT AND EXISTS ...)` plus
# add_subdirectory(SOURCE_DIR ...) at its CMakeLists.txt 160-164 and never
# declares it as an option, so a blanket UNINITIALIZED refusal would refuse
# every run. What matters for that path is checked before the configure, where
# the script reads the checkout's HEAD and refuses anything but the pinned
# commit.
arch=$(cache_option CMAKE_OSX_ARCHITECTURES)
if [[ -n "$arch" ]]; then
    echo "CMAKE_OSX_ARCHITECTURES is '$arch'; the x86 flags were not applied" >&2
    exit 1
fi
build_type=$(cache_option CMAKE_BUILD_TYPE)
if [[ "$build_type" != "Release" ]]; then
    echo "CMAKE_BUILD_TYPE is '$build_type', expected Release" >&2
    exit 1
fi
for opt in USE_SSE4_1 USE_SSE4_2 USE_AVX USE_AVX2 USE_AVX512 USE_LZCNT USE_TZCNT USE_F16C USE_FMADD \
           DEBUG_RENDERER_IN_DEBUG_AND_RELEASE DEBUG_RENDERER_IN_DISTRIBUTION \
           PROFILER_IN_DEBUG_AND_RELEASE PROFILER_IN_DISTRIBUTION JPH_USE_DX12 JPH_USE_VK JPH_USE_MTL \
           DOUBLE_PRECISION USE_ASSERTS FLOATING_POINT_EXCEPTIONS_ENABLED GENERATE_DEBUG_SYMBOLS \
           INTERPROCEDURAL_OPTIMIZATION ENABLE_ALL_WARNINGS JPH_SAMPLES JPH_TESTS; do
    val=$(cache_option "$opt")
    if [[ "$val" != "OFF" ]]; then
        echo "$opt is '$val', expected OFF" >&2
        exit 1
    fi
done
# The forced-include argument is the one thing the configure hands the compiler
# that no other check looks at, so it is read back too: this is also the witness
# that the symver header reached the build under the path this script resolved.
for opt in CMAKE_C_FLAGS CMAKE_CXX_FLAGS; do
    val=$(cache_option "$opt")
    if [[ "$val" != "$FLAGS" ]]; then
        echo "$opt is '$val', expected the forced-include flags '$FLAGS'" >&2
        exit 1
    fi
done
deterministic=$(cache_option CROSS_PLATFORM_DETERMINISTIC)
if [[ "$deterministic" != "ON" ]]; then
    echo "CROSS_PLATFORM_DETERMINISTIC is '$deterministic', expected ON" >&2
    exit 1
fi
layers=$(cache_option OBJECT_LAYER_BITS)
if [[ "$layers" != "32" ]]; then
    echo "OBJECT_LAYER_BITS is '$layers', expected 32; the binding expects 32-bit object layers" >&2
    exit 1
fi

cmake --build "$BUILD" --target joltc --parallel "${JOBS:-$(nproc)}"

unstripped="$BUILD/lib/libjoltc.so"
if [[ ! -f "$unstripped" ]]; then
    echo "build did not produce $unstripped" >&2
    exit 1
fi
out="$SCRATCH/libjoltc.so"
strip -o "$out" "$unstripped"

# SSE2 only, the same floor as the stock package files and the Pin9 5.6
# rebuild. The CMake checks above are the first line; this is the second: the
# stripped file must not contain a VEX mnemonic (anything starting with v:
# AVX, FMA, F16C), an ymm or zmm operand, lzcnt, or an SSE3 through SSE4.2
# mnemonic. objdump prints GCC's rep bsf (f3 0f bc) as tzcnt. That encoding is
# generic x86-64 and is allowed.
#
# What follows is a list of mnemonics, not an enumeration of the ISA, and it is
# not complete. Measured on 22 December 2026, one synthetic objdump line per
# candidate against these patterns: of 73 candidates above or at the floor 55
# are matched and 18 are not, and of those 18 tzcnt is the allowed one,
# maskmovdqu is SSE2 and so below this floor, and pmaxsq, pminsub, pcmplt and
# pconflict do not assemble at all with this host's gcc and binutils, which
# leaves twelve genuine gaps: movbe, movntdq, sfence, monitor, pmaxsw, pmaxub,
# pminsw, pminub, pmuludq, pclmulqdq, pextrw and pinsrw. They are not added,
# because this host cannot say which of them sit above the SSE2 floor: binutils
# does not gate a mnemonic by ISA level, so `gcc -c -x assembler -march=x86-64`
# assembles every candidate, popcnt and lzcnt among them. A deny-list entry
# that is really an SSE2 instruction would refuse a legitimate build, which is
# a worse defect than the message this guard would have named. The check at the
# end is what makes the gap harmless: an instruction the list does not name
# still differs from the recorded bytes and is refused there, with the two
# numbers in the message rather than the mnemonic.
#
# The disassembly goes to a file first and grep reads the file. The pipeline
# form this replaces - objdump -d "$out" | grep -E -q ... - under pipefail -
# fails open in exactly the case the guard exists for: grep -q exits at the
# first match, objdump is still writing a library's disassembly (tens of
# megabytes for 2.7 MB of code), dies of SIGPIPE with status 141, pipefail
# takes that as the pipeline's status, and the if below sees a false branch,
# so a library that does carry a forbidden instruction is reported clean.
# Measured on 18 December 2026 against a 3000-function object with one AVX2
# store: the pipeline form printed "clean", the file form caught it. (The
# Pin9 5.6 rebuild script carries the same latent pattern; that tree's own
# committed 5.6 bytes passed the guard's intent, and the file is read-only
# upstream.)
# The hash check at the end of this script is what refuses a build whose bytes
# differ from the record, and the recorded bytes are clean, so a regression
# here costs the specific message and not the refusal; TB407 records the
# pattern in the reference's own script.
DIS="$SCRATCH/dis.txt"
objdump -d "$out" > "$DIS"
if grep -E -q \
    -e '[[:space:]](ymm|zmm|lzcnt)' \
    -e '[[:space:]]v[a-z]' \
    -e '[[:space:]](addsubp[ds]|haddp[ds]|hsubp[ds]|lddqu|movddup|movshdup|movsldup|fisttp)' \
    -e '[[:space:]](pabs[bwd]|palignr|phadd(sw|[dw])|phsub(sw|[dw])|pmaddubsw|pmulhrsw|pshufb|psign[bwd])' \
    -e '[[:space:]](blendv?p[ds]|dpp[ds]|extractps|insertps|movntdqa|mpsadbw|packusdw|pblend(vb|w)|pcmpeqq)' \
    -e '[[:space:]](pextr[bdq]|phminposuw|pinsr[bdq]|pmax(s[bd]|u[dw])|pmin(s[bd]|u[dw]))' \
    -e '[[:space:]](pmov(sx|zx)|pmuldq|pmulld|ptest|round(p[ds]|s[ds]))' \
    -e '[[:space:]](crc32|pcmp(estri|estrm|istri|istrm)|pcmpgtq|popcnt)' \
    "$DIS"; then
    echo "the stripped library has an instruction above SSE2 (VEX, SSE3-SSE4.2, lzcnt, ymm, or zmm)" >&2
    exit 1
fi

python3 - "$out" <<'PY'
import re, subprocess, sys
dump = subprocess.check_output(["objdump", "-T", sys.argv[1]], text=True, errors="replace")

def versions(prefix):
    found = []
    for line in dump.splitlines():
        m = re.search(prefix + r"_([0-9.]+)", line)
        if m:
            found.append(tuple(int(p) for p in m.group(1).split(".")))
    return found

def too_new(found, limit):
    return any(v > limit for v in found)

if too_new(versions("GLIBC"), (2, 34)) or too_new(versions("GLIBCXX"), (3, 4, 22)):
    sys.exit("symbol versions exceed GLIBC_2.34 or GLIBCXX_3.4.22")
fmod = [line.split() for line in dump.splitlines() if "GLIBC_2.2.5" in line and line.split()]
if not any(parts[-1] == "fmodf" for parts in fmod):
    sys.exit("fmodf is not bound to GLIBC_2.2.5")
print("symbol floor ok")
PY

# The refusal. Nothing is committed to compare against, so this is the only
# check that the bytes the recipe produced are the bytes the record names, and
# it runs last: a build that differs - a toolchain that differs, an option
# changed, a source commit moved - leaves the file on disk for inspection and
# exits non-zero, so nothing downstream can pick the artifact up as the record's.
got=$(sha256sum "$out" | awk '{ print $1 }')
got_size=$(stat -c %s "$out")
echo "$got  $out"
echo "size: $got_size bytes"
if [[ "$got" != "$EXPECTED_SHA" || "$got_size" != "$EXPECTED_SIZE" ]]; then
    echo "the rebuilt library is not the recorded file: sha256 $got, size $got_size; recorded $EXPECTED_SHA, size $EXPECTED_SIZE." >&2
    echo "The bytes depend on the toolchain PROVENANCE.txt names, and on the options above." >&2
    exit 1
fi
echo "wrote $out, which matches the record"