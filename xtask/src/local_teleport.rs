// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q893, row P4.G14.1c1: where the two servers' recordings of the scripted local
//! teleport are kept, and the command that puts them side by side.
//!
//! `live run script-teleport-narrow grid` and its `--region ferroan` twin each
//! write one recording beside their own region log, and this module's run arm
//! keeps each under its own folder before the directory behind it can be cleared.
//! `live compare <case>` then reads the two kept files and reports the verdict,
//! which lives in [`ferroan_bot::local_teleport::compare`] and is a function of
//! the pair and not of the order the pair is given in.
//!
//! # No scan
//!
//! [`crate::first_hour`] scans two roots for recordings and takes the newest of
//! each side, because Q922's kept folder is named by side alone and a second case
//! would collide with the first. This one does not scan. Each case keeps its own
//! folder -- `<live>/local-teleport/<case>/<side>/region.local-teleport` -- so the
//! two paths a compare needs are derived and not found, and a compare that cannot
//! open one of them says which run makes it rather than reporting that a scan
//! turned up one side.
//!
//! The kept folder is a sibling of `grid/` inside [`crate::live::live_root`], and
//! no run clears it, so each side's recording outlives the runs behind it.

use std::path::{Path, PathBuf};

use ferroan_bot::local_teleport::{Leg, Recording};

/// The two scenario names this row's compare serves, and the two it refuses
/// anything else with.
///
/// Held here and tied to the registration table by `the_two_cases_are_registered_rows`,
/// so a scenario renamed in `ferroan_bot::register` reddens a test here and not a
/// compare on the grid.
pub(crate) const CASES: [&str; 2] = [NARROW, REFUSE];

/// The case whose seed leaves one free parcel beside the one that refuses.
const NARROW: &str = "script-teleport-narrow";

/// The case whose seed bans the account on every parcel of the region.
///
/// The pinned region cannot record this one, and the reason is the pin's own
/// structure rather than a defect in the run. `Scene.CheckLandPositionAccess`
/// puts the same `Scene.TestLandRestrictions` over the spawn position before the
/// avatar is in the region at all (`Scene.cs` 6655-6660 at Pin10), and with no
/// parcel free `Scene.GetNearestAllowedParcel` (`Scene.cs` 6211-6248) scans every
/// parcel without bound and returns null, so the login is refused and the script
/// door never fires. The answer this case was for -- `TestLandRestrictions`'s own
/// `Cannot regioncross into banned parcel.` at `Scene.cs` 4630 -- is unreachable on
/// the pin for any account the harness carries, and reachable there only for one
/// `CheckLandPositionAccess` lets past it: a god, or an estate manager, since
/// `TestLandRestrictions` checks god and not estate.
///
/// So the case runs on one region and its compare has no pair. That is reported
/// rather than worked around, because the run uncovered a divergence of its own:
/// the pinned region refuses the login and Ferroan admits it, which is a difference
/// at the login and not at the door, and the Ferroan run then gives exactly the
/// refusal the pin's `ScenePresence.LocalTeleport` predicts -- no packet, the
/// avatar unmoved, the script's answer heard.
const REFUSE: &str = "script-teleport-refuse";

/// The folder the kept recordings live under, a sibling of `grid/` and inside
/// [`crate::live::live_root`]. Each case takes a folder of its own beneath it, so
/// `narrow` and `refuse` cannot take each other's.
const KEPT: &str = "local-teleport";

/// What a compare produced: the report, and whether the two sides agreed.
///
/// Held as a pair and not as a `Result` because a parting pair is a report and not
/// a failure to produce one. The reader needs the figures, so they go to stdout
/// either way and the exit code carries the verdict.
#[derive(Debug)]
struct Report {
    text: String,
    agreed: bool,
}

/// `live compare <case>`.
///
/// The two sides are run separately -- `live run <case> grid` and
/// `live run <case> grid --region ferroan` -- and this command reads the recording
/// each left in its kept folder and judges the two together. It starts no region
/// of its own: a compare that brought up two grids would have to stop them again,
/// and the run that made the recording is the one whose evidence it is.
pub(crate) fn compare(case: &str) -> std::process::ExitCode {
    match run_compare(&crate::live::live_root(), case) {
        Ok(report) => {
            println!("{}", report.text);
            if report.agreed {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::from(1)
            }
        }
        Err(error) => {
            eprintln!("live: {error}");
            std::process::ExitCode::from(1)
        }
    }
}

/// The compare's body, with the root the kept folders live under passed in so a
/// test can watch one case's pair meet without writing a grid to do it.
fn run_compare(live: &Path, case: &str) -> Result<Report, String> {
    require_case(case)?;
    let csharp = read(live, case, "csharp")?;
    let ferroan = read(live, case, "ferroan")?;
    let verdict = ferroan_bot::local_teleport::compare(&csharp, &ferroan);
    let agreed = verdict == ferroan_bot::local_teleport::Verdict::Agree;
    let mut text = format!("live compare {case}:\n{verdict}\n");
    text.push_str(&table(&csharp));
    text.push('\n');
    text.push_str(&table(&ferroan));
    // Printed on an agreeing verdict too, so that `agree` is never read as `every
    // field agrees`. The figures left out of the verdict are named here rather than
    // left to be found in the comparison's source, and more than one is named
    // because a refusal records the arrival on every leg it asked from.
    text.push_str(&format!(
        "  the {} leg's before is the login arrival and not a figure the door produced, and so \
         is any later leg's before when the leg before it sent no packet; the verdict does not \
         turn on those and row P3.15k owns them; both sides recorded them above\n",
        ferroan_bot::local_teleport::LEGS[ferroan_bot::local_teleport::ARRIVAL_LEG]
    ));
    Ok(Report { text, agreed })
}

/// One side's kept recording, read and parsed through the bot's own bounded
/// reader, and side-checked against the case and the side the compare asked for.
///
/// A side that is not there names the run that makes it, because which server was
/// never run is not something a recording can say.
fn read(live: &Path, case: &str, side: &str) -> Result<Recording, String> {
    let path = kept_recording(live, case, side);
    if !path.try_exists().unwrap_or(false) {
        // The pinned region never writes this one, so naming the run that would
        // make it would send the reader to a command that cannot succeed. [`REFUSE`]
        // holds the pin's structure behind it.
        if case == REFUSE && side == "csharp" {
            return Err(format!(
                "live compare {case} has no C# side: the pinned region refuses the login of an \
                 account banned on every parcel, before the script door can fire, so \
                 `cargo xtask live run {case} grid` records nothing and the pair cannot be made. \
                 A run judges nothing on its own, so the Ferroan side is a report and not a \
                 verdict: run `cargo xtask live run {case} grid --region ferroan` and read it at {}",
                kept_recording(live, case, "ferroan").display()
            ));
        }
        return Err(format!(
            "live compare {case} needs the {side} recording at {}, which is not there: run \
             `cargo xtask live run {case} grid{}` first",
            path.display(),
            if side == "ferroan" {
                " --region ferroan"
            } else {
                ""
            }
        ));
    }
    let record = read_source(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    check_sides(&record, &path, case, side, "compare")?;
    Ok(record)
}

/// The case has to be one of this row's two and nothing else. A compare of a name
/// that is not a scenario would otherwise report that both sides are missing and
/// leave the reader looking for a run they were never told to make.
fn require_case(case: &str) -> Result<(), String> {
    if !CASES.contains(&case) {
        return Err(format!(
            "live compare {case} is not one of this row's two cases: {CASES:?}"
        ));
    }
    Ok(())
}

/// The recording beside a region log, named the way the bot names the one it
/// writes. One derivation, and [`kept_recording`] reuses it so the kept file and
/// the run's own file carry the same name.
fn recording_of(home_log: &Path) -> PathBuf {
    home_log.with_extension(ferroan_bot::local_teleport::RECORD_NAME)
}

/// One case and one side's kept folder.
fn kept_dir(live: &Path, case: &str, side: &str) -> PathBuf {
    live.join(KEPT).join(case).join(side)
}

/// One case and one side's kept recording.
fn kept_recording(live: &Path, case: &str, side: &str) -> PathBuf {
    kept_dir(live, case, side).join(recording_of(Path::new("region.log")))
}

/// Which side a run is, in the word the recording's own header uses.
///
/// Gated with [`side`] and [`preserve`], its two callers. The single run's own
/// report is produced by the arm in `grid.rs`, which sits inside the Linux live
/// runner, so on every other target nothing calls them and the dead-code lint is
/// right to say so.
#[cfg(target_os = "linux")]
fn side_of_run(ferroan: bool) -> &'static str {
    if ferroan { "ferroan" } else { "csharp" }
}

/// What this run's own region did, read back off the recording it wrote and
/// side-checked against the run that is reporting.
///
/// A run reports and judges nothing: one column of a two-column comparison is not
/// a comparison, and the verdict on the pair belongs to `live compare <case>`.
/// What this says is the four fields per leg and nothing more.
///
/// Gated with its only caller, for the reason [`side_of_run`] gives.
#[cfg(target_os = "linux")]
pub(crate) fn side(home_log: &Path, ferroan: bool, case: &str) -> Result<String, String> {
    let wanted = side_of_run(ferroan);
    let source = recording_of(home_log);
    let record = read_source(&source)?;
    check_sides(&record, &source, case, wanted, "run")?;
    Ok(format!(
        "{case}: the {wanted} region recorded {} leg(s)\n{}",
        record.legs.len(),
        table(&record)
    ))
}

/// Keep this run's recording under its own case and side, so neither the run
/// behind it nor the one after it can take it.
///
/// Gated with its only caller, for the reason [`side_of_run`] gives.
#[cfg(target_os = "linux")]
pub(crate) fn preserve(home_log: &Path, ferroan: bool, case: &str) -> Result<PathBuf, String> {
    preserve_under(home_log, ferroan, case, &crate::live::live_root())
}

/// [`preserve`] with the root the kept folders live under passed in, so a test can
/// watch one run's recording outlive the directory the next run clears.
///
/// The recording is read and side-checked here and not only at compare time,
/// because by then the run that made it is gone: a recording copied from the wrong
/// leg, or one past `bot.local-teleport-record-bytes`, is refused while the run can
/// still be re-made.
///
/// Gated with [`preserve`], its only caller.
#[cfg(target_os = "linux")]
fn preserve_under(
    home_log: &Path,
    ferroan: bool,
    case: &str,
    live: &Path,
) -> Result<PathBuf, String> {
    let wanted = side_of_run(ferroan);
    let source = recording_of(home_log);
    let (record, bytes) = read_source_bytes(&source)?;
    check_sides(&record, &source, case, wanted, "run")?;
    let dir = kept_dir(live, case, wanted);
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let path = kept_recording(live, case, wanted);
    std::fs::write(&path, &bytes)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    Ok(path)
}

/// Read one recording through the bot's bounded reader and parse it.
fn read_source(source: &Path) -> Result<Recording, String> {
    ferroan_bot::local_teleport::read_recording(source)
        .map_err(|error| format!("{} is not a usable recording: {error}", source.display()))
}

/// The same read with the file's own bytes kept, so [`preserve_under`] writes what
/// the run made and not a re-rendering of it.
///
/// Gated with [`preserve_under`], its only caller.
#[cfg(target_os = "linux")]
fn read_source_bytes(source: &Path) -> Result<(Recording, Vec<u8>), String> {
    let bytes = ferroan_bot::local_teleport::read_recording_bytes(source)
        .map_err(|error| format!("{} could not be read: {error}", source.display()))?;
    let record = ferroan_bot::local_teleport::parse(&bytes).map_err(|error| {
        format!(
            "{} does not parse as a recording: {error}",
            source.display()
        )
    })?;
    Ok((record, bytes))
}

/// A recording has to be the one this report is about: the same case, and the side
/// the report names. A recording copied from the wrong leg, or kept from a run of
/// the other case, is refused where it is read rather than compared at the wrong
/// name and reported as one side's answer.
fn check_sides(
    record: &Recording,
    source: &Path,
    case: &str,
    wanted: &str,
    by: &str,
) -> Result<(), String> {
    if record.case != case {
        return Err(format!(
            "{} is a recording of {}, and the {by} is {case}",
            source.display(),
            record.case
        ));
    }
    if record.side != wanted {
        return Err(format!(
            "{} claims the side {}, and the {by} is the {} side",
            source.display(),
            record.side,
            wanted
        ));
    }
    Ok(())
}

/// One recording as the four fields per leg, the shape both the run's report and
/// the compare's evidence carry.
///
/// A leg the region refused reads `- - -` and `none`, and the two lines together
/// are the evidence: the answer says the call ran and the absence of a packet says
/// what the region made of it.
fn table(record: &Recording) -> String {
    let mut text = format!(
        "  side {} region {} object {} set at {}\n",
        record.side,
        record.region,
        record.object,
        ferroan_bot::local_teleport::point(record.position)
    );
    for leg in &record.legs {
        text.push_str(&format!("  {} {}\n", leg.name, line(leg)));
    }
    text
}

/// One leg's four fields: before, after, packet, answer.
fn line(leg: &Leg) -> String {
    format!(
        "before {} after {} packet {} answer {}",
        ferroan_bot::local_teleport::point(leg.before),
        leg.after
            .map_or_else(|| "- - -".to_string(), ferroan_bot::local_teleport::point),
        if leg.packet { "sent" } else { "none" },
        leg.answer.clone().unwrap_or_else(|| "-".to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_bot::local_teleport::RECORD_NAME;

    const ANSWER_WARM: &str = "ferroan local-teleport asked warm 150 128 30 2";
    const ANSWER_TEST: &str = "ferroan local-teleport asked test 40 128 30 2";

    fn leg(name: &'static str, after: Option<[f32; 3]>, answer: Option<&str>) -> Leg {
        Leg {
            name,
            before: [128.0, 128.0, 30.0],
            after,
            packet: after.is_some(),
            answer: answer.map(str::to_owned),
        }
    }

    fn recording(case: &str, side: &str, narrowed: [f32; 3]) -> Recording {
        Recording {
            case: case.to_string(),
            side: side.to_string(),
            region: "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01".to_string(),
            object: "89300001-0000-4000-8000-000000000001".to_string(),
            position: [140.0, 128.0, 26.5],
            legs: vec![
                leg("warm", Some([150.0, 128.0, 30.0]), Some(ANSWER_WARM)),
                leg("test", Some(narrowed), Some(ANSWER_TEST)),
            ],
        }
    }

    /// The two cases are registered rows carrying this row's bot and one of its
    /// two ban seeds, and they carry different ones. A scenario renamed in
    /// `ferroan_bot::register`, or a row whose seed changed, reddens here and not
    /// in a compare on the grid.
    #[test]
    fn the_two_cases_are_registered_rows() {
        for case in CASES {
            let row = ferroan_bot::register::get(case)
                .unwrap_or_else(|| panic!("{case} is not a registered scenario"));
            assert_eq!(row.bot, ferroan_bot::register::Bot::LocalTeleport);
            assert!(
                matches!(
                    row.seed,
                    Some(ferroan_bot::register::Seed::BanNeighbour)
                        | Some(ferroan_bot::register::Seed::BanAll)
                ),
                "{case} carries no ban seed"
            );
        }
        let narrow = ferroan_bot::register::get(CASES[0]).unwrap();
        let refuse = ferroan_bot::register::get(CASES[1]).unwrap();
        assert_ne!(
            narrow.seed, refuse.seed,
            "the two cases are the same land rule, so the pair compares nothing"
        );
        // The compare's message for the second case and the registration's refusal
        // of it are one fact told twice, in two crates, so they are tied here.
        assert!(
            matches!(narrow.ferroan, ferroan_bot::register::Ferroan::Allow(_)),
            "the case with a free parcel runs on both regions"
        );
        assert!(
            matches!(
                refuse.ferroan,
                ferroan_bot::register::Ferroan::Require(_, _)
            ),
            "the case with no free parcel runs on the Ferroan region alone"
        );
    }

    /// A case that is not one of the two is refused by name, and not reported as a
    /// missing recording. The refusal happens before any read, so the root does not
    /// have to exist for a compare of a wrong name to say so.
    #[test]
    fn a_case_that_is_not_this_row_is_refused() {
        let error = require_case("script-teleport").expect_err("a third name is not a case");
        assert!(error.contains("script-teleport-narrow"), "{error}");
        assert!(require_case(CASES[0]).is_ok());
        assert!(require_case(CASES[1]).is_ok());
        let error = run_compare(Path::new("/nonexistent"), "script-teleport")
            .expect_err("refused before any read");
        assert!(
            error.contains("is not one of this row's two cases"),
            "{error}"
        );
        // The same root with a real case reads as a missing side, which is a
        // different message and names a different run.
        let error =
            run_compare(Path::new("/nonexistent"), CASES[0]).expect_err("one side is not a pair");
        assert!(error.contains("needs the csharp recording"), "{error}");
    }

    /// The kept paths are derived and not found: one folder per case and one per
    /// side beneath it, and the file inside carries the run's own name. A compare
    /// that had to scan would report a side as missing when it was merely not the
    /// newest.
    #[test]
    fn the_kept_paths_are_derived_and_not_found() {
        let live = Path::new("/tmp/q893-live");
        assert_eq!(
            kept_recording(live, CASES[0], "ferroan"),
            PathBuf::from(
                "/tmp/q893-live/local-teleport/script-teleport-narrow/ferroan/region.local-teleport"
            )
        );
        assert_eq!(
            kept_recording(live, CASES[1], "csharp"),
            PathBuf::from(
                "/tmp/q893-live/local-teleport/script-teleport-refuse/csharp/region.local-teleport"
            )
        );
        assert_eq!(
            kept_dir(live, CASES[0], "ferroan"),
            PathBuf::from("/tmp/q893-live/local-teleport/script-teleport-narrow/ferroan")
        );
        assert_eq!(
            recording_of(Path::new("/tmp/q893/region.log")),
            PathBuf::from(format!("/tmp/q893/region.{RECORD_NAME}"))
        );
    }

    /// Both sides kept, and the verdict the pair earns. This is the pair the item
    /// asked for and the one a compare with a preferred side would report
    /// differently.
    #[test]
    fn a_kept_pair_meets_and_reports_both_sides() {
        let live = temp_live("pair");
        keep(
            &live,
            CASES[0],
            &recording(CASES[0], "csharp", [128.5, 128.5, 30.0]),
        );
        keep(
            &live,
            CASES[0],
            &recording(CASES[0], "ferroan", [128.5, 128.5, 30.0]),
        );
        let agreeing = run_compare(&live, CASES[0]).expect("an agreeing pair compares");
        assert!(agreeing.agreed, "{}", agreeing.text);
        assert!(
            agreeing.text.contains("the two servers agree"),
            "{}",
            agreeing.text
        );
        assert!(agreeing.text.contains("side csharp"), "{}", agreeing.text);
        assert!(agreeing.text.contains("side ferroan"), "{}", agreeing.text);
        assert!(
            agreeing.text.contains("after 128.5 128.5 30"),
            "{}",
            agreeing.text
        );
        // Each leg on a line of its own, twice over, once per side. A table printed
        // as one run of lines still contains every figure and still passes the
        // four assertions above, which is why the shape is asserted and not only
        // the content.
        for name in ferroan_bot::local_teleport::LEGS {
            let asked = agreeing
                .text
                .lines()
                .filter(|line| line.starts_with(&format!("  {name} before")))
                .count();
            assert_eq!(asked, 2, "{name} is one line per side: {}", agreeing.text);
        }
        // The figures the verdict leaves out are named on an agreeing verdict too,
        // so that `agree` is never read as `every field agrees`, and the naming
        // reaches a later leg asked from the arrival and not only the first.
        assert!(
            agreeing
                .text
                .contains("the warm leg's before is the login arrival"),
            "{}",
            agreeing.text
        );
        assert!(
            agreeing
                .text
                .contains("any later leg's before when the leg before it sent no packet"),
            "{}",
            agreeing.text
        );

        // One side narrows into the free parcel and the other does not.
        keep(
            &live,
            CASES[1],
            &recording(CASES[1], "csharp", [40.0, 128.0, 30.0]),
        );
        keep(
            &live,
            CASES[1],
            &recording(CASES[1], "ferroan", [128.5, 128.5, 30.0]),
        );
        let parting = run_compare(&live, CASES[1]).expect("a parting pair still reports");
        assert!(!parting.agreed, "{}", parting.text);
        assert!(
            parting.text.contains("the two servers differ"),
            "{}",
            parting.text
        );
        assert!(parting.text.contains("test after"), "{}", parting.text);
        assert!(
            parting.text.contains("csharp recorded 40 128 30"),
            "{}",
            parting.text
        );
        assert!(
            parting.text.contains("ferroan recorded 128.5 128.5 30"),
            "{}",
            parting.text
        );
        // The evidence is in the report, because a compare that fails and prints
        // nothing leaves the reader with no figures to act on.
        assert!(parting.text.contains("side csharp"), "{}", parting.text);
        assert!(parting.text.contains("side ferroan"), "{}", parting.text);
        remove(&live);
    }

    /// A refusal of the leg records `- - -` and `none`, and the compare says so on
    /// both sides rather than reading an absence as a position. This is the pair
    /// `ban-all.sql` produces, where every cell of the region refuses the account.
    #[test]
    fn a_refused_leg_reads_as_an_absence_on_both_sides() {
        let live = temp_live("refuse");
        let refused = |side: &str| Recording {
            legs: vec![
                leg("warm", None, Some(ANSWER_WARM)),
                leg("test", None, Some(ANSWER_TEST)),
            ],
            ..recording(CASES[1], side, [0.0; 3])
        };
        keep(&live, CASES[1], &refused("csharp"));
        keep(&live, CASES[1], &refused("ferroan"));
        let text = run_compare(&live, CASES[1]).expect("two refusals compare");
        assert!(text.agreed, "{}", text.text);
        assert_eq!(
            text.text.matches("after - - - packet none").count(),
            4,
            "{}",
            text.text
        );
        // Both legs still answered: the script says its line either way, and the
        // answer is the witness that the call ran.
        assert_eq!(
            text.text
                .matches("answer ferroan local-teleport asked")
                .count(),
            4,
            "{}",
            text.text
        );
        remove(&live);
    }

    /// One side missing names the run that makes it, and says which. A compare that
    /// reported "no recording" would leave the reader to guess which server.
    #[test]
    fn a_missing_side_names_the_run_that_makes_it() {
        let live = temp_live("missing");
        keep(
            &live,
            CASES[0],
            &recording(CASES[0], "csharp", [128.5, 128.5, 30.0]),
        );
        let error = run_compare(&live, CASES[0]).expect_err("one side is not a pair");
        assert!(error.contains("needs the ferroan recording"), "{error}");
        assert!(
            error.contains("live run script-teleport-narrow grid --region ferroan"),
            "{error}"
        );
        remove(&live);

        let empty = temp_live("none");
        let error = run_compare(&empty, CASES[0]).expect_err("no side is not a pair");
        assert!(error.contains("needs the csharp recording"), "{error}");
        assert!(
            error.contains("live run script-teleport-narrow grid` first"),
            "{error}"
        );
        remove(&empty);
    }

    /// The case with no C# side names the reason and not the run that would make
    /// it. The pinned region refuses that login before its script door fires, so
    /// `live run script-teleport-refuse grid` records nothing, and a message telling
    /// the reader to run it would be a message nobody can act on. The reason goes
    /// instead, and with it the fact that a run judges nothing on its own, so the
    /// Ferroan side is a report and not a verdict.
    #[test]
    fn a_case_with_no_csharp_side_names_the_reason_and_not_a_run() {
        let live = temp_live("no-csharp-side");
        let error = run_compare(&live, "script-teleport-refuse").expect_err("there is no pair");
        assert!(error.contains("has no C# side"), "{error}");
        assert!(
            error.contains("refuses the login of an account banned on every parcel"),
            "{error}"
        );
        assert!(
            !error.contains("grid` first"),
            "the run that cannot succeed is not offered: {error}"
        );
        assert!(
            error.contains("live run script-teleport-refuse grid --region ferroan"),
            "{error}"
        );
        remove(&live);
    }

    /// A recording that claims the wrong side or the wrong case is refused where it
    /// is read, and not compared at the wrong name.
    #[test]
    fn a_recording_of_the_wrong_leg_is_refused_where_it_is_read() {
        let source = recording_of(&temp_log());
        let other_case = recording(CASES[1], "ferroan", [128.5, 128.5, 30.0]);
        std::fs::write(&source, other_case.render()).expect("the recording");
        let record = read_source(&source).expect("the recording reads");
        let error = check_sides(&record, &source, CASES[0], "ferroan", "run")
            .expect_err("a recording of the other case is refused");
        assert!(error.contains("script-teleport-refuse"), "{error}");
        let other_side = recording(CASES[0], "csharp", [128.5, 128.5, 30.0]);
        std::fs::write(&source, other_side.render()).expect("the recording");
        let record = read_source(&source).expect("the recording reads");
        let error = check_sides(&record, &source, CASES[0], "ferroan", "run")
            .expect_err("a recording of the other side is refused");
        assert!(error.contains("claims the side csharp"), "{error}");
        // The same recording under the side and case it claims passes.
        let right = recording(CASES[0], "ferroan", [128.5, 128.5, 30.0]);
        std::fs::write(&source, right.render()).expect("the recording");
        let record = read_source(&source).expect("the recording reads");
        check_sides(&record, &source, CASES[0], "ferroan", "run").expect("its own leg");
        let _ = std::fs::remove_file(&source);
    }

    /// A kept recording outlives the grid directory the next run clears, which is
    /// the whole reason the keeping exists, and what outlives it is the run's own
    /// bytes.
    ///
    /// Driven through [`preserve_under`] and not through [`keep`], because that is
    /// the seam a run reaches and [`keep`] is not: `keep` derives the kept path and
    /// writes `render()` itself, so a keep that wrote into the wrong folder, or one
    /// that wrote a re-rendering of the recording instead of the file it read,
    /// would leave every other test here green. The source carries one comment line
    /// the driver's own write does not, and [`parse`] skips comments, so the two
    /// are told apart and the recording still reads back whole. Gated with
    /// [`preserve_under`], which only Linux's live runner calls.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_kept_recording_outlives_the_directory_behind_it() {
        let live = temp_live("outlive");
        let record = recording(CASES[0], "ferroan", [128.5, 128.5, 30.0]);
        // The run's own directory, the one the next run clears.
        let grid = live.join("grid");
        std::fs::create_dir_all(&grid).expect("the grid directory");
        let home = grid.join("region.log");
        let source = recording_of(&home);
        let bytes = format!(
            "{}# a line the driver's write would not carry\n",
            record.render()
        );
        std::fs::write(&source, bytes.as_bytes()).expect("the run's recording");

        let kept = preserve_under(&home, true, CASES[0], &live).expect("the run keeps its own");
        assert_eq!(
            kept,
            kept_recording(&live, CASES[0], "ferroan"),
            "the kept file is not the one a compare of this case reads"
        );
        assert_eq!(
            std::fs::read(&kept).expect("the kept file"),
            bytes.as_bytes(),
            "the kept file is not the run's own bytes"
        );
        // The directory a run writes beside is cleared at its start; the kept
        // folder is its sibling and not inside it.
        std::fs::remove_dir_all(&grid).expect("the cleared grid");
        assert!(
            kept.try_exists().expect("the kept file"),
            "the run took the recording with it"
        );
        let read_back = ferroan_bot::local_teleport::read_recording(&kept).expect("it parses");
        assert_eq!(read_back, record);
        remove(&live);
    }

    /// A keep refuses while the run can still make the recording again, which is
    /// the reason it reads and side-checks at all instead of leaving that to the
    /// compare: by then the run is gone and a recording of the other side is read
    /// as one column of a pair. Nothing is kept for a refusal, because the read and
    /// the check run before the folder is made, so a refused keep leaves the tree
    /// as the run found it.
    ///
    /// Gated with [`preserve_under`] and [`temp_run`], for the reason the outliving
    /// test gives.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_keep_refuses_a_recording_that_is_not_this_runs_own() {
        let live = temp_live("keep-refuse");
        let home = temp_run("keep-refuse");
        let source = recording_of(&home);

        // The other side's recording of this case. The side is the run's own and
        // is not the recording's to choose.
        std::fs::write(
            &source,
            recording(CASES[0], "csharp", [128.5, 128.5, 30.0]).render(),
        )
        .expect("the other side's recording");
        let error = preserve_under(&home, true, CASES[0], &live)
            .expect_err("a ferroan run does not keep the csharp side");
        assert!(error.contains("claims the side csharp"), "{error}");

        // This case's recording of the other case, under the right side.
        std::fs::write(
            &source,
            recording(CASES[1], "ferroan", [128.5, 128.5, 30.0]).render(),
        )
        .expect("the other case's recording");
        let error =
            preserve_under(&home, true, CASES[0], &live).expect_err("a run does not keep both");
        assert!(
            error.contains("is a recording of script-teleport-refuse"),
            "{error}"
        );

        // No recording at all, which is what a run that never reached its script
        // door leaves behind.
        std::fs::remove_file(&source).expect("the recording");
        let error =
            preserve_under(&home, true, CASES[0], &live).expect_err("there is nothing to keep");
        assert!(error.contains("could not open"), "{error}");

        let dir = kept_dir(&live, CASES[0], "ferroan");
        assert!(
            !dir.try_exists().unwrap_or(false),
            "a refused keep still made {}",
            dir.display()
        );
        remove(&live);
        let _ = std::fs::remove_dir_all(home.parent().expect("the run folder"));
    }

    /// A folder under a name no case uses is not read by a compare of a case, so
    /// the two cases cannot take each other's recordings.
    #[test]
    fn one_case_does_not_read_the_other_case() {
        let live = temp_live("cases");
        keep(
            &live,
            CASES[0],
            &recording(CASES[0], "csharp", [128.5, 128.5, 30.0]),
        );
        keep(
            &live,
            CASES[0],
            &recording(CASES[0], "ferroan", [128.5, 128.5, 30.0]),
        );
        keep(
            &live,
            CASES[1],
            &recording(CASES[1], "csharp", [128.5, 128.5, 30.0]),
        );
        // `refuse` has one side and no pair, and the refusal names the folder the
        // other side would have been kept in rather than reading `narrow`'s.
        let error = run_compare(&live, CASES[1]).expect_err("one side is not a pair");
        assert!(
            error.contains("local-teleport/script-teleport-refuse/ferroan"),
            "{error}"
        );
        remove(&live);
    }

    /// Write one side's recording into its kept folder, the way the run's arm does.
    fn keep(live: &Path, case: &str, record: &Recording) {
        let dir = kept_dir(live, case, &record.side);
        std::fs::create_dir_all(&dir).expect("the kept folder");
        std::fs::write(kept_recording(live, case, &record.side), record.render())
            .expect("the kept recording");
    }

    fn temp_live(name: &str) -> PathBuf {
        let live = std::env::temp_dir().join(format!("ferroan-q893-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&live);
        std::fs::create_dir_all(&live).expect("the test live root");
        live
    }

    fn temp_log() -> PathBuf {
        std::env::temp_dir().join(format!("ferroan-q893-sides-{}", std::process::id()))
    }

    /// The region log of a run in a folder of its own, so a keep has a source that
    /// is not inside the root the kept folders go under. Gated with the two tests
    /// that call it, which only Linux's live runner has: ungated, it is a function
    /// no Windows build reaches and the lint says so.
    #[cfg(target_os = "linux")]
    fn temp_run(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ferroan-q893-{name}-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the run folder");
        dir.join("region.log")
    }

    fn remove(live: &Path) {
        let _ = std::fs::remove_dir_all(live);
    }
}
