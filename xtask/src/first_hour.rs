// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q922: judge the two first-hour recordings against the expected-gap list.
//!
//! Each side runs alone and writes its own recording beside its region's log;
//! this arm reads that recording back, checks it is the side it says it is, and
//! reports what the walk got. `live compare first-hour` runs both sides in turn
//! and judges the two recordings together, which is the only place the brief's
//! one table with both servers side by side can be written: a step is a gap
//! only when the reference region answers it and Ferroan does not.
//!
//! The gap list is read from the repository, not from a run directory, so a run
//! cannot edit its own expectations. The list can only shrink: a step it names
//! that begins to pass on the Ferroan side fails the compare.

use std::path::{Path, PathBuf};

use ferroan_bot::first_hour::{self, Observed};

/// Where a run's recording is written, beside the region's own log. The bot
/// writes it with `region_log.with_extension(RECORDING)`; this arm reads it back
/// the same way, and the two halves have to name the same string.
const RECORDING: &str = first_hour::RECORD_NAME;

/// The expected-gap list. One line per step whose door does not exist yet, and
/// the item that closes it.
const GAPS: &str = include_str!("../../fixtures/first-hour/gaps.txt");

/// The table, written into the run directory beside the two recordings.
const TABLE: &str = "first-hour-table.txt";

/// The gaps list, parsed. A list that does not parse is a refusal, not a run
/// with no gaps: every step would then be an unlisted missing one.
fn gaps() -> Result<Vec<first_hour::Gap>, String> {
    first_hour::parse_gaps(GAPS)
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
    let root = csharp
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    compare_two(&root, &csharp, &ferroan)
}

/// Every recording under `root`, newest first, each tagged with the side its own
/// header claims. A recording that does not parse is skipped: one broken run
/// must not hide the good one beside it.
fn collect(
    root: &Path,
    found: &mut Vec<(String, std::time::SystemTime, PathBuf)>,
) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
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
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(side) = first_hour::side_of(&text) else {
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
            found.push((side.to_string(), when, log));
        }
    }
    Ok(())
}

/// One side of the comparison: read its recording, check the side it claims,
/// and report what the walk got.
pub(crate) fn side(home_log: &Path, ferroan: bool) -> Result<String, String> {
    let observed = read(home_log)?;
    let claimed = first_hour::side_of(&text_of(home_log)?)?;
    let wanted = if ferroan { "ferroan" } else { "csharp" };
    if claimed != wanted {
        return Err(format!(
            "the recording beside {} says it is the {claimed} side and this run is {wanted}",
            home_log.display()
        ));
    }
    Ok(summary(&observed))
}

/// Both sides: judge the two recordings against the gap list, write the table
/// into `root`, and report the failures, if any.
pub(crate) fn compare_two(root: &Path, csharp: &Path, ferroan: &Path) -> Result<String, String> {
    compare_with(root, csharp, ferroan, &gaps()?)
}

fn compare_with(
    root: &Path,
    csharp: &Path,
    ferroan: &Path,
    gaps: &[first_hour::Gap],
) -> Result<String, String> {
    let left = read(csharp)?;
    let right = read(ferroan)?;
    check_sides(csharp, "csharp")?;
    check_sides(ferroan, "ferroan")?;

    let failures = first_hour::judge(&left, &right, gaps);
    let table = first_hour::render_table(&left, &right, gaps);
    let path = root.join(TABLE);
    std::fs::write(&path, &table)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;

    if failures.is_empty() {
        return Ok(format!(
            "first-hour: {} steps, both servers agree, the table is at {}",
            left.len(),
            path.display()
        ));
    }
    Err(format!(
        "first-hour: {} of {} steps differ\n{}\nthe table is at {}",
        failures.len(),
        first_hour::STEPS.len(),
        failures.join("\n"),
        path.display()
    ))
}

/// The recording beside a region log, parsed and bounded.
fn read(home_log: &Path) -> Result<Vec<Observed>, String> {
    let bytes = std::fs::read(recording_of(home_log))
        .map_err(|error| format!("could not read the first-hour recording: {error}"))?;
    first_hour::parse_recording(&bytes)
}

fn recording_of(home_log: &Path) -> PathBuf {
    home_log.with_extension(RECORDING)
}

fn text_of(home_log: &Path) -> Result<String, String> {
    std::fs::read_to_string(recording_of(home_log))
        .map_err(|error| format!("could not read the first-hour recording: {error}"))
}

fn check_sides(home_log: &Path, wanted: &str) -> Result<(), String> {
    let claimed = first_hour::side_of(&text_of(home_log)?)?;
    if claimed != wanted {
        return Err(format!(
            "the recording beside {} says it is the {claimed} side and this compare wants {wanted}",
            home_log.display()
        ));
    }
    Ok(())
}

/// One side's own line, so a single run reports what it walked without having a
/// second side to compare against.
fn summary(observed: &[Observed]) -> String {
    let count =
        |verdict: first_hour::Verdict| observed.iter().filter(|row| row.verdict == verdict).count();
    format!(
        "first-hour: {} steps walked, {} answered, {} refused, {} missing",
        observed.len(),
        count(first_hour::Verdict::Pass),
        count(first_hour::Verdict::Fail),
        count(first_hour::Verdict::Missing),
    )
}

#[cfg(test)]
mod tests {
    use super::{RECORDING, compare_with, gaps, read, summary};
    use ferroan_bot::first_hour::{Observed, Verdict, recording_text};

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

    #[test]
    fn the_shipped_gap_list_parses() {
        assert!(gaps().is_ok());
    }

    #[test]
    fn a_recording_is_read_back_from_the_name_the_bot_writes() {
        let dir = std::env::temp_dir().join(format!("q922-recording-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let log = dir.join("region.log");
        std::fs::write(
            log.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Pass)])),
        )
        .expect("the recording");
        let read_back = read(&log).expect("the recording parses");
        assert_eq!(read_back.len(), 1);
        assert_eq!(read_back[0].verdict, Verdict::Pass);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every step but `walk`, so a test that records only `walk` leaves the
    /// rest of the first hour excused.
    fn list_everything_but(taken: &str) -> Vec<ferroan_bot::first_hour::Gap> {
        ferroan_bot::first_hour::STEPS
            .iter()
            .filter(|step| step.id != taken)
            .map(|step| ferroan_bot::first_hour::Gap {
                step: step.id.to_owned(),
                closes: "Q922 part 2".to_owned(),
                why: "not bounded yet".to_owned(),
            })
            .collect()
    }

    #[test]
    fn a_compare_that_agrees_writes_the_table_and_a_compare_that_differs_says_which() {
        let dir = std::env::temp_dir().join(format!("q922-compare-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let left = dir.join("csharp.log");
        let right = dir.join("ferroan.log");
        let walk_only = observed(&[("walk", Verdict::Pass)]);

        std::fs::write(
            left.with_extension(RECORDING),
            recording_text("csharp", &walk_only),
        )
        .expect("the csharp recording");
        std::fs::write(
            right.with_extension(RECORDING),
            recording_text("ferroan", &walk_only),
        )
        .expect("the ferroan recording");

        let agreed =
            compare_with(&dir, &left, &right, &list_everything_but("walk")).expect("the two agree");
        assert!(agreed.contains("first-hour-table.txt"), "{agreed}");
        assert!(dir.join("first-hour-table.txt").exists());

        std::fs::write(
            right.with_extension(RECORDING),
            recording_text("ferroan", &observed(&[("walk", Verdict::Missing)])),
        )
        .expect("the ferroan recording");
        let error = compare_with(&dir, &left, &right, &list_everything_but("walk"))
            .expect_err("a missing step is a gap");
        assert!(error.contains("walk"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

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

    #[test]
    fn the_summary_counts_the_three_verdicts() {
        let line = summary(&observed(&[
            ("walk", Verdict::Pass),
            ("chat", Verdict::Fail),
            ("sit", Verdict::Missing),
        ]));
        assert!(line.contains("3 steps walked"), "{line}");
        assert!(line.contains("1 answered"), "{line}");
        assert!(line.contains("1 refused"), "{line}");
        assert!(line.contains("1 missing"), "{line}");
    }
}
