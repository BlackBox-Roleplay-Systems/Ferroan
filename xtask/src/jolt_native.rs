// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The guards in the deterministic Jolt build recipe, probed from the
//! committed text of the recipe itself.
//!
//! [`tools/jolt-native/linux-x64/build-deterministic.sh`](../../tools/jolt-native/linux-x64/build-deterministic.sh)
//! is the only build recipe in the repository that is neither Rust nor a C#
//! oracle, and it carries guards a wrong build can trip: the cache read-back,
//! the option checks over it, the instruction floor and the in-tree scratch
//! guard. Four defects in three of them were found by hand between 18 and 22
//! December 2026 ([docs/found/Q153.md](../../docs/found/Q153.md)) - the SSE2
//! pipeline failing open under `pipefail`, the read-back matching on the key
//! name alone and so accepting an `UNINITIALIZED` entry, a missing key ending
//! the script with no message, and the scratch guard skipping itself quietly -
//! which is the evidence that hand runs are not enough.
//!
//! This module is the probe. It slices `cache_option`, the option checks, the
//! instruction guard and the in-tree scratch guard out of the committed script
//! by text, writes them with their fixtures to a temporary directory, drives
//! them under `bash` and compares the observables: the exit status, what each
//! printed and what each said. Nothing here builds a library, fetches a commit
//! or writes inside the repository, so the whole probe costs a couple of
//! seconds and runs inside `cargo xtask check`'s test leg.
//!
//! The shape is [`dotnet_ci.rs`]'s, which slices the live setup's retry helper
//! out of `.github/actions/live-setup/action.yml` the same way and drives it
//! with stub commands; `the_guard_probes_catch_the_wrong_implementations` is
//! its `the_setup_pins_catch_the_wrong_implementations`, driving eleven wrong
//! implementations of the recipe's guards through the same probes and
//! requiring each to turn one red with the pin that names it.
//!
//! What is not here: the symbol floor and the SHA-256 and size check read the
//! library, and the source-commit check reads two checkouts, so those three
//! stay with the runs `PROVENANCE.txt` and the record carry.
//!
//! Unix only, and test only: the recipe is a bash script and the probe drives
//! it under bash, so the module declares `#[cfg(all(test, unix))]` and holds no
//! items on Windows or in a build that is not running the suite. Nothing here
//! is reachable from a `cargo xtask` task.

#[cfg(all(test, unix))]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// The recipe this module probes, relative to the repository root.
    const RECIPE: &str = "tools/jolt-native/linux-x64/build-deterministic.sh";

    /// The message the instruction guard prints when it catches one.
    const GUARD_CAUGHT: &str = "the stripped library has an instruction above \
        SSE2 (VEX, SSE3-SSE4.2, lzcnt, ymm, or zmm)";

    /// The forced-include argument the recipe hands the compiler, and the one
    /// its two flag entries must read back as. The recorded cache's own value
    /// names the header under the working tree of the repository that ran the
    /// build; this names a stand-in root instead, because the fixture is a
    /// tracked file and may not carry a host's path. The shape of the argument,
    /// which is what the read-back and the flag check both compare, is
    /// unchanged.
    const FORCED_INCLUDE: &str = "-include /opt/ferroan-jolt/glibc-fmodf-symver.h";

    /// Every entry the fixture holds, in the order the recorded cache holds
    /// them, thirty-three in all: the thirty keys the recipe reads back, which
    /// are the thirty the configure passes minus `JOLT_PHYSICS_ROOT` - which
    /// the recipe deliberately does not read back through `cache_option` -
    /// plus `OBJECT_LAYER_BITS`, which it reads back and the configure does
    /// not pass; plus that key's own `:UNINITIALIZED` entry, because the
    /// read-back must refuse it by name; plus `CMAKE_C_FLAGS_RELEASE`, the
    /// neighbour that makes the read-back's prefix rule testable; plus
    /// `CMAKE_DIAGNOSTIC_INIT`, the one value in the recorded cache that
    /// carries `=` inside itself.
    ///
    /// A slice of the 677-line `CMakeCache.txt` one recorded build wrote at
    /// the two pinned commits, compared against it entry by entry: the real
    /// file holds 171 entries and this holds the 33 the probe names, thirty
    /// byte-identical and three different, and all three differences are
    /// paths - the two flag entries of [`FORCED_INCLUDE`] and
    /// `JOLT_PHYSICS_ROOT`, whose real value names the build's own scratch
    /// directory. Of the real file's seventeen comment lines this keeps the
    /// four that introduce the syntax, with the build directory made a
    /// stand-in. The six lines that name a `/home/` toolchain path - one
    /// comment and five `INTERNAL` entries the read-back never asks for - are
    /// all dropped, which is the measured reason no host path can sit in a
    /// tracked file here. The twenty-four `:BOOL=OFF` entries,
    /// `CROSS_PLATFORM_DETERMINISTIC:BOOL=ON`, `OBJECT_LAYER_BITS` and
    /// `CMAKE_BUILD_TYPE:STRING=Release` are the values the recipe asks for,
    /// which is why the option probe's `recorded` case passes on it.
    const RECORDED_CACHE: &str = r#"# This is the CMakeCache file.
# For build in directory: /srv/build/q153/cmake-build
# The syntax for the file is as follows:
# KEY:TYPE=VALUE

CMAKE_BUILD_TYPE:STRING=Release

CMAKE_CXX_FLAGS:STRING=-include /opt/ferroan-jolt/glibc-fmodf-symver.h

CMAKE_C_FLAGS:STRING=-include /opt/ferroan-jolt/glibc-fmodf-symver.h

CMAKE_C_FLAGS_RELEASE:STRING=-O3 -DNDEBUG

CMAKE_OSX_ARCHITECTURES:STRING=

CROSS_PLATFORM_DETERMINISTIC:BOOL=ON

DEBUG_RENDERER_IN_DEBUG_AND_RELEASE:BOOL=OFF

DEBUG_RENDERER_IN_DISTRIBUTION:BOOL=OFF

DOUBLE_PRECISION:BOOL=OFF

JOLT_PHYSICS_ROOT:UNINITIALIZED=/srv/build/q153/JoltPhysics

OBJECT_LAYER_BITS:STRING=32

USE_ASSERTS:BOOL=OFF

CMAKE_DIAGNOSTIC_INIT:INTERNAL=CMD_AUTHOR=WARN;CMD_DEPRECATED=WARN;CMD_EXPERIMENTAL=WARN;CMD_STRICT=IGNORE;CMD_INSTALL_ABSOLUTE_DESTINATION=IGNORE;CMD_NON_TARGET_DIRECTIVE=IGNORE;CMD_POLICY=WARN;CMD_UNINITIALIZED=IGNORE;CMD_UNUSED_CLI=WARN

PROFILER_IN_DEBUG_AND_RELEASE:BOOL=OFF

PROFILER_IN_DISTRIBUTION:BOOL=OFF

ENABLE_ALL_WARNINGS:BOOL=OFF

FLOATING_POINT_EXCEPTIONS_ENABLED:BOOL=OFF

GENERATE_DEBUG_SYMBOLS:BOOL=OFF

INTERPROCEDURAL_OPTIMIZATION:BOOL=OFF

JPH_SAMPLES:BOOL=OFF

JPH_TESTS:BOOL=OFF

JPH_USE_DX12:BOOL=OFF

JPH_USE_MTL:BOOL=OFF

JPH_USE_VK:BOOL=OFF

USE_AVX:BOOL=OFF

USE_AVX2:BOOL=OFF

USE_AVX512:BOOL=OFF

USE_F16C:BOOL=OFF

USE_FMADD:BOOL=OFF

USE_LZCNT:BOOL=OFF

USE_SSE4_1:BOOL=OFF

USE_SSE4_2:BOOL=OFF

USE_TZCNT:BOOL=OFF
"#;

    /// One read-back case: the case name, the key it asks for, the edit its
    /// cache carries against [`RECORDED_CACHE`] (`None` for the fixture as the
    /// recorded build left it) and what `cache_option` must answer.
    struct CacheCase {
        name: &'static str,
        key: &'static str,
        edit: Option<(&'static str, &'static str)>,
        want: &'static str,
    }

    /// The eight answers the read-back's callers depend on. The last two are
    /// the two ways an option is ignored that the read-back exists to name: a
    /// key the project does not declare at all, which used to end the script
    /// with no message, and a `:UNINITIALIZED` entry, which CMake stores for a
    /// `-D` value the project never consumed while only warning.
    const CACHE_CASES: &[CacheCase] = &[
        CacheCase {
            name: "declared-string",
            key: "CMAKE_BUILD_TYPE",
            edit: None,
            want: "rc=0 out=[Release] err=[]",
        },
        CacheCase {
            name: "declared-bool",
            key: "USE_ASSERTS",
            edit: None,
            want: "rc=0 out=[OFF] err=[]",
        },
        CacheCase {
            name: "empty-value",
            key: "CMAKE_OSX_ARCHITECTURES",
            edit: None,
            want: "rc=0 out=[] err=[]",
        },
        CacheCase {
            name: "prefix-neighbour",
            key: "CMAKE_C_FLAGS",
            edit: None,
            // The same literal as [`RECORDED_CACHE`]'s `CMAKE_C_FLAGS` entry
            // and as [`FORCED_INCLUDE`]; the option probe's `recorded` case is
            // what ties the two together, because it passes only while the
            // fixture's flag entries read back as the argument the checks are
            // given.
            want: "rc=0 out=[-include /opt/ferroan-jolt/glibc-fmodf-symver.h] err=[]",
        },
        CacheCase {
            name: "value-with-equals",
            key: "CMAKE_DIAGNOSTIC_INIT",
            edit: None,
            want: "rc=0 out=[CMD_AUTHOR=WARN;CMD_DEPRECATED=WARN;CMD_EXPERIMENTAL=WARN;\
                   CMD_STRICT=IGNORE;CMD_INSTALL_ABSOLUTE_DESTINATION=IGNORE;\
                   CMD_NON_TARGET_DIRECTIVE=IGNORE;CMD_POLICY=WARN;\
                   CMD_UNINITIALIZED=IGNORE;CMD_UNUSED_CLI=WARN] err=[]",
        },
        CacheCase {
            name: "wrong-value",
            key: "USE_ASSERTS",
            edit: Some(("USE_ASSERTS:BOOL=OFF\n\n", "USE_ASSERTS:BOOL=ON\n\n")),
            want: "rc=0 out=[ON] err=[]",
        },
        CacheCase {
            name: "uninitialized",
            key: "JOLT_PHYSICS_ROOT",
            edit: None,
            want: "rc=1 out=[] err=[JOLT_PHYSICS_ROOT is UNINITIALIZED in the cache: CMake \
                   was passed it but the project does not consume it, so the build did not \
                   apply it]",
        },
        CacheCase {
            name: "missing-key",
            key: "DOUBLE_PRECISION",
            edit: Some(("DOUBLE_PRECISION:BOOL=OFF\n\n", "")),
            want: "rc=1 out=[] err=[DOUBLE_PRECISION is not in CMakeCache.txt, so the project \
                   does not declare that option at these commits]",
        },
    ];

    /// One option-check case: the case name, the edit its cache carries and
    /// what the recipe's checks must answer.
    struct OptionCase {
        name: &'static str,
        edit: Option<(&'static str, &'static str)>,
        want: &'static str,
    }

    /// The eight answers the checks give over the same fixture. `recorded` is
    /// the one that has to pass: it is the cache the recorded build wrote, so
    /// a check that refuses it would refuse the recipe's own build. The other
    /// seven are the refusals, each with the message the recipe prints, and
    /// they are the ones this record's four one-option runs proved by hand
    /// until now.
    const OPTION_CASES: &[OptionCase] = &[
        OptionCase {
            name: "recorded",
            edit: None,
            want: "rc=0 err=[]",
        },
        OptionCase {
            name: "wrong-build-type",
            edit: Some((
                "CMAKE_BUILD_TYPE:STRING=Release\n\n",
                "CMAKE_BUILD_TYPE:STRING=Debug\n\n",
            )),
            want: "rc=1 err=[CMAKE_BUILD_TYPE is 'Debug', expected Release]",
        },
        OptionCase {
            name: "osx-architectures",
            edit: Some((
                "CMAKE_OSX_ARCHITECTURES:STRING=\n\n",
                "CMAKE_OSX_ARCHITECTURES:STRING=x86_64;arm64\n\n",
            )),
            want: "rc=1 err=[CMAKE_OSX_ARCHITECTURES is 'x86_64;arm64'; the x86 flags were not \
                   applied]",
        },
        OptionCase {
            name: "wrong-bool",
            edit: Some(("USE_ASSERTS:BOOL=OFF\n\n", "USE_ASSERTS:BOOL=ON\n\n")),
            want: "rc=1 err=[USE_ASSERTS is 'ON', expected OFF]",
        },
        OptionCase {
            name: "not-deterministic",
            edit: Some((
                "CROSS_PLATFORM_DETERMINISTIC:BOOL=ON\n\n",
                "CROSS_PLATFORM_DETERMINISTIC:BOOL=OFF\n\n",
            )),
            want: "rc=1 err=[CROSS_PLATFORM_DETERMINISTIC is 'OFF', expected ON]",
        },
        OptionCase {
            name: "object-layer-bits",
            edit: Some((
                "OBJECT_LAYER_BITS:STRING=32\n\n",
                "OBJECT_LAYER_BITS:STRING=16\n\n",
            )),
            want: "rc=1 err=[OBJECT_LAYER_BITS is '16', expected 32; the binding expects 32-bit \
                   object layers]",
        },
        OptionCase {
            name: "flags-not-read-back",
            edit: Some((
                "CMAKE_C_FLAGS:STRING=-include /opt/ferroan-jolt/glibc-fmodf-symver.h\n\n",
                "CMAKE_C_FLAGS:STRING=\n\n",
            )),
            want: "rc=1 err=[CMAKE_C_FLAGS is '', expected the forced-include flags '-include \
                   /opt/ferroan-jolt/glibc-fmodf-symver.h']",
        },
        OptionCase {
            name: "missing-key",
            edit: Some(("DOUBLE_PRECISION:BOOL=OFF\n\n", "")),
            want: "rc=1 err=[DOUBLE_PRECISION is not in CMakeCache.txt, so the project does not \
                   declare that option at these commits]",
        },
    ];

    /// One synthetic `objdump -d` line per pattern the guard's grep carries,
    /// in the form the recorded disassembly prints them, plus the three lines
    /// that must pass. Each forbidden line is matched by exactly one of the
    /// eight patterns and by no other, so dropping a pattern leaves its own
    /// line uncaught; that was measured against the committed patterns one
    /// line at a time rather than assumed. The recorded library's own
    /// disassembly holds no `ymm` and no `zmm` - AVX is off - and `tzcnt`
    /// 169 times, which is the allowed case the recipe's comment names and
    /// not a hypothetical one.
    const DISASSEMBLY_CASES: &[(&str, &str)] = &[
        (
            "allow-movaps",
            "\t400220:\t0f 28 c1         \tmovaps %xmm1,%xmm0",
        ),
        (
            "allow-pxor",
            "\t400230:\t0f ef c0         \tpxor  %xmm0,%xmm0",
        ),
        (
            "allow-tzcnt",
            "\t33ed2:\tf3 0f bc ca       \ttzcnt  %edx,%ecx",
        ),
        (
            "forbid-lzcnt",
            "\t33ed2:\tf3 0f bc ca       \tlzcnt  %edx,%ecx",
        ),
        (
            "forbid-movddup",
            "\t4001c0:\tf2 0f 10 01      \tmovddup %xmm1,%xmm0",
        ),
        (
            "forbid-pblendvb",
            "\t4001e0:\t66 0f 38 10 c1   \tpblendvb %xmm1,%xmm0",
        ),
        (
            "forbid-popcnt",
            "\t400210:\tf3 0f b8 c1      \tpopcnt %ecx,%eax",
        ),
        (
            "forbid-ptest",
            "\t400200:\t66 0f 38 17 c0   \tptest  %xmm0,%xmm0",
        ),
        (
            "forbid-pshufb",
            "\t4001d0:\t66 0f 38 00 c1   \tpshufb %xmm1,%xmm0",
        ),
        (
            "forbid-pextrb",
            "\t4001f0:\t66 0f 3a 14 c1 00 \tpextrb $0x0,%xmm0,%eax",
        ),
        (
            "forbid-vaddps",
            "\t4001b0:\tc5 f2 58 c1      \tvaddps %xmm1,%xmm0",
        ),
    ];

    /// The recipe as committed, read from the working tree.
    fn recipe() -> String {
        std::fs::read_to_string(crate::repo_root().join(RECIPE))
            .unwrap_or_else(|error| panic!("cannot read {RECIPE}: {error}"))
    }

    /// The guard's folder, with every symlink resolved.
    ///
    /// The recipe's own scratch guard compares a resolved work-tree path - it
    /// runs `cd` and `pwd -P` on what `git rev-parse` answered - against the
    /// scratch argument as the caller spelled it, and the probe's `inside` case
    /// stands in for both sides of that comparison. A temp directory reached
    /// through a symlink, which `/tmp` is on macOS, would otherwise not match
    /// and the case would read as a guard that stopped refusing.
    fn resolved(path: &Path) -> PathBuf {
        path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
    }

    /// Run one harness script and return its stdout, failing the test with its
    /// stderr when the harness itself did not run.
    fn harness(script: &Path, dir: &Path) -> String {
        let output = Command::new("bash")
            .arg(script)
            .arg(dir)
            .output()
            .unwrap_or_else(|error| panic!("cannot run bash on {script:?}: {error}"));
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if !output.status.success() {
            panic!(
                "the harness {} failed:\n{stdout}{}",
                script.display(),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        stdout
    }

    /// Read the harness's one-line-per-case output into a map keyed by the
    /// case name, so the assertions do not depend on the order the shell
    /// walked its cases in. A line with no case name, a case printed twice and
    /// a case the table does not hold are each a failure, so the comparison
    /// cannot be satisfied by a subset of the cases.
    ///
    /// `label` names the probe in every failure, because two of them carry a
    /// case of the same name - `missing-key` is one in each - and a mutation
    /// that reddens both has to be attributable to the one the pin names.
    fn observables(label: &str, stdout: &str, want: &[(&str, &str)]) -> Vec<String> {
        let mut failures = Vec::new();
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for line in stdout.lines() {
            match line.split_once(' ') {
                Some((name, rest)) => {
                    if seen.insert(name, rest).is_some() {
                        failures.push(format!("{label}/{name}: the harness printed it twice"));
                    }
                }
                None => failures.push(format!(
                    "{label}: the harness printed a line with no case name: {line:?}"
                )),
            }
        }
        for (name, expected) in want {
            match seen.get(*name) {
                Some(actual) if *actual == *expected => {}
                Some(actual) => failures.push(format!(
                    "{label}/{name}: expected [{expected}] but the guard answered [{actual}]"
                )),
                None => failures.push(format!(
                    "{label}/{name}: the harness printed no line for this case"
                )),
            }
        }
        for name in seen.keys() {
            if !want.iter().any(|(wanted, _)| wanted == name) {
                failures.push(format!(
                    "{label}/{name}: the harness ran a case the table does not hold"
                ));
            }
        }
        failures
    }

    /// The fixture with one edit applied, asserted to be the only place that
    /// edit could land. An anchor the fixture no longer carries is a stale
    /// case, and it fails here rather than producing a cache nobody wrote.
    fn cache_with(edit: Option<(&str, &str)>) -> String {
        let Some((old, new)) = edit else {
            return RECORDED_CACHE.to_string();
        };
        let found = RECORDED_CACHE.matches(old).count();
        assert_eq!(
            found, 1,
            "the fixture carries {found} copies of the case's edit {old:?}"
        );
        let edited = RECORDED_CACHE.replace(old, new);
        assert_ne!(edited, RECORDED_CACHE, "the edit {old:?} changed nothing");
        edited
    }

    /// Slice one top-level bash function out of the recipe by its opening
    /// line, up to the first line that is exactly a closing brace. The recipe
    /// holds its functions at the top level, so that is the function's own
    /// end; `cache_option`'s body carries an `awk` program with braces in it
    /// and none of them opens a line.
    fn function_body(text: &str, opening: &str) -> Option<String> {
        let start = text.find(opening)?;
        let rest = &text[start..];
        let end = rest.find("\n}\n")? + "\n}\n".len();
        Some(rest[..end].to_string())
    }

    /// Slice one top-level run of statements out of the recipe: from its
    /// opening line to the first line that is exactly `fi`. Both guards the
    /// recipe carries outside a function are one `if` each, so the first `fi`
    /// is theirs.
    fn block(text: &str, opening: &str) -> Option<String> {
        let start = text.find(opening)?;
        let rest = &text[start..];
        let end = rest.find("\nfi\n")? + "\nfi\n".len();
        Some(rest[..end].to_string())
    }

    /// Slice one top-level run of statements between two anchors, the end
    /// anchor itself excluded. The recipe's option checks are a run of eleven
    /// `if`s with `fi` lines inside them, so the first `fi` is not their end
    /// and the build command that follows them is.
    fn region(text: &str, opening: &str, closing: &str) -> Option<String> {
        let start = text.find(opening)?;
        let rest = &text[start..];
        let end = rest.find(closing)?;
        Some(rest[..end].trim_end().to_string())
    }

    /// The recipe's cache read-back, as committed.
    fn cache_option_body(text: &str) -> Result<String, String> {
        function_body(text, "cache_option() {").ok_or_else(|| {
            "cache_option: the recipe no longer declares cache_option() {".to_string()
        })
    }

    /// The recipe's option checks, as committed: every read-back and every
    /// comparison the configure's options are held to.
    fn option_checks(text: &str) -> Result<String, String> {
        region(
            text,
            "arch=$(cache_option CMAKE_OSX_ARCHITECTURES)",
            "cmake --build \"$BUILD\"",
        )
        .ok_or_else(|| {
            "option-checks: the recipe no longer carries the run of checks between its first \
             read-back and its build command"
                .to_string()
        })
    }

    /// The recipe's instruction guard, as committed: the `DIS=` line, the
    /// disassembly, the grep over the file and the refusal.
    fn instruction_guard(text: &str) -> Result<String, String> {
        block(text, "DIS=\"$SCRATCH/dis.txt\"").ok_or_else(|| {
            "instruction-guard: the recipe no longer starts the guard with the DIS= line"
                .to_string()
        })
    }

    /// The recipe's in-tree scratch guard, as committed.
    fn scratch_guard(text: &str) -> Result<String, String> {
        block(
            text,
            "REPO_TOP=$(git -C \"$ROOT\" rev-parse --show-toplevel",
        )
        .ok_or_else(|| {
            "scratch-guard: the recipe no longer starts the guard with its REPO_TOP= line"
                .to_string()
        })
    }

    /// Drive the recipe's `cache_option` over the recorded cache and its
    /// eight cases.
    fn cache_probe(text: &str) -> Vec<String> {
        let body = match cache_option_body(text) {
            Ok(body) => body,
            Err(failure) => return vec![failure],
        };
        let dir = ferroan_testkit::TempDir::new("ferroan-q153-cache");
        let base = resolved(dir.path());
        let failures = run_cache_probe(&base, &body);
        dir.assert_removed();
        failures
    }

    fn run_cache_probe(dir: &Path, body: &str) -> Vec<String> {
        std::fs::create_dir_all(dir.join("cases")).unwrap();
        std::fs::write(dir.join("cache_option.sh"), body).unwrap();
        std::fs::write(dir.join("harness.sh"), CACHE_HARNESS).unwrap();
        let mut want = Vec::new();
        for case in CACHE_CASES {
            let folder = dir.join("cases").join(case.name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("CMakeCache.txt"), cache_with(case.edit)).unwrap();
            std::fs::write(folder.join("key"), format!("{}\n", case.key)).unwrap();
            want.push((case.name, case.want));
        }
        let stdout = harness(&dir.join("harness.sh"), dir);
        observables("cache", &stdout, &want)
    }

    /// Drive the recipe's option checks over the recorded cache and its eight
    /// cases. The checks run as a child bash each, because they end in `exit 1`
    /// and the probe has to read the status rather than be stopped by it.
    fn option_probe(text: &str) -> Vec<String> {
        let body = match cache_option_body(text) {
            Ok(body) => body,
            Err(failure) => return vec![failure],
        };
        let checks = match option_checks(text) {
            Ok(checks) => checks,
            Err(failure) => return vec![failure],
        };
        let dir = ferroan_testkit::TempDir::new("ferroan-q153-options");
        let base = resolved(dir.path());
        let failures = run_option_probe(&base, &body, &checks);
        dir.assert_removed();
        failures
    }

    fn run_option_probe(dir: &Path, body: &str, checks: &str) -> Vec<String> {
        std::fs::create_dir_all(dir.join("cases")).unwrap();
        std::fs::write(dir.join("flags"), format!("{FORCED_INCLUDE}\n")).unwrap();
        let mut script = String::from("set -euo pipefail\n");
        script.push_str(body);
        script.push('\n');
        script.push_str(checks);
        script.push('\n');
        std::fs::write(dir.join("guard.sh"), script).unwrap();
        std::fs::write(dir.join("harness.sh"), OPTION_HARNESS).unwrap();
        let mut want = Vec::new();
        for case in OPTION_CASES {
            let folder = dir.join("cases").join(case.name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("CMakeCache.txt"), cache_with(case.edit)).unwrap();
            want.push((case.name, case.want));
        }
        let stdout = harness(&dir.join("harness.sh"), dir);
        observables("options", &stdout, &want)
    }

    /// Drive the recipe's instruction guard over the synthetic disassembly
    /// lines. Each case writes its line, runs the committed guard as a child
    /// bash with `objdump` stubbed to print that line, and records the exit
    /// status, the guard's message and whether the file the guard disassembled
    /// into holds the line it was given - which is the witness that the guard
    /// read a file and not a pipeline, the shape TB407 records.
    fn instruction_probe(text: &str) -> Vec<String> {
        let guard = match instruction_guard(text) {
            Ok(guard) => guard,
            Err(failure) => return vec![failure],
        };
        let dir = ferroan_testkit::TempDir::new("ferroan-q153-instruction");
        let base = resolved(dir.path());
        let failures = run_instruction_probe(&base, &guard);
        dir.assert_removed();
        failures
    }

    fn run_instruction_probe(dir: &Path, guard: &str) -> Vec<String> {
        std::fs::create_dir_all(dir.join("lines")).unwrap();
        std::fs::create_dir_all(dir.join("scratch")).unwrap();
        let mut script = String::from("set -euo pipefail\nobjdump() { cat \"$FIXTURE\"; }\n");
        script.push_str(guard);
        std::fs::write(dir.join("guard.sh"), script).unwrap();
        std::fs::write(dir.join("harness.sh"), GUARD_HARNESS).unwrap();
        let mut owned: Vec<(String, String)> = Vec::new();
        for (name, line) in DISASSEMBLY_CASES {
            std::fs::write(
                dir.join("lines").join(format!("{name}.txt")),
                format!("{line}\n"),
            )
            .unwrap();
            let caught = name.starts_with("forbid-");
            owned.push((
                (*name).to_string(),
                if caught {
                    format!("rc=1 witness=yes err=[{GUARD_CAUGHT}]")
                } else {
                    "rc=0 witness=yes err=[]".to_string()
                },
            ));
        }
        let want: Vec<(&str, &str)> = owned
            .iter()
            .map(|(name, expected)| (name.as_str(), expected.as_str()))
            .collect();
        let stdout = harness(&dir.join("harness.sh"), dir);
        observables("instruction", &stdout, &want)
    }

    /// Drive the recipe's in-tree scratch guard with `git` stubbed, so the
    /// three cases it has are the three a run can be in: a scratch directory
    /// inside the work tree, one outside it, and a run whose own directory is
    /// not inside a resolvable work tree at all.
    fn scratch_probe(text: &str) -> Vec<String> {
        let guard = match scratch_guard(text) {
            Ok(guard) => guard,
            Err(failure) => return vec![failure],
        };
        let dir = ferroan_testkit::TempDir::new("ferroan-q153-scratch");
        let base = resolved(dir.path());
        let failures = run_scratch_probe(&base, &guard);
        dir.assert_removed();
        failures
    }

    fn run_scratch_probe(dir: &Path, guard: &str) -> Vec<String> {
        std::fs::create_dir_all(dir.join("tree")).unwrap();
        let mut script =
            String::from("set -euo pipefail\ngit() { printf '%s\\n' \"$FAKE_TOP\"; }\n");
        script.push_str(guard);
        std::fs::write(dir.join("guard.sh"), script).unwrap();
        std::fs::write(dir.join("harness.sh"), SCRATCH_HARNESS).unwrap();
        let stdout = harness(&dir.join("harness.sh"), dir);
        observables(
            "scratch",
            &stdout,
            &[
                ("inside", "rc=1 lines=4 refusal=yes note=no"),
                ("outside", "rc=0 lines=0 refusal=no note=no"),
                ("no-work-tree", "rc=0 lines=2 refusal=no note=yes"),
            ],
        )
    }

    /// What a small fixture cannot witness: the form of the instruction
    /// guard, and the two alternatives of its first pattern. TB407's fail-open
    /// needs a library's worth of disassembly still in flight when `grep -q`
    /// exits, so the probe cannot reproduce it with one synthetic line; the
    /// form that replaces it - the disassembly written to a file, the grep
    /// reading the file - is pinned here instead, over the sliced guard and not
    /// over the whole recipe, because the recipe's own comment above the guard
    /// quotes the pipeline form it replaced. The first pattern's `ymm` and
    /// `zmm` are pinned here for the same reason from the other side: the
    /// recorded disassembly holds no `ymm` and no `zmm`, AVX being off, and no
    /// `objdump -d` form puts whitespace before a register name, so no
    /// synthetic line can witness either and narrowing the pattern to
    /// `(lzcnt)` would otherwise leave every probe green.
    fn form_pins(guard: &str) -> Vec<String> {
        let mut failures = Vec::new();
        let wanted = [
            (
                "objdump -d \"$out\" > \"$DIS\"",
                "the disassembly is written to a file before grep reads it",
            ),
            (
                "\"$DIS\"; then",
                "grep reads the file the disassembly was written to",
            ),
        ];
        for (needle, why) in wanted {
            if !guard.contains(needle) {
                failures.push(format!("form: {why}: the guard is missing {needle:?}"));
            }
        }
        if guard.contains("| grep") {
            failures.push(
                "form: the guard is the pipeline form TB407 records as failing open under \
                 pipefail: the guard carries \"| grep\""
                    .to_string(),
            );
        }
        // The two alternatives no synthetic line can witness, read out of the
        // guard's `-e` arguments and not out of its whole text: the message the
        // guard prints when it catches something names all three of the first
        // pattern's alternatives, so a substring check over the guard would
        // pass on the message alone even with the pattern gone. Scanning only
        // the `-e` arguments is what makes this pin non-vacuous, and it fails
        // closed: a guard whose patterns are spelled differently enough that
        // none is found reports both alternatives as lost.
        let mut seen = [false, false];
        for line in guard.lines() {
            if let Some(rest) = line.trim_start().strip_prefix("-e '") {
                if let Some(pattern) = rest.split('\'').next() {
                    if pattern.contains("ymm") {
                        seen[0] = true;
                    }
                    if pattern.contains("zmm") {
                        seen[1] = true;
                    }
                }
            }
        }
        for (index, needle) in [(0, "ymm"), (1, "zmm")] {
            if !seen[index] {
                failures.push(format!(
                    "form: no -e pattern carries {needle:?}: the deny list has lost one of the \
                     two alternatives the recorded disassembly gives no witness to"
                ));
            }
        }
        failures
    }

    /// Every probe the recipe must pass, over the text it is given.
    ///
    /// The form pins read the sliced instruction guard and so does the
    /// instruction probe below, so a recipe that has lost the guard's `DIS=`
    /// anchor would be named twice; only the pins look here, and the probe's
    /// own copy of that failure is the one that stands.
    fn probes(text: &str) -> Vec<String> {
        let mut failures = cache_probe(text);
        failures.extend(option_probe(text));
        if let Ok(guard) = instruction_guard(text) {
            failures.extend(form_pins(&guard));
        }
        failures.extend(instruction_probe(text));
        failures.extend(scratch_probe(text));
        failures
    }

    /// The committed recipe passes every probe. This is the test a regression
    /// turns red; the one below is the test that proves it can.
    #[test]
    fn the_committed_recipe_passes_every_guard_probe() {
        let failures = probes(&recipe());
        assert!(
            failures.is_empty(),
            "the recipe's guards answered otherwise than the record says:\n{}",
            failures.join("\n")
        );
    }

    /// A probe suite that cannot go red is decoration. Each mutation below is
    /// a wrong implementation of one of the recipe's guards, and every one
    /// must turn a probe red with the pin that names it, so a probe that has
    /// quietly stopped seeing its case cannot pass as a catch. The eleven are the
    /// four guards this recipe's review history found broken between 18 and 22
    /// December 2026 - the SSE2 pipeline failing open under `pipefail`, the
    /// read-back matching on the key name alone and accepting an `UNINITIALIZED`
    /// entry, a missing key ending the script with no message, and the in-tree
    /// scratch guard skipping itself quietly - plus the ways each can break
    /// again, among them the one over-refusal the recipe's own comment above
    /// the guard calls a worse defect than the message the guard would have
    /// named: a deny-list entry that is really an SSE2 instruction, refusing a
    /// legitimate build.
    #[test]
    fn the_guard_probes_catch_the_wrong_implementations() {
        let text = recipe();
        for (name, edits, pin) in MUTATIONS {
            let mutated = apply(&text, name, edits);
            let failures = probes(&mutated);
            assert!(
                !failures.is_empty(),
                "the mutation {name:?} changed nothing the probes can see"
            );
            assert!(
                failures.iter().any(|failure| failure.contains(pin)),
                "the mutation {name:?} did not turn a probe red with the pin that names it; \
                 failures: {}",
                failures.join("; ")
            );
        }
    }

    /// Apply one mutation's edits to the recipe, asserting each anchor is
    /// there exactly once and that the result differs from what it started
    /// from. An anchor that no longer matches is a stale mutation, and a
    /// mutation that changes nothing is a vacuous one; both are failures
    /// rather than skips, so the suite cannot quietly stop proving anything.
    fn apply(text: &str, name: &str, edits: &[(&str, &str)]) -> String {
        let mut mutated = text.to_string();
        for &(old, new) in edits {
            let found = mutated.matches(old).count();
            assert_eq!(
                found, 1,
                "the mutation {name:?} carries {found} copies of its anchor {old:?}; update it \
                 with the recipe"
            );
            let replaced = mutated.replace(old, new);
            assert_ne!(
                replaced, mutated,
                "the mutation {name:?} changed nothing at {old:?}"
            );
            mutated = replaced;
        }
        mutated
    }

    /// The recipe parses as bash. The four probes above slice four runs of
    /// statements out of it and execute those; this is the one that says the
    /// file as a whole is still a script, which a syntax error somewhere the
    /// probes do not slice would otherwise leave for the first person to run
    /// it to find.
    #[test]
    fn the_recipe_parses_as_bash() {
        let output = Command::new("bash")
            .arg("-n")
            .arg(crate::repo_root().join(RECIPE))
            .output()
            .unwrap_or_else(|error| panic!("cannot run bash -n: {error}"));
        assert!(
            output.status.success(),
            "bash -n refuses the recipe:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The cache read-back's harness: one line per case, the exit status, what
    /// `cache_option` printed and what it said. `BUILD` is the global the
    /// committed function reads, so the harness points it at the case's own
    /// cache before it calls the function, the way the recipe does.
    const CACHE_HARNESS: &str = r#"
set -u
dir="$1"
# shellcheck source=/dev/null
source "$dir/cache_option.sh"

for case in "$dir/cases"/*; do
    name=$(basename "$case")
    BUILD="$case"
    err="$case/err"
    key=$(cat "$case/key")
    out=$(cache_option "$key" 2>"$err")
    rc=$?
    out=$(printf '%s' "$out" | tr '\n' '|')
    printf '%s rc=%s out=[%s] err=[%s]\n' "$name" "$rc" "$out" "$(cat "$err")"
done
"#;

    /// The option checks' harness: one child bash per case, running the
    /// committed read-back and the committed checks over that case's cache,
    /// with the forced-include argument the recipe would pass read from the
    /// file beside it rather than written out a second time here.
    const OPTION_HARNESS: &str = r#"
set -u
dir="$1"

for case in "$dir/cases"/*; do
    name=$(basename "$case")
    err="$case/err"
    BUILD="$case" FLAGS=$(cat "$dir/flags") bash "$dir/guard.sh" 2>"$err"
    rc=$?
    printf '%s rc=%s err=[%s]\n' "$name" "$rc" "$(cat "$err")"
done
"#;

    /// The instruction guard's harness: one child bash per case, running the
    /// committed guard with `objdump` stubbed, and one observable line per
    /// case carrying the exit status, whether the file the guard disassembled
    /// into holds the line it was given, and what the guard said.
    const GUARD_HARNESS: &str = r#"
set -u
dir="$1"
out="$dir/libjoltc.so"
for line in "$dir/lines"/*.txt; do
    name=$(basename "$line" .txt)
    cp "$line" "$dir/fixture.txt"
    rm -f "$dir/scratch/dis.txt"
    err=$(SCRATCH="$dir/scratch" out="$out" FIXTURE="$dir/fixture.txt" \
        bash "$dir/guard.sh" 2>&1 >/dev/null)
    rc=$?
    witness=no
    if [ -f "$dir/scratch/dis.txt" ] && cmp -s "$dir/scratch/dis.txt" "$line"; then
        witness=yes
    fi
    printf '%s rc=%s witness=%s err=[%s]\n' "$name" "$rc" "$witness" "$err"
done
"#;

    /// The in-tree scratch guard's harness: one child bash per case, with
    /// `git` stubbed to answer whatever that case needs the work tree to be.
    const SCRATCH_HARNESS: &str = r#"
set -u
dir="$1"

run_case() {
    name="$1"
    top="$2"
    scratch="$3"
    err="$dir/err-$name"
    ROOT="$dir" FAKE_TOP="$top" SCRATCH="$scratch" bash "$dir/guard.sh" 2>"$err"
    rc=$?
    refusal=no
    note=no
    if grep -q "is inside this repository's working tree" "$err"; then
        refusal=yes
    fi
    if grep -q "the in-tree scratch check is skipped" "$err"; then
        note=yes
    fi
    lines=$(wc -l < "$err" | tr -d ' ')
    printf '%s rc=%s lines=%s refusal=%s note=%s\n' "$name" "$rc" "$lines" "$refusal" "$note"
}

run_case inside "$dir/tree" "$dir/tree/inner"
run_case outside "$dir/tree" "$dir/outside"
run_case no-work-tree "" "$dir/outside"
"#;

    /// One wrong implementation: its name, the edits that make it, and the pin
    /// its own failure must carry.
    type Mutation = (
        &'static str,
        &'static [(&'static str, &'static str)],
        &'static str,
    );

    /// The eleven wrong implementations, each with the pin its own failure must
    /// carry.
    const MUTATIONS: &[Mutation] = &[
        (
            "the read-back accepts an UNINITIALIZED entry",
            &[(
                r#"    if [[ "${type%%=*}" == "UNINITIALIZED" ]]; then
        echo "$1 is UNINITIALIZED in the cache: CMake was passed it but the project does not consume it, so the build did not apply it" >&2
        return 1
    fi
"#,
                "",
            )],
            "uninitialized:",
        ),
        (
            "the read-back matches on the key name alone",
            &[(
                r#"            index($1, k) == 1 && substr($1, length(k) + 1, 1) == ":" {"#,
                r#"            index($1, k) > 0 {"#,
            )],
            "prefix-neighbour:",
        ),
        (
            "a missing key ends the script with no message",
            &[(
                r#"            END { if (!found) exit 1 }"#,
                r#"            END { }"#,
            )],
            "cache/missing-key:",
        ),
        (
            "the read-back cuts the value at the first equals",
            &[(
                r#"    printf '%s\n' "${line#*=}""#,
                r#"    printf '%s\n' "${line%%=*}""#,
            )],
            "value-with-equals:",
        ),
        (
            "a key drops out of the option checks",
            &[(
                "DOUBLE_PRECISION USE_ASSERTS FLOATING_POINT_EXCEPTIONS_ENABLED",
                "DOUBLE_PRECISION FLOATING_POINT_EXCEPTIONS_ENABLED",
            )],
            "options/wrong-bool:",
        ),
        (
            "the read-back is extended to the key the recipe leaves to the source-commit check",
            &[(
                "build_type=$(cache_option CMAKE_BUILD_TYPE)",
                "physics=$(cache_option JOLT_PHYSICS_ROOT)\nbuild_type=$(cache_option \
                 CMAKE_BUILD_TYPE)",
            )],
            "options/recorded:",
        ),
        (
            "the guard reads a pipeline instead of the file",
            &[
                (
                    r#"objdump -d "$out" > "$DIS"
if grep -E -q \
"#,
                    r#"if objdump -d "$out" | grep -E -q \
"#,
                ),
                (r#"    "$DIS"; then"#, r#"    -; then"#),
            ],
            "form:",
        ),
        (
            "the deny list loses the lzcnt, ymm and zmm pattern",
            &[(
                r#"    -e '[[:space:]](ymm|zmm|lzcnt)' \
"#,
                "",
            )],
            "forbid-lzcnt:",
        ),
        (
            "the deny list refuses tzcnt, which the recipe allows",
            &[(r#"(ymm|zmm|lzcnt)"#, r#"(ymm|zmm|lzcnt|tzcnt)"#)],
            "allow-tzcnt:",
        ),
        (
            "the in-tree scratch guard stops refusing",
            &[(
                r#"            exit 1
            ;;
    esac"#,
                r#"            ;;
    esac"#,
            )],
            "inside:",
        ),
        (
            "the in-tree scratch guard skips itself quietly",
            &[(
                r#"else
    echo "note: $ROOT is not inside a resolvable Git work tree, so the in-tree scratch check is skipped." >&2
    echo "This run will not refuse a scratch directory that sits inside some repository's working tree; put it on the build disk." >&2
fi"#,
                "fi",
            )],
            "no-work-tree:",
        ),
    ];
}
