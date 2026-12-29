## A test's scratch folder belongs to its run, and not to its name

A test that writes scratch space under the system temp folder has two ways to
name that folder, and only one of them survives two runs of the same binary
sharing one `TMPDIR`. A name built from what the test is about — a case index, a
fixture case name, a plain label — is the same string in every run, so the two
runs reach one path. What each run then does with that path differs, and both
shapes collide. The estate test removed its directory before it wrote, so the
second run's removal landed on the folder the first still had open. The two
archive tests wrote into the shared path and removed the file, or the folder,
during teardown, so the other's removal landed on a write it had not made.
On Linux an open file's unlink succeeds and the handle outlives the directory
entry, which is why the damage shows up later and somewhere else than the
removal: SQLite reads a page from a file whose folder is gone and answers
`disk I/O error (code: 5898)`, and a plain read answers empty rather than failing
at the moment another process took it. A name carrying the process id, a random
uuid, or a nanosecond stamp and a sequence cannot be reached by the other run.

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
in every run. It now holds a guard per case. The case index went with the folder
name: the guard's sequence distinguishes the folders of one run as the index did.

Its teardown carried the same defect as the fixed folder names, on one path
instead of two runs. The store's `PoolCloser` was taken after the last
assertion, so an assertion that failed inside the case skipped the awaited close:
the guard then retried the removal for its bounded five seconds against the pool's
open handles and gave up, leaving `estate.sqlite` and its folder behind where the
platform refuses to delete an open file. The failure path is what the row asks
for and the one a red test takes, so the guard is now the case's first local and
the closer its second, taken straight after the connect and before the pool moves
into the context, and the whole body — the schema statements through the last
assertion — runs under `ferroan_testkit::caught`. The close is awaited before
`TempDir::finish` drops the guard and re-raises the body's own assertion, so a
failed case fails with the assertion's message and not with a folder the guard
could not remove. The case's census counts the answer the body returns rather
than a flag read before it, because the body's own assertions decide which of
the two counts it is and a panic must not half-count: `finish` re-raises the
assertion instead of returning, so the failing path adds no count.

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

The census behind those counts is reproducible, and its one exclusion is worth
naming because a grep does not make it: `temp_dir()` occurs on 41 lines of
`crates/`, `tools/` and `xtask/` on origin/main, one of them the module-doc
comment in `tests/restart_loop.rs` quoted above and not a call, which leaves 40
call sites. Three are the sites above. Of the other 37, three create nothing and
34 name their folder per run — with `Uuid::new_v4()`, with `std::process::id()`,
with the guard's own sequence, or with a pid and a counter beside it. `tools/`
holds no occurrence at all.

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

## What one failing assertion showed

The two-run experiment passes on a tree whose failure path is still broken,
because every case that runs to its end closes its pool. The condition the failure
path needs is an assertion that fails inside the case, so the experiment is one
case with `stored_public` negated in the comparison the review names, which makes
the recording's call and the fixture's reading of it disagree and reddens the
assertion that the recording's two readings of the estate agree.

`strace -f -e trace=openat,close,unlinkat` over the test binary gives the
ordering directly, and the two trees differ in it and nowhere else. Unfixed, the
two `openat` calls that take `estate.sqlite` come first, then the guard's
`unlinkat` of the file and of its folder, then one `close` — after the removal —
with the second descriptor's `close` only at process exit. Fixed, both connection
descriptors are closed and only then does the `unlinkat` run. Both runs exit 101
with the planted assertion's own message, so what the ordering witnesses is the
handles and not the outcome.

No committed test can carry that claim on Linux, and one written anyway would be
a test that passes against the code it names. Linux unlinks a file a handle still
holds, so the fixed and the unfixed tree both leave no folder behind and both
answer the same assertion; only the descriptor ordering differs, and that is
visible to `strace` and to a platform that refuses the deletion rather than to a
Rust assertion. Windows is where it is observable, as a sharing violation that
leaves `estate.sqlite` and its folder under `TMPDIR`. The witness recorded here
is therefore the ordering above, with the review's own probe on the same planted
fault beside it: 99 removal attempts over 5.01 seconds, every one finding five
open handles to `estate.sqlite`, against 24 case directories that closed and
disappeared on the unfaulted tree. The same Linux/Windows asymmetry and the same
substitute for a vacuous test are recorded for the IAR harnesses in
[docs/found/Q756.md](../../../docs/found/Q756.md).

## What the self-review of the merged tip found

One finding, in the fix above, and it was a real one to make even though no
wrong count was producible by it. The census after the loop counted each case
from `recorded_call.is_some()`, a flag read before the body ran, so what the
count recorded was the recording's call list and not the body's assertions.
The two cannot disagree today: the body matches the same moved value, its arms
carry no guard and no early exit, and `finish` re-raises on a panic so the
increment runs only where the body completed. That is also the argument against
the flag — a census whose correctness rests on the body having no other exit
is a census one refactor away from being wrong. The body now returns which arm
it took and the census counts that, so it records what the assertions
established.
