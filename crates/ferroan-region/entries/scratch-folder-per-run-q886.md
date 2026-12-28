## A test's scratch folder belongs to its run, and not to its name

A test that writes scratch space under the system temp folder has two ways to
name that folder, and only one of them survives two runs of the same binary
sharing one `TMPDIR`. A name built from what the test is about — a case index, a
fixture case name, a plain label — is the same string in every run, so the two
runs reach one path. Each then clears the path before it writes, and the second
clear lands on the folder the first still has open. On Linux an open file's
unlink succeeds and the handle outlives the directory entry, which is why the
damage shows up later and somewhere else than the removal: SQLite reads a page
from a file whose folder is gone and answers `disk I/O error (code: 5898)`, and a
plain read answers empty rather than failing at the moment another process took
it. A name carrying the process id, a random uuid, or a nanosecond stamp and a
sequence cannot be reached by the other run.

The workspace already has the guard for this and 417 call sites of it on
origin/main: [`ferroan_testkit::TempDir`](../../ferroan-testkit/README.md)
creates `<temp>/<prefix>-<pid>-<nanos>-<sequence>` and removes the folder with
its contents when the guard drops, on a panicking test as well as on a passing
one, retrying for a bounded five seconds where a handle another process holds
closes late and warning instead of panicking inside a drop. Three sites had not
taken it.

The estate store test in `tests/regions_lifecycle.rs` built
`ferroan-q690-estate-{index}` and wrote `estate.sqlite` into it, one folder per
recorded modify case. Its index is a position in the fixture, so it is identical
in every run. It now holds a guard per case, and keeps the teardown it already
had — the store's `PoolCloser` closes every holder, the drops release the context
and the pool inside it, and `assert_removed` then reddens the test if the folder
survives them, which is the same claim the manual removal made and a stronger one
on the paths that never reach it. The case index went with the folder name: the
guard's sequence distinguishes the folders of one run as the index did.

The colon-named-file unit test in `crates/ferroan-scene/src/iar/source.rs` built
`ferroan-iar-source-unit` and wrote `http:probe.iar` into it, then removed the
file and left the folder. The guard removes folder and file together, so the
test's own removal is gone with it.

The fixture replay in `crates/ferroan-scene/src/iar/replay.rs` built
`ferroan-iar-replay-{name}`, one folder per fixture case, and is the site the
sweep found rather than the brief. Its name is the case's, so two runs of one
binary met on the first case that needs a source directory. The guard stands in
the branch that needs the source and drops when that branch ends, which is
the point the manual removal already ran, so the folder's lifetime is unchanged
on the passing path and now covers a panic inside the run; the path itself
still survives the branch, because the run's own text folds it back into the
fixture's `{scratch}` token before any comparison.

Three further `temp_dir()` sites create nothing and were left alone: the region
`main.rs` test points `config_dir` at the temp folder to ask for a master ini
nothing creates, `tests/restart_loop.rs` counts this process's own descriptors
under it rather than writing there — its module doc already says a census of the
directory itself would race another lane's files — and
`crates/ferroan-services/src/asset/fsfiles.rs` pushes it into a list of prefixes
for a warning about a spool configured inside one. A fixed name that is only ever
read cannot collide, and the sweep read every `create_dir` and `create_dir_all`
in `crates/`, `tools/` and `xtask/` to confirm no test builds a fixed path as a
literal.

## What two runs started together showed

The experiment is two copies of one test binary started at the same instant under
one `TMPDIR`, which is the condition the fixed names cannot survive and the only
one a single run cannot produce.

Against the unfixed tree the estate test reddened 20 rounds of 20, every round
with `disk I/O error (code: 5898)` on a schema statement — the folder gone out
from under an open database, as the mechanism above says. The two scene sites
reddened 12 rounds of 60, in two different ways: the replay's log line count
answered short, and the probe read answered empty where the probe file had been
written. Reverting only those two files and leaving the region's guard in place
reproduces the 12 of 60, so both scene sites are proved red without their guard
and not merely untested.

With the guards the same experiments pass: 20 rounds of 20 for the estate test,
10 of 10 for the whole `regions_lifecycle` binary with its other four tests, and
20 of 20 for the scene binary's two, and no folder is left under the `TMPDIR` by
any round.