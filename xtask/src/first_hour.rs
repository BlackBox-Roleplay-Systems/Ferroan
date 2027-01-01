// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q922: judge the two first-hour recordings against the two expected lists.
//!
//! Each side runs alone and writes its own recording beside its region's log;
//! this arm reads that recording back, checks it is the side it says it is,
//! keeps a copy of it under `.scratch/live/first-hour/<side>` so the next run
//! clearing `grid/` cannot take it, and reports the verdict counts the walk got.
//! It writes no table: the run leg has no second side to put beside the first,
//! and a table with one column in it is not the brief's table.
//! `live compare first-hour` starts nothing: it finds the recording each side
//! left, takes the newest of each and judges the two together, which is the only
//! place the brief's one table with both servers side by side can be written.
//!
//! Both lists are read from the repository, not from a run directory, so a run
//! cannot edit its own expectations. `fixtures/first-hour/gaps.txt` holds the
//! steps the walk did and a server did not answer, each with the item that
//! closes that server's door; `fixtures/first-hour/untried.txt` holds the steps
//! the walk does not do yet, each with the item that teaches it. Both can only
//! shrink: a listed step that begins to work fails the compare.
//!
//! A step the **reference** region does not answer fails the compare whatever
//! either list says, and a line naming it is for the table's last column and not
//! for an excuse: the pin is the ground truth, so a step it does not answer is a
//! step to look at again rather than a door to wait for. `look-at-profile` is
//! that case today, and the determination is in `docs/found/Q922.md`.

use std::path::{Path, PathBuf};

use ferroan_bot::first_hour::{self, Observed};

/// Where a run's recording is written, beside the region's own log. The bot
/// writes it with `region_log.with_extension(RECORDING)`; this arm reads it back
/// the same way, and the two halves have to name the same string.
const RECORDING: &str = first_hour::RECORD_NAME;

/// The expected-gap list. One line per step the walk did and the server did not
/// answer, and the item that closes the server's door.
const GAPS: &str = include_str!("../../fixtures/first-hour/gaps.txt");

/// The untried list. One line per step the walk does not do yet, and the item
/// that teaches it to the walk.
const UNTRIED: &str = include_str!("../../fixtures/first-hour/untried.txt");

/// The table, written into the run directory beside the two recordings.
const TABLE: &str = "first-hour-table.txt";

/// The folder under `.scratch/live` each side keeps its newest recording in.
///
/// A grid run clears `grid/` when it starts, and with no port base -- which the
/// three documented commands carry none of -- both of them clear the *same*
/// `grid/`: `grid_root()` falls back to `live_root()` when no run is registered,
/// because `ports::isolated()` is false. The second run therefore deletes the
/// first's recording, and the compare is left with one side and asks for both.
/// This folder is a sibling of `grid/` and no run clears it, so each side's
/// recording outlives the runs behind it.
///
/// Inside `live_root()` and not elsewhere on purpose: [`run_compare`] already
/// scans that root, so a kept recording is found by the scan that was already
/// there and the scan's own entry bound covers it.
///
/// Gated with [`kept_dir`], its only reader, for the reason [`side`] gives.
#[cfg(target_os = "linux")]
const KEPT: &str = "first-hour";

/// The entries one scan may visit, directories and files alike.
///
/// One grid run measured **2 079 entries** on this host, because a run holds two
/// whole region publish trees beside its logs and captures -- 1 028 under the
/// C# region's home, 1 027 under its neighbour's and 24 files in `grid/` itself
/// -- so this covers about 125 runs and is not "a few hundred". The first draft
/// carried 4 096 against a model of a run as "its region's log, its recording and
/// whatever else the harness left beside it", and refused on a tree holding
/// three: 5 484 entries under `.scratch/live` once the pin checkout is set aside.
/// Past the bound the scan refuses rather than stops early: a scan that stopped
/// would report that one side left no recording when the recording is sitting
/// under an entry it never reached.
///
/// Both of a compare's roots are `.scratch/live` on a plain invocation, because
/// `ports::run_root()` falls back to `live_root()` when no run is registered, so
/// the tree is walked twice and the figure above counts twice.
///
/// Symlinks are counted and not followed, and the pin checkout is skipped by
/// name; [`collect_within`] says which of the two the refusal came from.
///
/// The value is held by a test and not by a tree. A quarter of a million entries
/// are a quarter of a million filesystem objects, which no test should have to
/// write, so `the_production_scan_bound_is_the_one_the_limit_file_documents`
/// compares this constant to the row in its own limit file -- a change to either
/// without the other reddens -- and walks [`collect`] over a tree the size one
/// run measured. The refusal itself is witnessed at an injected bound, twice: on a
/// flat tree and on a chain of nested directories.
const SCAN_ENTRIES: usize = 262_144;

/// The route the scan's own refusal reports under, distinct from the recording's
/// so the two readouts say which of the two bounds was hit.
const SCAN_ROUTE: &str = "live compare first-hour";

/// The gaps list, parsed. A list that does not parse is a refusal, not a run
/// with no gaps: every step would then be an unlisted missing one.
fn gaps() -> Result<Vec<first_hour::Gap>, String> {
    first_hour::parse_gaps(GAPS)
}

/// The untried list, parsed, for the reason [`gaps`] gives. A list that does not
/// parse is a refusal too: every step would then be untried with no line naming
/// it, which is the same lie read the other way.
fn untried() -> Result<Vec<first_hour::Untried>, String> {
    first_hour::parse_untried(UNTRIED)
}

/// `live compare first-hour`.
///
/// The two sides are run separately -- `live run first-hour grid` and
/// `live run first-hour grid --region ferroan` -- and this command finds the
/// recording each left in the run directories, takes the newest of each side,
/// and judges the two together. It starts no region of its own: a compare that
/// brought up two grids would have to stop them again, and the run that made the
/// recording is the one whose evidence it is.
pub(crate) fn compare() -> std::process::ExitCode {
    match run_compare() {
        Ok(message) => {
            println!("{message}");
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("live: {error}");
            std::process::ExitCode::from(1)
        }
    }
}

fn run_compare() -> Result<String, String> {
    let mut found: Vec<(String, std::time::SystemTime, PathBuf)> = Vec::new();
    for root in [crate::ports::run_root(), crate::live::live_root()] {
        collect(&root, &mut found)?;
    }
    let (csharp, ferroan) = newest_of_each(found)?;
    let root = csharp
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    compare_two(&root, &csharp, &ferroan)
}

/// The newest recording of each side out of everything a scan collected, each
/// named by the region log beside it -- the name [`compare_with`] derives the
/// recording from, so the scan's own convention and the compare's are one.
///
/// Both sides have to be there. A compare with one column in it is not the
/// brief's table, and the refusal names the two runs that make the missing one
/// rather than guess at a side: which server was never run is not something the
/// recordings can say, because a recording only ever speaks for itself.
///
/// The rule is the newest of each and not the newest pair: a run of one side
/// after a run of the other leaves the two a run apart, and that is what the
/// kept folders are for -- without them the second run deletes the first's
/// recording and there is no pair left to choose from at all.
fn newest_of_each(
    found: Vec<(String, std::time::SystemTime, PathBuf)>,
) -> Result<(PathBuf, PathBuf), String> {
    let mut csharp: Option<(std::time::SystemTime, PathBuf)> = None;
    let mut ferroan: Option<(std::time::SystemTime, PathBuf)> = None;
    for (side, when, log) in found {
        let slot = if side == "csharp" {
            &mut csharp
        } else {
            &mut ferroan
        };
        if slot.as_ref().is_none_or(|(earlier, _)| when > *earlier) {
            *slot = Some((when, log));
        }
    }
    let (Some((_, csharp)), Some((_, ferroan))) = (csharp, ferroan) else {
        return Err(
            "live compare first-hour needs one recording from each side; run \
             `cargo xtask live run first-hour grid` and \
             `cargo xtask live run first-hour grid --region ferroan` first"
                .to_string(),
        );
    };
    Ok((csharp, ferroan))
}

/// Every recording under `root`, each tagged with the side its own header
/// claims. One that reads but does not *parse* is skipped too, so a broken run
/// cannot hide the good one beside it: [`run_compare`] takes the newest of what
/// is left, and a candidate that only half-parses would be selected on its date
/// and then fail the compare on the spot. Entries are visited in directory
/// order; the newest is chosen by modification time and not by this list.
fn collect(
    root: &Path,
    found: &mut Vec<(String, std::time::SystemTime, PathBuf)>,
) -> Result<(), String> {
    collect_within(root, found, SCAN_ENTRIES)
}

/// [`collect`] with the bound passed in, so a test can prove the refusal at a
/// size it can build: `SCAN_ENTRIES` is a quarter of a million entries and no
/// test should have to write them to see the branch run.
///
/// Two things are counted and never entered, and the first draft entered both.
///
/// The pin **checkout** is skipped by name, and that is the refusal the bound was
/// raised for. `live compare` searches `.scratch/live`, and `src` -- the pin
/// itself, 16 078 entries -- is inside it by the harness's own design
/// (`live::source_dir`). The scan reached
/// `src/Source/OpenSim.Services.HypergridService/obj/Release/net10.0` and stopped
/// there, naming a bound the run directories had never come close to.
///
/// A **symlink** is not entered either, and the name check would not have caught
/// it. Every one of the 524 links under one grid run on this host points into
/// that checkout's build output
/// (`src/Source/OpenSim.Server.RegionServer/bin/Release/net10.0/linux-x64/publish`),
/// 42 of them directories, so a run's publish farm is a second door back into
/// `src` from inside a run directory. A recording is a file the harness wrote
/// into a directory it made, and never one behind a link.
///
/// The walk's own stack needs no second bound: every directory pushed onto it was
/// itself an entry counted in the same pass, and the loop returns as soon as the
/// count passes `bound`, so the stack holds at most `bound` paths however deep the
/// tree is. A chain of nested directories is counted one entry per level, so it
/// refuses at the ninth entry against a bound of eight;
/// `a_chain_of_nested_directories_is_counted_and_refused_at_the_bound` holds that,
/// against a scan that pushed a directory without counting it.
fn collect_within(
    root: &Path,
    found: &mut Vec<(String, std::time::SystemTime, PathBuf)>,
    bound: usize,
) -> Result<(), String> {
    collect_under(root, found, bound, &crate::live::source_dir())
}

/// [`collect_within`] with the path the checkout is skipped at passed in, so a
/// test can put a readable recording inside that path and watch the scan count
/// the directory and not enter it.
///
/// Production has the one caller above and passes [`crate::live::source_dir`].
/// What the test below witnesses is therefore the skip and not the wiring: that
/// a directory equal to the path is counted and left alone is witnessed here,
/// and that production's path is the folder inside the root the compare walks is
/// witnessed by the assertion that [`crate::live::source_dir`] sits inside
/// [`crate::live::live_root`], without which the skip could never fire on the
/// tree the compare searches.
fn collect_under(
    root: &Path,
    found: &mut Vec<(String, std::time::SystemTime, PathBuf)>,
    bound: usize,
    source: &Path,
) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > bound {
                return Err(scan_refused(visited, bound, &dir));
            }
            let path = entry.path();
            // The entry's own type and not `path.is_dir()`, which follows a link.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if path != source {
                    stack.push(path);
                }
                continue;
            }
            // `with_extension` leaves the recording named `<region>.<RECORDING>`,
            // so the name is matched on its tail rather than on an extension.
            let named = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(&format!(".{RECORDING}")));
            if !named {
                continue;
            }
            // Read *and parsed* here, under its own cap, so a file replaced under
            // the scan costs the scan no more than the bound allows and a
            // candidate the compare would refuse never reaches the candidate list.
            // The rows are dropped again: holding every recording under the root
            // in memory is not worth the one re-read the compare does.
            let Ok(record) = record_at(&path) else {
                continue;
            };
            let when = entry
                .metadata()
                .map_err(|error| format!("could not read {}: {error}", path.display()))?
                .modified()
                .map_err(|error| format!("could not date {}: {error}", path.display()))?;
            let Some(log) = path.parent().map(|dir| dir.join("region.log")) else {
                continue;
            };
            found.push((record.side.clone(), when, log));
        }
    }
    Ok(())
}

fn scan_refused(visited: usize, bound: usize, dir: &Path) -> String {
    ferroan_diag::refuse(
        ferroan_diag::LIVE_FIRST_HOUR_SCAN_ENTRIES,
        ferroan_diag::Kind::Hard,
        bound as u64,
        visited as u64,
        SCAN_ROUTE,
    );
    format!(
        "the run directories hold more than {bound} entries; the scan stops at \
         {} rather than guess which recording is the newest",
        dir.display()
    )
}

/// One recording: its rows and the side its own header claims.
///
/// Both come from one bounded read of the file, so a compare opens a recording
/// once and the side check cannot disagree with the rows beside it.
#[derive(Debug)]
struct Recording {
    side: String,
    rows: Vec<Observed>,
}

fn record_at(path: &Path) -> Result<Recording, String> {
    Ok(read_recording(path)?.0)
}

/// One recording and the bytes it was read from, under [`first_hour::RECORD_BYTES`].
///
/// The bytes come back with it because [`preserve_under`] keeps exactly what it
/// read: a kept copy is then the same file the compare would have read, at the
/// same cap, without a second read that could land on different bytes.
fn read_recording(path: &Path) -> Result<(Recording, Vec<u8>), String> {
    let bytes = first_hour::read_recording_bytes(path)?;
    let rows = first_hour::parse_recording(&bytes)?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| format!("{} is not UTF-8: {error}", path.display()))?;
    Ok((
        Recording {
            side: first_hour::side_of(text)?.to_owned(),
            rows,
        },
        bytes,
    ))
}

/// One side of the comparison: read its recording, check the side it claims,
/// and report what the walk got.
///
/// Gated with its only caller. The single run's own report is produced by the
/// arm in `grid.rs` that sits inside the Linux live runner, so on every other
/// target nothing calls it and the dead-code lint is right to say so; the gate
/// is the fix and an `allow` would only hide that the report is Linux-only.
#[cfg(target_os = "linux")]
pub(crate) fn side(home_log: &Path, ferroan: bool) -> Result<String, String> {
    let record = record_at(&recording_of(home_log))?;
    check_sides(&record, home_log, side_of_run(ferroan), "run")?;
    Ok(summary(&record.rows))
}

/// Which side a run is, in the word the recording's own header uses.
///
/// Gated with the two that call it, for the reason [`side`] gives.
#[cfg(target_os = "linux")]
fn side_of_run(ferroan: bool) -> &'static str {
    if ferroan { "ferroan" } else { "csharp" }
}

/// Keep this run's recording under its own side's folder, so neither the run
/// behind it nor the one after it can take it.
///
/// Gated with its only caller, for the reason [`side`] gives.
#[cfg(target_os = "linux")]
pub(crate) fn preserve(home_log: &Path, ferroan: bool) -> Result<PathBuf, String> {
    preserve_under(home_log, ferroan, &crate::live::live_root())
}

/// [`preserve`] with the root the kept folders live under passed in, so a test
/// can watch one run's recording outlive the directory the next run clears
/// without writing a grid to do it.
///
/// The recording is read and side-checked here and not only at compare time,
/// because by then the run that made it is gone: a recording copied from the
/// wrong leg, or one past `bot.first-hour-record-bytes`, is refused while the
/// run can still be re-made.
///
/// Gated with [`preserve`] and with the rest of the keeping mechanism, for the
/// reason [`side`] gives. Gating the one entry point is not enough: a run keeps
/// its recording only on Linux, so on every other target the items it reaches
/// are dead as well and the lint names each of them.
#[cfg(target_os = "linux")]
fn preserve_under(home_log: &Path, ferroan: bool, live: &Path) -> Result<PathBuf, String> {
    let wanted = side_of_run(ferroan);
    let source = recording_of(home_log);
    let (record, bytes) = read_recording(&source)?;
    check_sides(&record, &source, wanted, "run")?;
    let dir = kept_dir(live, wanted);
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let path = kept_recording(live, wanted);
    std::fs::write(&path, &bytes)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    Ok(path)
}

/// The folder one side keeps its recording in, under [`KEPT`].
///
/// Gated with [`preserve_under`] and [`kept_recording`], its two callers.
#[cfg(target_os = "linux")]
fn kept_dir(live: &Path, side: &str) -> PathBuf {
    live.join(KEPT).join(side)
}

/// One side's kept recording, named the way the bot names the one it writes
/// beside a region log.
///
/// The name is not `<side>.<RECORDING>` and has to be the run's own: the scan
/// hands the compare `path.parent().join("region.log")` and the compare reads
/// [`recording_of`] of that, so a kept recording named anything else would be
/// collected here and not found again at compare time. The kept folder holds no
/// `region.log` and needs none -- nothing opens one, and the two places that
/// name it derive a path from a name rather than read a file.
///
/// Gated with [`preserve_under`], its only caller.
#[cfg(target_os = "linux")]
fn kept_recording(live: &Path, side: &str) -> PathBuf {
    kept_dir(live, side).join(recording_of(Path::new("region.log")))
}

/// Both sides: judge the two recordings against the two lists, write the table
/// into `root`, and report the failures, if any.
pub(crate) fn compare_two(root: &Path, csharp: &Path, ferroan: &Path) -> Result<String, String> {
    compare_with(root, csharp, ferroan, &lists()?)
}

/// The two expected lists, read together so a compare cannot judge the recordings
/// against one and forget the other.
struct Lists {
    gaps: Vec<first_hour::Gap>,
    untried: Vec<first_hour::Untried>,
}

fn lists() -> Result<Lists, String> {
    Ok(Lists {
        gaps: gaps()?,
        untried: untried()?,
    })
}

fn compare_with(
    root: &Path,
    csharp: &Path,
    ferroan: &Path,
    lists: &Lists,
) -> Result<String, String> {
    let left = record_at(&recording_of(csharp))?;
    let right = record_at(&recording_of(ferroan))?;
    check_sides(&left, csharp, "csharp", "compare")?;
    check_sides(&right, ferroan, "ferroan", "compare")?;

    let failures = first_hour::judge(&left.rows, &right.rows, &lists.gaps, &lists.untried);
    let table = first_hour::render_table(&left.rows, &right.rows, &lists.gaps, &lists.untried);
    let path = root.join(TABLE);
    std::fs::write(&path, &table)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;

    // What is counted here is what the judge **refuses**, and that is not the set
    // of steps the two servers read differently. `instant-message` is PASS on the
    // reference side and MISSING on Ferroan's and the gaps file names it, so the
    // two columns differ and the count does not move; `look-at-profile` is MISSING
    // on both and is counted, because a reference-side MISSING is never excused.
    // The success line therefore does not claim the two servers agree.
    //
    // The first figure counts refusals and not steps, and the line names it that
    // way: one step can be refused twice over -- absent from one recording and
    // named in `untried.txt` fails both the "recorded on one server only" rule and
    // the "untried in the list while the walk does it" rule -- and a refusal need
    // not name a step of the walk at all, since a list may name one that is not.
    // "N of 39 steps" would put the two counts side by side and so claim more than
    // the figure holds.
    if failures.is_empty() {
        return Ok(format!(
            "first-hour: {} steps, none of them refused, the table is at {}\n\
             the two sides can still read differently on a step a list names: a Ferroan \
             MISSING the gaps file excuses is a gap and not a disagreement",
            left.rows.len(),
            path.display()
        ));
    }
    let count = failures.len();
    let noun = if count == 1 { "refusal" } else { "refusals" };
    Err(format!(
        "first-hour: {count} {noun} against the walk of {} steps\n{}\nthe table is at {}",
        first_hour::STEPS.len(),
        failures.join("\n"),
        path.display()
    ))
}

/// The recording beside a region log. The name is the bot's own: it writes with
/// `with_extension`, so the two halves have to derive it the same way.
fn recording_of(home_log: &Path) -> PathBuf {
    home_log.with_extension(RECORDING)
}

/// The recording's own header has to name the side the caller is holding it for.
///
/// `by` says which of the three holders refused -- a run reporting on itself, a
/// run keeping its recording, or a compare -- because the three read the same
/// file at three different moments and a refusal that did not say which would
/// send the reader to the wrong one of them.
fn check_sides(record: &Recording, home_log: &Path, wanted: &str, by: &str) -> Result<(), String> {
    if record.side != wanted {
        return Err(format!(
            "the recording beside {} says it is the {} side and this {by} wants {wanted}",
            home_log.display(),
            record.side
        ));
    }
    Ok(())
}

/// One side's own line, so a single run reports what it recorded without having
/// a second side to compare against. Gated with the only function that calls it.
///
/// The count is of rows and not of steps walked: the walk writes a row for every
/// step of the first hour, the untried ones included, so a run that did six of
/// the thirty-nine still says thirty-nine and says how many of them it did not
/// do.
#[cfg(target_os = "linux")]
fn summary(observed: &[Observed]) -> String {
    let count =
        |verdict: first_hour::Verdict| observed.iter().filter(|row| row.verdict == verdict).count();
    format!(
        "first-hour: {} steps recorded, {} answered, {} refused, {} missing, {} untried",
        observed.len(),
        count(first_hour::Verdict::Pass),
        count(first_hour::Verdict::Fail),
        count(first_hour::Verdict::Missing),
        count(first_hour::Verdict::Untried),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    // `Path` is used only inside the Linux-gated tests below, the gate on
    // `write_recording` having taken the one ungated use -- its own signature --
    // with it.
    #[cfg(target_os = "linux")]
    use std::path::Path;

    #[cfg(target_os = "linux")]
    use super::summary;
    use super::{
        Lists, RECORDING, SCAN_ENTRIES, collect, collect_under, collect_within, compare_with, gaps,
        lists, newest_of_each, record_at, recording_of, untried,
    };
    use ferroan_bot::first_hour::{self, Observed, Verdict, recording_text};

    /// A recording written beside a region log, the way the bot writes it.
    ///
    /// Gated with the three tests that call it, which are the three that watch a
    /// recording outlive a grid directory; a grid belongs to the Linux live
    /// runner, and so does the folder a kept recording is written to.
    #[cfg(target_os = "linux")]
    fn write_recording(home_log: &Path, side: &str, rows: &[(&str, Verdict)]) {
        std::fs::write(
            recording_of(home_log),
            recording_text(side, &observed(rows)),
        )
        .expect("the recording");
    }

    /// A scratch directory this test owns and removes, named for the test so two
    /// of them cannot land on one another in a parallel run.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("q922-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    fn observed(steps: &[(&str, Verdict)]) -> Vec<Observed> {
        steps
            .iter()
            .map(|(step, verdict)| Observed {
                step: (*step).to_owned(),
                verdict: *verdict,
                note: "a note".to_owned(),
            })
            .collect()
    }

    /// Both shipped lists parse, and both are read by the same call a compare
    /// makes, so a compare cannot judge the recordings against one and forget the
    /// other.
    #[test]
    fn the_shipped_lists_parse() {
        assert!(gaps().is_ok());
        assert!(untried().is_ok());
        let Lists { gaps, untried } = lists().expect("the two lists read");
        assert!(!gaps.is_empty() || !untried.is_empty());
        for step in first_hour::STEPS {
            let in_gaps = gaps.iter().any(|gap| gap.step == step.id);
            let in_untried = untried.iter().any(|line| line.step == step.id);
            assert!(
                !(in_gaps && in_untried),
                "{} is named as both a gap and an untried step",
                step.id
            );
        }
    }

    #[test]
    fn a_recording_is_read_back_from_the_name_the_bot_writes() {
        let dir = scratch("recording");
        let log = dir.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording");
        // One read gives both the rows and the side, so the two cannot disagree
        // about which file they came from.
        let record = record_at(&recording_of(&log)).expect("the recording parses");
        assert_eq!(record.rows.len(), 1);
        assert_eq!(record.rows[0].verdict, Verdict::Pass);
        assert_eq!(record.side, "ferroan");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The bound runs inside the read and not after it, so a recording past
    /// `bot.first-hour-record-bytes` is refused while the file is still being read
    /// rather than once the whole of it is in memory. The file is four times the
    /// bound and the refusal names the bound plus one and the path, which is what
    /// the reader says and not what the parser says: the parser would refuse the
    /// file either way and so proves nothing about where the bound runs.
    #[test]
    fn a_recording_past_its_cap_is_refused_before_it_is_judged() {
        let dir = scratch("cap");
        let log = dir.join("csharp.log");
        let mut text = String::from("# side: csharp\n");
        while text.len() <= first_hour::RECORD_BYTES * 4 {
            text.push_str("walk PASS padding padding padding padding padding\n");
        }
        let path = log.with_extension(RECORDING);
        std::fs::write(&path, &text).expect("the recording");
        assert!(text.len() > first_hour::RECORD_BYTES);

        let error = record_at(&path).expect_err("it is past the cap");
        assert!(error.contains("past the"), "{error}");
        assert!(
            error.contains(&format!("{} bytes", first_hour::RECORD_BYTES + 1)),
            "the read kept one byte past the bound and not the file: {error}"
        );
        assert!(
            error.contains(&path.display().to_string()),
            "the refusal names the file the read stopped on: {error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The scan is bounded too, and it refuses rather than stops early: a scan
    /// that stopped would say one side left no recording when the recording is
    /// under an entry it never reached.
    ///
    /// The bound is passed in and not read from `SCAN_ENTRIES`, because that is a
    /// quarter of a million entries on a tree this harness writes and no test
    /// should have to build one to see the branch run.
    #[test]
    fn a_scan_past_its_entry_bound_refuses_rather_than_stops_early() {
        let dir = scratch("scan");
        // One past the bound: the bound counts the entries visited, so the
        // bound-many themselves are still inside it.
        for index in 0..9 {
            std::fs::write(dir.join(index.to_string()), b"# not a recording\n").expect("an entry");
        }
        let mut found = Vec::new();
        let error = collect_within(&dir, &mut found, 8).expect_err("the scan is past its bound");
        assert!(
            error.contains("more than 8"),
            "the refusal names neither the bound nor the count: {error}"
        );
        assert!(found.is_empty(), "nothing was collected past the bound");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The refusal above is not a walk that reads nothing. The same tree with a
    /// recording among its eight entries is inside the bound and collected, which
    /// is what makes the first test's `expect_err` a witness of the bound and not
    /// of a scan that would have refused anything at all.
    #[test]
    fn a_scan_inside_its_entry_bound_collects_the_recording_it_passes() {
        let dir = scratch("scan-inside");
        let log = dir.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording");
        for index in 0..7 {
            std::fs::write(dir.join(index.to_string()), b"# not a recording\n").expect("an entry");
        }
        let mut found = Vec::new();
        collect_within(&dir, &mut found, 8).expect("eight entries are inside a bound of eight");
        assert_eq!(
            found.len(),
            1,
            "the recording inside the bound was not collected: {found:?}"
        );
        assert_eq!(found[0].0, "ferroan");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The bound counts the directories the walk enters and not only the files it
    /// finds, so a chain of nested directories is refused one level per entry and
    /// the stack behind the walk never holds more paths than the bound allows. A
    /// scan that pushed a directory without counting it would walk the whole chain
    /// and then report that one side left no recording, which is the failure the
    /// refusal exists to avoid; the chain below carries its recording at the
    /// bottom, so a scan that stopped counting directories says "no recording"
    /// instead of refusing and this test goes red.
    #[test]
    fn a_chain_of_nested_directories_is_counted_and_refused_at_the_bound() {
        let dir = scratch("scan-chain");
        let mut deep = dir.clone();
        // Sixteen levels against a bound of eight: the chain is past the bound on
        // its own directories, with no file in any level of it.
        for level in 0..16 {
            deep = deep.join(format!("d{level}"));
        }
        std::fs::create_dir_all(&deep).expect("the chain");
        let log = deep.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording at the bottom of the chain");

        let mut found = Vec::new();
        let error = collect_within(&dir, &mut found, 8).expect_err("the chain is past its bound");
        assert!(
            error.contains("more than 8"),
            "the refusal names neither the bound nor the count: {error}"
        );
        assert!(
            found.is_empty(),
            "a scan past its bound collects nothing rather than the part it reached: {found:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The pin checkout is the one directory the scan counts and does not enter,
    /// and it is the refusal the bound was raised for: `live compare` searches
    /// `.scratch/live`, the checkout is inside that root by the harness's own
    /// design, and it measured 16 078 entries on this host.
    ///
    /// No tree any other scan test builds has a directory at
    /// [`crate::live::source_dir`], so the guard could be deleted and every one
    /// of them stay green while the production walk went back into the pin and
    /// the refusal named a path in it. The decoy below is therefore a recording
    /// that *parses*, on the other side, one level into the folder the walk is
    /// told to skip: a scan that entered it collects two and cannot be excused
    /// for failing to read it, and a scan that skips it collects the run's own.
    #[test]
    fn the_pin_checkout_is_counted_and_not_entered() {
        let dir = scratch("scan-source-skip");
        let source = dir.join("src");

        // The run's own recording, in the directory the compare looks in.
        let run = dir.join("24672-1164702");
        std::fs::create_dir_all(&run).expect("the run directory");
        let log = run.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording");

        // The decoy, inside the folder that is skipped.
        std::fs::create_dir_all(&source).expect("the checkout folder");
        let decoy = source.join("region.log");
        std::fs::write(
            decoy.with_extension(RECORDING),
            recording_text("csharp", &observed(&[("chat", Verdict::Pass)])),
        )
        .expect("the recording inside the folder that is skipped");

        let mut found = Vec::new();
        collect_under(&dir, &mut found, SCAN_ENTRIES, &source)
            .expect("the tree is far inside the bound");
        assert_eq!(
            found.len(),
            1,
            "the scan collected the checkout's recording as well as the run's: {found:?}"
        );
        assert_eq!(
            found[0].0, "ferroan",
            "what the scan collected is not the run's recording: {found:?}"
        );
        assert_eq!(
            found[0].2, log,
            "the scan handed the compare another directory's log: {found:?}"
        );

        // The skip can only fire if the folder it names is inside the root the
        // compare walks, and that is a relation between two functions which no
        // walk above can show: a checkout moved out of `live_root()` would leave
        // every assertion here green and the production guard unfired.
        let live = crate::live::live_root();
        let checkout = crate::live::source_dir();
        assert_eq!(
            checkout.parent(),
            Some(live.as_path()),
            "the checkout at {} is not inside the root at {}, so the skip above could never fire on a real run",
            checkout.display(),
            live.display()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The bound the compare's own call site runs at is `SCAN_ENTRIES`, and no
    /// test builds a tree that big to watch it fire: a quarter of a million
    /// entries measured 2.96 s to write and 262 145 inodes on this host, whose
    /// `/tmp` is a tmpfs that every other test on a machine other lanes build on
    /// shares. What a test can hold instead is the two facts that make the number
    /// safe to change -- the figure the limit file documents is the figure the
    /// scan runs at, so a change to one without the other reddens here, and the
    /// production call walks a tree the size one grid run measured without
    /// refusing and still finds the recording in it.
    #[test]
    fn the_production_scan_bound_is_the_one_the_limit_file_documents() {
        let limit = include_str!("../../docs/limits/live.first-hour-scan-entries.md");
        let row = limit
            .lines()
            .find(|line| {
                line.trim_start().starts_with('|')
                    && line.contains(ferroan_diag::LIVE_FIRST_HOUR_SCAN_ENTRIES)
            })
            .expect("the limit file holds a row for its own id");
        let documented: usize = row
            .split('|')
            .nth(2)
            .expect("the row holds a value cell")
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .expect("the value cell holds the bound");
        assert_eq!(
            documented,
            SCAN_ENTRIES,
            "the scan runs at {SCAN_ENTRIES} entries and {} documents {documented}",
            ferroan_diag::LIVE_FIRST_HOUR_SCAN_ENTRIES
        );

        let dir = scratch("scan-real-size");
        // 2 079 entries is what one grid run measured on this host, and a plain
        // compare has both of its roots at `.scratch/live`, so the tree is walked
        // twice. The recording among them is what proves the walk read the tree
        // and did not merely stay inside the bound.
        let log = dir.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording");
        for index in 1..2_079 {
            std::fs::write(dir.join(index.to_string()), b"# not a recording\n")
                .expect("an entry of a run-sized tree");
        }
        let mut found = Vec::new();
        collect(&dir, &mut found).expect("a tree one grid run leaves is inside the bound");
        assert_eq!(
            found.len(),
            1,
            "the recording in the run-sized tree was not collected: {found:?}"
        );
        assert_eq!(found[0].0, "ferroan");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A run's region home is a publish tree the harness assembles out of the pin
    /// through directory symlinks, and the scan counts one and does not enter it.
    /// Following the link walks the read-only pin checkout, which is reference
    /// material and not run output: the first draft followed it, searched
    /// `.scratch/live/src` as though it were a run directory, and then refused on
    /// a tree the compare was never sent to search.
    ///
    /// The recording behind the link lives *outside* the scanned root, so a scan
    /// that entered the link finds it and the assertion fails; a scan that read
    /// nothing would also pass, so the same root carries a recording that is
    /// really there.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_symlinked_directory_under_a_run_root_is_counted_and_not_entered() {
        let dir = scratch("scan-link");
        let outside = scratch("scan-link-outside");
        let behind = outside.join("region.log");
        std::fs::write(
            behind.with_extension(RECORDING),
            recording_text("csharp", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording behind the link");
        std::os::unix::fs::symlink(&outside, dir.join("publish")).expect("the link");
        let inside = dir.join("region.log");
        std::fs::write(
            inside.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording inside");

        let mut found = Vec::new();
        collect(&dir, &mut found).expect("the scan stays inside its bound");
        let sides: Vec<&str> = found.iter().map(|(side, _, _)| side.as_str()).collect();
        assert_eq!(
            sides,
            vec!["ferroan"],
            "the link was entered, and the pin checkout came with it: {found:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    /// A recording that reads but does not parse is skipped by the scan, so it
    /// cannot be taken as the newest of its side and then fail the compare. Both
    /// ways a file gets past the cap and the side header are covered here, and
    /// the one that survives is the one whose log the compare is handed.
    #[test]
    fn a_recording_that_reads_but_does_not_parse_is_skipped() {
        let dir = scratch("broken");
        let good = dir.join("region.log");
        let over_cap = dir.join("over-cap.log");
        let bad_verdict = dir.join("bad-verdict.log");
        std::fs::write(
            good.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the good recording");
        let mut long = String::from("# side: ferroan\nwalk PASS ");
        while long.len() <= first_hour::RECORD_BYTES {
            long.push_str("padding padding padding\n");
        }
        std::fs::write(over_cap.with_extension(RECORDING), long).expect("the long recording");
        std::fs::write(
            bad_verdict.with_extension(RECORDING),
            "# side: ferroan\nwalk SOMEHOW it answered something\n",
        )
        .expect("the broken recording");

        let mut found = Vec::new();
        collect(&dir, &mut found).expect("the scan stays inside its bound");
        assert_eq!(
            found.len(),
            1,
            "only the recording that parses is collected: {found:?}"
        );
        assert_eq!(found[0].0, "ferroan");
        assert_eq!(found[0].2, dir.join("region.log"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A walk that does `taken` and nothing else of the thirty-nine, and the two
    /// lists that say the same thing: `taken` answered, every other step recorded
    /// untried. The judge covers every step, so a recording holding one row is not
    /// a recording that passes.
    fn lists_doing(taken: &str) -> Lists {
        Lists {
            gaps: Vec::new(),
            untried: ferroan_bot::first_hour::STEPS
                .iter()
                .filter(|step| step.id != taken)
                .map(|step| ferroan_bot::first_hour::Untried {
                    step: step.id.to_owned(),
                    teaches: "Q967".to_owned(),
                    why: "the walk does not do it yet".to_owned(),
                })
                .collect(),
        }
    }

    fn all_steps_doing(taken: &str) -> Vec<Observed> {
        ferroan_bot::first_hour::STEPS
            .iter()
            .map(|step| Observed {
                step: step.id.to_owned(),
                verdict: if step.id == taken {
                    Verdict::Pass
                } else {
                    Verdict::Untried
                },
                note: "a note".to_owned(),
            })
            .collect()
    }

    /// One missing step on Ferroan and no gaps line for it is the failure the
    /// whole command exists to report, and it names the step. The table is written
    /// first, so the reader gets all thirty-nine rows beside the one refusal.
    #[test]
    fn a_compare_writes_the_table_whether_or_not_it_refuses() {
        let dir = std::env::temp_dir().join(format!("q922-compare-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let left = dir.join("csharp.log");
        let right = dir.join("ferroan.log");
        let lists = lists_doing("walk");

        std::fs::write(
            left.with_extension(RECORDING),
            recording_text("csharp", &all_steps_doing("walk")),
        )
        .expect("the csharp recording");
        std::fs::write(
            right.with_extension(RECORDING),
            recording_text("ferroan", &all_steps_doing("walk")),
        )
        .expect("the ferroan recording");

        let agreed = compare_with(&dir, &left, &right, &lists).expect("the two agree");
        assert!(agreed.contains("first-hour-table.txt"), "{agreed}");
        assert!(dir.join("first-hour-table.txt").exists());
        let table = std::fs::read_to_string(dir.join("first-hour-table.txt")).expect("the table");
        assert!(
            table.contains("walk") && table.contains("UNTRIED"),
            "the table holds both columns and both verdicts"
        );

        let mut differ = all_steps_doing("walk");
        differ[0].verdict = Verdict::Missing;
        std::fs::write(
            right.with_extension(RECORDING),
            recording_text("ferroan", &differ),
        )
        .expect("the ferroan recording");
        let error = compare_with(&dir, &left, &right, &lists).expect_err("a missing step is a gap");
        assert!(error.contains("walk"), "{error}");
        assert!(
            error.contains("refusal against the walk of"),
            "the refusal does not say what its first figure counts: {error}"
        );
        assert!(
            !error.contains("steps are refused"),
            "the line puts a refusal count beside a step count, which one step \
             refused twice over would make false: {error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The two servers reading differently is not the same as the compare refusing.
    /// A step the gaps file names is PASS on the reference side and MISSING on
    /// Ferroan's, which is the shape `instant-message` has today: the two columns
    /// of the table differ and the count does not move, so the compare succeeds and
    /// its line must not claim the two servers agree.
    #[test]
    fn a_listed_ferroan_missing_reads_differently_without_the_compare_refusing() {
        let dir = std::env::temp_dir().join(format!("q922-listed-differ-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let left = dir.join("csharp.log");
        let right = dir.join("ferroan.log");
        let mut lists = lists_doing("walk");
        lists.gaps.push(ferroan_bot::first_hour::Gap {
            step: "walk".to_owned(),
            closes: "Q922".to_owned(),
            why: "the door does not exist yet".to_owned(),
        });

        std::fs::write(
            left.with_extension(RECORDING),
            recording_text("csharp", &all_steps_doing("walk")),
        )
        .expect("the csharp recording");
        let mut ferroan = all_steps_doing("walk");
        ferroan
            .iter_mut()
            .find(|row| row.step == "walk")
            .expect("the walk row")
            .verdict = Verdict::Missing;
        std::fs::write(
            right.with_extension(RECORDING),
            recording_text("ferroan", &ferroan),
        )
        .expect("the ferroan recording");

        let ok = compare_with(&dir, &left, &right, &lists)
            .expect("a listed Ferroan missing is a gap and not a refusal");
        assert!(
            ok.contains("none of them refused"),
            "the success line does not say what is counted: {ok}"
        );
        assert!(
            !ok.contains("both servers agree"),
            "the two sides read differently here, so the line must not claim agreement: {ok}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A recording that holds one row covers one step of thirty-nine, and the
    /// compare says so rather than reporting an agreement on the steps neither
    /// run reached.
    #[test]
    fn a_recording_that_holds_one_row_fails_the_compare() {
        let dir = std::env::temp_dir().join(format!("q922-partial-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let left = dir.join("csharp.log");
        let right = dir.join("ferroan.log");
        std::fs::write(
            left.with_extension(RECORDING),
            recording_text("csharp", &all_steps_doing("walk")),
        )
        .expect("the csharp recording");
        std::fs::write(
            right.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the ferroan recording");

        let error = compare_with(&dir, &left, &right, &lists_doing("walk"))
            .expect_err("a one-row recording covers one step");
        assert!(error.contains("fly"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_side_that_claims_the_other_side_is_refused() {
        let dir = std::env::temp_dir().join(format!("q922-side-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let log = dir.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("csharp", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording");
        assert!(super::side(&log, true).is_err());
        assert!(super::side(&log, false).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The newest recording of each side, and the refusal when one is missing.
    ///
    /// The selection moved out of `run_compare` so it can be witnessed without a
    /// scan and a grid. What it decides is which run of a side a compare holds,
    /// and that is the rule the kept folders feed.
    #[test]
    fn newest_of_each_takes_the_newest_run_of_each_side_and_refuses_a_missing_one() {
        let at = |seconds: u64| {
            std::time::SystemTime::UNIX_EPOCH
                .checked_add(std::time::Duration::from_secs(seconds))
                .expect("a time inside the epoch's range")
        };
        let found = vec![
            (
                "csharp".to_owned(),
                at(1),
                PathBuf::from("/old/csharp/region.log"),
            ),
            (
                "csharp".to_owned(),
                at(9),
                PathBuf::from("/new/csharp/region.log"),
            ),
            (
                "ferroan".to_owned(),
                at(5),
                PathBuf::from("/new/ferroan/region.log"),
            ),
        ];
        let (csharp, ferroan) = newest_of_each(found).expect("both sides are there");
        assert_eq!(csharp, PathBuf::from("/new/csharp/region.log"));
        assert_eq!(ferroan, PathBuf::from("/new/ferroan/region.log"));

        let error = newest_of_each(vec![(
            "ferroan".to_owned(),
            at(5),
            PathBuf::from("/new/ferroan/region.log"),
        )])
        .expect_err("one side only");
        assert!(
            error.contains("needs one recording from each side"),
            "{error}"
        );
        assert!(
            error.contains("live run first-hour grid --region ferroan"),
            "the refusal does not name the run that makes the missing side: {error}"
        );
    }

    /// FIX 1 witnessed without a grid: one run keeps its recording, the next run
    /// deletes the directory it was written in, and the compare still finds one
    /// recording per side under the name it reads back.
    ///
    /// The two runs share one `grid/` because neither carries a port base, which
    /// is what the three documented commands do: `grid_root()` then falls back to
    /// `live_root()`, and the second run's clearing takes the first's recording
    /// with it. Writing both runs into one directory and clearing it between them
    /// is the whole of the defect, and the kept folder is the whole of the fix.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_kept_recording_outlives_the_grid_directory_the_next_run_clears() {
        let dir = scratch("kept");
        let live = dir.join("live");
        let grid = live.join("grid");
        let home = grid.join("home");

        // The first run: a C# region writes its recording beside its own log.
        std::fs::create_dir_all(&home).expect("the first run's grid directory");
        let first_log = home.join("region.log");
        write_recording(&first_log, "csharp", &[("walk", Verdict::Pass)]);
        let kept = super::preserve_under(&first_log, false, &live).expect("the recording is kept");
        assert_eq!(
            kept,
            live.join("first-hour")
                .join("csharp")
                .join("region.first-hour.txt"),
            "the kept recording is not where the scan looks for it"
        );

        // The second run clears `grid/` before it writes anything, then keeps its
        // own recording the same way.
        std::fs::remove_dir_all(&grid).expect("the grid directory");
        assert!(
            !first_log.exists(),
            "the run deleted the directory the first recording was written in"
        );
        std::fs::create_dir_all(&home).expect("the second run's grid directory");
        let second_log = home.join("region.log");
        write_recording(
            &second_log,
            "ferroan",
            &[("walk", Verdict::Pass), ("chat", Verdict::Pass)],
        );
        super::preserve_under(&second_log, true, &live).expect("the second recording is kept");
        std::fs::remove_dir_all(&grid).expect("the second run's grid directory");

        // What is left is the two kept recordings and nothing else, found by the
        // scan that was already there and told to look nowhere new.
        let mut found = Vec::new();
        collect_within(&live, &mut found, SCAN_ENTRIES).expect("the scan reaches the kept folder");
        assert_eq!(
            found.len(),
            2,
            "one recording per side and nothing else: {found:?}"
        );
        let (csharp, ferroan) = newest_of_each(found).expect("both sides are there");

        // The names round-trip. The scan hands the compare a log path, the
        // compare derives the recording from it, and what it derives is the file
        // on disk: a kept recording named anything else would be collected here
        // and not found again at compare time.
        assert_eq!(csharp, kept.parent().expect("a folder").join("region.log"));
        assert_eq!(recording_of(&csharp), kept);
        assert_eq!(
            record_at(&recording_of(&csharp))
                .expect("the kept recording reads")
                .rows
                .len(),
            1
        );
        assert_eq!(
            record_at(&recording_of(&ferroan))
                .expect("the kept recording reads")
                .rows
                .len(),
            2
        );

        // And the table lands in the kept folder, which outlives both runs.
        let root = csharp
            .parent()
            .and_then(Path::parent)
            .expect("a root for the table");
        assert_eq!(root, live.join("first-hour"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A recording copied from the wrong leg is refused where it is kept and not
    /// at compare time, when the run that could re-make it is long gone. The
    /// side is checked before the folder is made, so a refusal leaves nothing
    /// behind for the next compare to find.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_recording_from_the_wrong_side_is_refused_before_it_is_kept() {
        let dir = scratch("kept-wrong-side");
        let live = dir.join("live");
        let log = dir.join("grid").join("home").join("region.log");
        std::fs::create_dir_all(log.parent().expect("a directory")).expect("the run directory");
        write_recording(&log, "ferroan", &[("walk", Verdict::Pass)]);

        let error = super::preserve_under(&log, false, &live).expect_err("this run is the C# side");
        assert!(error.contains("says it is the ferroan side"), "{error}");
        assert!(
            error.contains("this run wants csharp"),
            "the refusal does not say which of the three holders it came from: {error}"
        );
        assert!(
            !live.join("first-hour").join("csharp").exists(),
            "a refused recording was kept anyway"
        );
        assert!(
            !live.join("first-hour").join("ferroan").exists(),
            "a refused recording left the other side's folder behind"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A second run replaces the recording it keeps rather than adding to it, so
    /// the kept folder holds one recording per side however many runs came before
    /// it and the newest-of-each rule has nothing stale to choose between.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_second_run_replaces_the_recording_it_keeps_and_does_not_add_to_it() {
        let dir = scratch("kept-again");
        let live = dir.join("live");
        let log = dir.join("grid").join("home").join("region.log");
        std::fs::create_dir_all(log.parent().expect("a directory")).expect("the run directory");

        write_recording(&log, "csharp", &[("walk", Verdict::Pass)]);
        let first = super::preserve_under(&log, false, &live).expect("the first run is kept");
        write_recording(
            &log,
            "csharp",
            &[("walk", Verdict::Pass), ("chat", Verdict::Pass)],
        );
        let second = super::preserve_under(&log, false, &live).expect("the second run is kept");
        assert_eq!(first, second);

        let mut found = Vec::new();
        collect_within(&live, &mut found, SCAN_ENTRIES).expect("the scan");
        assert_eq!(
            found.len(),
            1,
            "the kept folder holds one recording per side: {found:?}"
        );
        let rows = record_at(&recording_of(&found[0].2))
            .expect("the kept recording reads")
            .rows;
        assert_eq!(
            rows.len(),
            2,
            "what is kept is the newest run and not the first"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The count is of rows recorded and of the four verdicts, not of steps the
    /// walk did: a run that walked six of the thirty-nine still says thirty-nine,
    /// and says how many of the rest it left to the items that teach them.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_summary_counts_the_four_verdicts() {
        let line = summary(&observed(&[
            ("walk", Verdict::Pass),
            ("chat", Verdict::Fail),
            ("sit", Verdict::Missing),
            ("fly", Verdict::Untried),
            ("hover", Verdict::Untried),
        ]));
        assert!(line.contains("5 steps recorded"), "{line}");
        assert!(line.contains("1 answered"), "{line}");
        assert!(line.contains("1 refused"), "{line}");
        assert!(line.contains("1 missing"), "{line}");
        assert!(line.contains("2 untried"), "{line}");
    }
}
