# Jolt native for the C# side

The recipe, the record and the decision for the deterministic Jolt 5.7 joltc
the C# side of the live Jolt comparison runs, under
[D-Q153](../../docs/decisions/D-Q153-deterministic-joltc-5-7.md). This is not a
Ferroan dependency: no crate links it, and no production Ferroan code path
reads it. Ferroan keeps linking Jolt 5.6.0 through `oxijolt-sys` 1.6.0, and the
four physics `cargo xtask jolt` oracles keep the Pin9 clone's deterministic 5.6
native ([D157](../../docs/decisions/D157-pin10-a-split-tranquillity.md)).

**The library is not in this repository.** What Git carries is the recipe, the
forced-include header, the record and the notice; the 2,709,968-byte
`libjoltc.so` is built from the recipe wherever it is needed, and the recipe
refuses to finish unless the bytes it produced are the recorded SHA-256
`3afbf345…ae8aee5`. A public repository's history keeps the recipe and its hash
instead of the artifact, so a run of the recipe from a checkout does not leave a
`.so` where a commit would pick it up: the script refuses a scratch directory
inside the working tree, and prints that it skipped the check when the script's
own directory is not inside a resolvable work tree, because a copy run from
outside any repository has no tree to compare against.

## linux-x64

| File | What it is |
| --- | --- |
| `PROVENANCE.txt` | The record: the two commits, every build option, the toolchain, the measurements against the JoltPhysics.Native 1.3.0 package file, the SHA-256 and size, and the licences |
| `build-deterministic.sh` | Rebuilds it: `build-deterministic.sh <scratch-dir> [joltc-src] [jolt-src]`, the recipe the Pin9 deterministic 5.6 rebuild uses. It fetches both pinned commits at depth 1 when no source path is given, and reads a path it is handed without writing to it |
| `glibc-fmodf-symver.h` | The header the build force-includes; pins `fmodf` to GLIBC_2.2.5 so the library loads on the package's glibc floor |

The library the recipe writes is joltc `b6057a04ce` with Jolt Physics v5.7.0
`cf16769bb0`, `CROSS_PLATFORM_DETERMINISTIC`, single precision, SSE2 only:
2,709,968 bytes, SHA-256 `3afbf345…ae8aee5`. The bytes depend on the toolchain
`PROVENANCE.txt` names, so a different toolchain fails the script's check at
the end rather than writing a file nobody recorded.

To build it, on the build disk and outside the worktree - for example on the
build host, whose build disk is `/srv/netboot`:

```sh
tools/jolt-native/linux-x64/build-deterministic.sh /srv/netboot/ferroan-build/q153-jolt-native/build-a
```

The scratch directory holds the CMake build and, when no source paths are
given, the two checkouts; nothing under it is part of this repository. Supply
`<joltc-src> <jolt-src>` to build against checkouts you already have at the two
pinned commits. A wrong commit, an option the project does not consume, an
instruction above SSE2, a symbol floor above GLIBC 2.34 or GLIBCXX 3.4.22, or
bytes that are not the record's each stop the script with a message. The first
four name what they caught - every option the configure passes is read back out
of `CMakeCache.txt` and checked against the value the script asked for, except
`JOLT_PHYSICS_ROOT`, which joltc consumes as a plain variable and whose checkout
the script verifies by commit before it configures - and the last is the one
that catches everything, because an instruction or an option outside those
checks still differs from the recorded bytes and is refused there. The
instruction guard's list is a list of mnemonics rather than an enumeration of
the ISA; the script's comment above it carries the measurement of what it does
not name.

Four of those checks are exercised by a committed probe rather than only by the
runs this record carries. [`xtask/src/jolt_native.rs`](../../xtask/src/jolt_native.rs)
slices the cache read-back, the option checks over it, the instruction guard and
the in-tree scratch guard out of the script, drives them under `bash` over a
slice of the recorded `CMakeCache.txt` - the recorded cache itself has to pass,
and seven perturbations of it have to refuse with their own messages - and over
one synthetic `objdump -d` line per pattern the guard carries, and `cargo xtask
check` runs it; eleven wrong implementations of the four guards are required to
turn it red, each with the pin that names it. The symbol floor and the hash
check at the end read the library itself, and the source-commit check reads two
checkouts, so those three stay with the runs `PROVENANCE.txt` and
[docs/found/Q153.md](../../docs/found/Q153.md) carry.

## How the C# side consumes it

Pin10's loader checks the native's SHA-256 against the builds it records, and
records only the JoltPhysics.Native package's stock files (`JoltNative.cs`
149-159, in `Source/OpenSim.Region.PhysicsModules.Jolt.Backend/` at
`7dbaf74dd6`; the linux-x64 row there is the hash `PROVENANCE.txt` measures
against). It refuses an unrecorded file unless the region runs with
`[Jolt] AllowUnrecordedNative = true` (`JoltConfig.cs` 107, 238 and 510 and
`JoltScene.cs` 453, both in `Source/OpenSim.Region.PhysicsModules.Jolt/`), the
key the module's own refusal message names for a build you made yourself. So the live harness
builds this library, overlays the result over the package's linux-x64
`libjoltc.so` in the published region output and writes that key for a
`--physics jolt` run: `Locate` (`JoltNative.cs` 236) checks
`runtimes/<rid>/native/` first and the flat copy beside the assemblies second,
and the harness publishes with `-r linux-x64` (`xtask/src/live.rs` 1821-1822),
which puts the file in the output folder itself. That overlay, its key, and the
overlaid file's SHA-256 check against `PROVENANCE.txt` - which the unrecorded
key makes the only check there is - are the live harness's work under P3.15b
(Q153b), and a run without the flag loads no Jolt native at all
([docs/LIVE.md](../../docs/LIVE.md)).

The harness is wired to it as of Q153a and Q153b: `cargo xtask live run <scenario>
[grid] --physics jolt` builds this library from the recipe above into a cache
keyed by the recipe's own bytes (`xtask/src/jolt_library.rs`), checks the bytes
against `PROVENANCE.txt` and the recipe's two constants, overlays the result
over the published region output's stock `libjoltc.so` and writes
`[Jolt] AllowUnrecordedNative = true` for the run. Building this library still
does not close P3.15. The row is split: P3.15a is the harness's `--physics jolt`
switch and its two `meshing` keys, P3.15b the overlay and its hash check, P3.15c the
Ferroan production wiring the Q153 blocker recorded as missing (the character,
Q152's collision plane, the feet readouts, and writer exclusivity between the
stand-in and the character), and P3.15d the two-session compare. The version
tension the decision records but cannot settle - deterministic 5.7 on the C#
side against deterministic 5.6 here and in the P3.57 recording - sits on
P3.15d.
