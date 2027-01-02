// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Local test-grid probes of AgentHandlers, Scene.VerifyUserPresence and Robust's
//! Presence/GridUser HTTP services at Tranquillity f67db54399c027fd74e5aefcb2193905b4dc1646.
//! Requests contain only committed fixture identities. Responses retain status,
//! content type and parsed JSON; only the test region name/UUID are folded.
//! The root-arrival baseline is the exception: Q833 regenerated it at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` with both logins of one run held,
//! and it carries one pair of observations per physics regime the capture run
//! selected. [`compare_arrival`] reads the pair for the regime the run itself
//! selected and compares the stored row's whole position on every one of them,
//! except the coordinates [`NAMED_DIFFERENCES`] holds as a measured pair on each
//! side, each named to the item that removes the movement stand-in.

use crate::live_args::Physics;
use ferroan_http::{Field, FieldMap};
use serde_json::{Map, Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const LIMIT: usize = 1024 * 1024;
/// Overall budget for one service-state observation. A healthy GridUser or
/// Presence handler returns in milliseconds. The window outlasts one full
/// transport cycle of the region's logout POST — 30 seconds on the Ferroan
/// region (`ferroan_http`'s per-call default) and on the pinned C#
/// connector (`WebUtil.GetNewGlobalHttpClient`'s 30000 ms fallback,
/// `WebUtil.cs` 297) — so a logout that answers slowly is still observed as
/// settled instead of declared a failure (Q269). The per-attempt bound
/// ([`SERVICE_ATTEMPT`]) still abandons a stalled socket within one second,
/// so the window extends only how long a slow cleanup may take.
pub(crate) const SERVICE_DEADLINE: Duration = Duration::from_secs(40);
/// One private POST. `probe.service-attempt`. A socket that does not answer
/// is abandoned so the next attempt opens a new connection.
const SERVICE_ATTEMPT: Duration = Duration::from_secs(1);
/// Overall budget for one lost-logout recovery (Q808): the leftover-row
/// probes and, per candidate inside [`RECOVERY_CANDIDATES`], one `LogoutAgent`
/// POST and its verification read — since Q812 the walk posts one of each per
/// candidate rather than a single clear for the whole recovery. The
/// per-attempt bound ([`SERVICE_ATTEMPT`]) applies inside it, so a stalled
/// socket is abandoned and retried until the window closes. The recovery
/// runs only after [`SERVICE_DEADLINE`] has elapsed, so the window extends
/// a failed settle by at most this much.
const RECOVERY_WINDOW: Duration = Duration::from_secs(10);
const AGENT: &str = "00000000-0000-4000-8000-000000000001";
const REGION: &str = "00000000-0000-4000-8000-000000000002";
const CASES: &[&str] = &[
    "unknown-session",
    "destination-mismatch",
    "query-numeric-strings",
    "query-non-array-features",
    "query-no-overlap",
    "query-legacy",
];

/// Which login of one run an observation belongs to (Q833).
///
/// Both arms of a `Compare::Login` run log in twice, and the second login
/// arrives at the row the first one's logout left, so one run writes two
/// GridUser rows and holds two observations. The fixture carries both and
/// each leg is compared with its own and not with the other's: a second-login
/// number read against a first-login baseline reddens a run that agrees with
/// C# exactly, which is how a Ferroan `--physics jolt` login run failed before
/// this leg marker existed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoginLeg {
    First,
    Second,
}

impl LoginLeg {
    /// The fixture block holding this leg's C# observation where the module was
    /// selected, which is the regime the fixture's original unsuffixed names were
    /// read under. Every other regime carries [`Physics::fixture_suffix`].
    fn block(self) -> &'static str {
        match self {
            Self::First => "online",
            Self::Second => "online_second",
        }
    }

    /// The word a refusal names this leg by.
    fn label(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }
}

pub async fn online(
    private_uri: &str,
    griduser_uri: &str,
    directory: &Path,
    ferroan: bool,
    arrival: ferroan_bot::scenario::RootArrival,
    leg: LoginLeg,
    physics: crate::live_args::Physics,
) -> Result<String, String> {
    let deadline = tokio::time::Instant::now() + SERVICE_DEADLINE;
    loop {
        let mut grid = fields("getgriduserinfo");
        grid.insert("UserID".into(), Field::Str(arrival.agent_id.to_string()));
        let grid = post_before(deadline, &service_url(griduser_uri, "griduser"), &grid)
            .await
            .map_err(|e| format!("root arrival: {e}"))?;
        let mut presence = fields("getagent");
        presence.insert(
            "SessionID".into(),
            Field::Str(arrival.session_id.to_string()),
        );
        let presence = post_before(deadline, &service_url(private_uri, "presence"), &presence)
            .await
            .map_err(|e| format!("root arrival: {e}"))?;
        if let (Some(Field::Map(grid)), Some(Field::Map(presence))) =
            (grid.get("result"), presence.get("result"))
        {
            let position = match grid.get("LastPosition") {
                Some(Field::Str(value)) => vector(value),
                _ => None,
            };
            let look = match grid.get("LastLookAt") {
                Some(Field::Str(value)) => vector(value),
                _ => None,
            };
            if online_matches(grid, presence, &arrival, ferroan) {
                let observation = write_observation(
                    &directory.join("root-arrival-online.json"),
                    ferroan,
                    json!({"online":true,"presence_region":REGION,"last_region":REGION,"last_position":position,"last_look_at":look,"arrival_position":arrival.position,"arrival_look_at":arrival.look_at,"arrival_handle":arrival.region_handle}),
                )?;
                if ferroan {
                    let baseline = read(&fixture_directory().join("exchanges.json"))?;
                    let regime = physics.fixture_regime();
                    let expected = arrival_block(&baseline, leg, regime)?;
                    // Ferroan's half of the held pair is read out of the committed
                    // capture of a Ferroan run beside the C# fixture, and not out of
                    // a number in this source, so that neither side of the pair is
                    // fitted to the other.
                    let stand_in = leg_stand_in_capture(regime, leg)?;
                    compare_arrival(&observation, expected, stand_in.as_ref(), leg, regime)?;
                    // The regime named is the one whose capture was read, and since
                    // Q924 the only selection that is not its own regime is the
                    // shipped one: the harness writes no `physics` key for it, the
                    // region inherits `physics = ubODE` from the pin's shipped ini
                    // master, Ferroan has no ubODE and runs the Jolt characters in
                    // its place (D110), so the comparison is the Jolt capture.
                    let selected = if physics == regime {
                        String::new()
                    } else {
                        format!(
                            "; this run selected {}, which leaves the region reading the pin's shipped ini master, whose `physics = ubODE` Ferroan has no module for and answers with the Jolt characters (D110), so the {} capture is the comparison",
                            physics.label(),
                            regime.label()
                        )
                    };
                    let held = leg_differences(regime, leg);
                    let axes = if held.is_empty() {
                        format!(
                            "matches the {} C# observation on all three axes",
                            regime.label()
                        )
                    } else {
                        let mut clause = format!(
                            "matches the {} C# observation on every axis except the held difference",
                            regime.label()
                        );
                        for difference in held {
                            let capture = stand_in.as_ref().ok_or_else(|| {
                                format!(
                                    "the {} login holds a named difference and no Ferroan capture to read",
                                    leg.label()
                                )
                            })?;
                            let ferroan = stand_in_number(capture, difference)?;
                            clause.push_str(&format!(
                                " on axis {}: Ferroan's {} stand-in answers {} where C# answers {}, named to {} because {}",
                                difference.axis,
                                difference.item,
                                ferroan,
                                difference.csharp,
                                difference.item,
                                difference.why
                            ));
                        }
                        clause
                    };
                    return Ok(format!(
                        "root arrival: Presence and GridUser match the current circuit and region; stored look is zero; the {} login's stored row {axes}{selected}",
                        leg.label()
                    ));
                }
                return Ok(format!(
                    "root arrival: Presence and GridUser match the current circuit and region; stored look is zero; the {} login's stored row is C#'s own and is written as this run's baseline, not compared with a fixture",
                    leg.label()
                ));
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return Err("root-arrival services did not settle to the current online circuit region and position".into());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// How many coordinates of the stored row a Ferroan observation is compared
/// with the fixture on. Every axis of every regime: the fixture holds one pair
/// of observations per regime, so no regime is left whose position falls outside
/// what its own capture describes and no axis is waived.
const POSITION_AXES: usize = 3;

/// One coordinate a Ferroan login stores where the pin's does not, held exactly
/// on **both** sides and pointing at the item the movement stand-in goes away
/// with.
///
/// The stand-in is temporary and Q196 deletes it, so its login height is not
/// repaired here or anywhere else while it stands. The check does not look away
/// either: it holds the pair it measured instead of adding a tolerance, and any
/// other number on either side is red — the fixture's own capture must still
/// carry [`NamedDifference::csharp`], the one literal an entry holds, and the run
/// must still answer the number the capture [`NamedDifference::ferroan_capture`]
/// names holds. A leg with no entry here is compared with C# on every axis and
/// with no tolerance, exactly as before.
#[derive(Clone, Copy, Debug)]
struct NamedDifference {
    /// The **fixture** regime the pair was measured in, and not the run's
    /// selection. Since Q924 the two agree for every selection but the shipped
    /// one, whose characters come from the `physics = ubODE` the region inherits
    /// and whose regime is therefore Jolt: this entry is reached by a
    /// `--physics basicphysics` run alone.
    regime: Physics,
    /// Which login the pair belongs to. The second login arrives above both
    /// sides' lift threshold, so neither lifts and the two agree; only the first
    /// login, whose start Z is under the ground, exposes the height.
    leg: LoginLeg,
    /// The coordinate: 0 X, 1 Y, 2 Z.
    axis: usize,
    /// The number the pin's own capture holds, which is what the fixture carries.
    /// It is a cross-check and not the source: [`compare_arrival`] reads C#'s
    /// side out of the fixture and refuses when this is no longer what the
    /// fixture holds, so a fixture regenerated from a C# run whose height moved
    /// reddens on the pin's side first.
    csharp: f64,
    /// The committed capture of **Ferroan's own** observation on that login,
    /// which holds the number Ferroan's stand-in answers. It sits beside the C#
    /// fixture under `fixtures/root-arrival/` and [`compare_arrival`] reads it
    /// from there, so the number a run is held to on that axis is read out of a
    /// file and not typed here. The one literal an entry holds is
    /// [`NamedDifference::csharp`], which cross-checks the committed C# fixture
    /// and is not a value any run answers. The file is a Ferroan run's own
    /// first-leg snapshot of the online observation, carried over with the
    /// `source` and `revision` the probe wrote into it, and it witnesses
    /// Ferroan's answer and nothing else: the match against the pin is proved by
    /// the C# fixture beside it, and this file's work is to give the stand-in's
    /// number a provenance a reader can re-measure.
    /// `fixtures/root-arrival/README.md` records the run that makes it and the
    /// reader's own refusals.
    ferroan_capture: &'static str,
    /// The item the stand-in goes away with, named by every refusal and by the
    /// report line a green run writes.
    item: &'static str,
    /// Why the two differ, in one line.
    why: &'static str,
}

/// Every named difference the gate holds. Neither side of an entry is a formula,
/// and the only number typed into this source is [`NamedDifference::csharp`],
/// which is a cross-check on the committed C# fixture and not a value any run
/// answers: that fixture's Z is refused once it has moved away from the literal,
/// and Ferroan's is read out of the committed capture of a Ferroan run named by
/// [`NamedDifference::ferroan_capture`], which is the number the run answers.
/// Both are the f32 halves as the runs stored them, so a change in either
/// region's arithmetic reddens instead of being absorbed by arithmetic that
/// moves with it.
const NAMED_DIFFERENCES: &[NamedDifference] = &[NamedDifference {
    regime: Physics::Basic,
    leg: LoginLeg::First,
    axis: 2,
    // C# over the island's 25.0 m cell at (128, 128): 25.0 + 0.01 + half of the
    // appearance's 1.899999976158142.
    csharp: 25.96000099182129,
    // Ferroan's stand-in over the same cell answers 25.0 + 0.01 + 0.8. The
    // capture is the run that measured it, and the file's own `source` and
    // `revision` keys are what the run wrote.
    ferroan_capture: "ferroan-first-basic.json",
    item: "Q196",
    why: "the stand-in's MakeRootAgent arm answers 0.8 where the pin halves the appearance's height",
}];

/// The difference [`NAMED_DIFFERENCES`] holds for one coordinate, if any.
fn named_difference(
    regime: Physics,
    leg: LoginLeg,
    axis: usize,
) -> Option<&'static NamedDifference> {
    NAMED_DIFFERENCES
        .iter()
        .find(|entry| entry.regime == regime && entry.leg == leg && entry.axis == axis)
}

/// Every difference [`NAMED_DIFFERENCES`] holds for one leg in one regime, in
/// axis order. A green run's report line names them, so a leg that carries one
/// never reads as a leg that matched C# on all three axes.
fn leg_differences(regime: Physics, leg: LoginLeg) -> Vec<&'static NamedDifference> {
    (0..POSITION_AXES)
        .filter_map(|axis| named_difference(regime, leg, axis))
        .collect()
}

/// The directory the root-arrival fixtures sit in, beside the C# capture.
fn fixture_directory() -> std::path::PathBuf {
    crate::repo_root().join("fixtures/root-arrival")
}

/// One named difference's committed capture of Ferroan's own observation, read
/// from the file its entry names.
fn read_stand_in_capture(difference: &NamedDifference) -> Result<Value, String> {
    read(&fixture_directory().join(difference.ferroan_capture))
}

/// The Ferroan side of one leg: the committed capture the leg's named differences
/// name, or `None` when that leg in that regime holds none and there is no
/// Ferroan side to read.
///
/// The revision the run recorded inside the capture is **not** checked against
/// the current pin. The capture is Ferroan's answer and not the pin's, a pin move
/// does not change what the stand-in answers, and gating on it would redden every
/// leg for a reason unrelated to the difference. What keeps it from going stale is
/// the comparison itself: a run that answers any other number reddens against this
/// file, and the run that makes it is recorded in the directory's README.
fn leg_stand_in_capture(regime: Physics, leg: LoginLeg) -> Result<Option<Value>, String> {
    let held = leg_differences(regime, leg);
    let Some(first) = held.first() else {
        return Ok(None);
    };
    // One capture holds one leg's whole observation, so every difference on that
    // leg must name the same file; two names would mean two legs' rows in one
    // file and the axis alone could not say which was read.
    if held
        .iter()
        .any(|entry| entry.ferroan_capture != first.ferroan_capture)
    {
        return Err(format!(
            "the {} regime's {} login holds named differences naming more than one Ferroan capture",
            regime.label(),
            leg.label()
        ));
    }
    Ok(Some(read_stand_in_capture(first)?))
}

/// One coordinate's Ferroan side, out of that leg's capture.
///
/// The capture is read and not trusted. Its `source` is what the harness wrote
/// when the run's own arm wrote it, so a capture that is not Ferroan's refuses
/// here rather than answering a number no Ferroan run measured; and the
/// coordinate the difference names must be present and numeric, so a capture
/// copied from another leg or truncated refuses by name too.
fn stand_in_number(capture: &Value, difference: &NamedDifference) -> Result<f64, String> {
    if capture["source"] != json!("ferroan") {
        return Err(format!(
            "the named difference's capture {} is not a Ferroan run's observation, so it holds no number Ferroan's stand-in answered",
            difference.ferroan_capture
        ));
    }
    capture["last_position"][difference.axis].as_f64().ok_or_else(|| {
        format!(
            "the named difference's capture {} holds no numeric position axis {} for the {} login in the {} regime",
            difference.ferroan_capture,
            difference.axis,
            difference.leg.label(),
            difference.regime.label()
        )
    })
}

/// The fixture block holding **that** leg's C# observation in **that** regime,
/// named by the leg and the regime and not taken as the first one.
///
/// The second login arrives at the row the first one's logout left, so its
/// stored row differs from the first leg's laterally and vertically. A read that
/// took one block for both legs, or the first block for every leg, would compare
/// the second login with the first and refuse a run that agrees with C# on both
/// of its own legs — which is the defect this row exists to remove.
///
/// The regime is a parameter and not an assumption about the run. What the region
/// actually runs is not always what the run selected: a Ferroan region inherits
/// `physics = ubODE` from the pin's shipped ini master when the harness writes no
/// key, Ferroan has no ubODE and answers with the Jolt characters (D110), so
/// [`Physics::fixture_regime`] names the Jolt pair for the shipped selection and
/// the BasicPhysics pair for the one selection that really does select
/// BasicPhysics. A fixture holding no pair for that regime refuses by name rather
/// than comparing the run against a pair captured in another regime's region.
fn arrival_block(baseline: &Value, leg: LoginLeg, regime: Physics) -> Result<&Value, String> {
    let key = format!("{}{}", leg.block(), regime.fixture_suffix());
    baseline.get(&key).ok_or_else(|| {
        format!(
            "the root-arrival fixture holds no {} login observation captured in the {} regime",
            leg.label(),
            regime.label()
        )
    })
}

/// One Ferroan login's observation against the block [`arrival_block`] selects
/// for its leg and regime. The leg travels in so a refusal names the leg it read
/// and the regime so a coordinate a [`NamedDifference`] holds is read against
/// that pair and not against C#.
///
/// `stand_in` is that leg's committed capture of Ferroan's own observation, read
/// by [`leg_stand_in_capture`] and `None` for a leg holding no named difference.
/// It travels in and is not read here so that every coordinate the comparison
/// answers comes from a file the caller read: C#'s from the fixture and
/// Ferroan's from its capture, and neither from a number in this source.
fn compare_arrival(
    observation: &Value,
    expected: &Value,
    stand_in: Option<&Value>,
    leg: LoginLeg,
    regime: Physics,
) -> Result<(), String> {
    // A capture belongs to a leg that holds at least one named difference, and
    // the leg and not the axis is the unit: one capture holds one leg's whole
    // observation, so a leg whose only difference is on Z carries that capture
    // past its X and Y too, and those two stay exact against C#. A caller that
    // read a capture for a leg holding no difference is refused here rather than
    // spending it as a waiver on an axis nothing named.
    if stand_in.is_some() && leg_differences(regime, leg).is_empty() {
        return Err(format!(
            "root-arrival {} login holds no named difference in the {} regime, so no Ferroan capture belongs to it",
            leg.label(),
            regime.label()
        ));
    }
    for key in [
        "online",
        "presence_region",
        "last_region",
        "last_look_at",
        "arrival_look_at",
        "arrival_handle",
    ] {
        if observation[key] != expected[key] {
            return Err(format!("root-arrival {key} differs from C#"));
        }
    }
    for axis in 0..POSITION_AXES {
        let stored = &observation["last_position"][axis];
        let captured = &expected["last_position"][axis];
        match named_difference(regime, leg, axis) {
            Some(difference) => {
                // The pin's side of the pair first, so a fixture regenerated from
                // a C# run that moved reddens here and not by answering a Ferroan
                // number the pair no longer describes.
                if captured.as_f64() != Some(difference.csharp) {
                    return Err(format!(
                        "root-arrival {} login position axis {axis} is {} in the {} capture and not the {} the named {} difference holds",
                        leg.label(),
                        captured
                            .as_f64()
                            .map_or_else(|| "?".to_string(), |value| value.to_string()),
                        regime.label(),
                        difference.csharp,
                        difference.item,
                    ));
                }
                let ferroan = stand_in_number(
                    stand_in.ok_or_else(|| {
                        format!(
                            "root-arrival {} login position axis {axis} holds a named difference whose Ferroan side was never read from {}",
                            leg.label(),
                            difference.ferroan_capture
                        )
                    })?,
                    difference,
                )?;
                if stored.as_f64() != Some(ferroan) {
                    return Err(format!(
                        "root-arrival {} login position axis {axis} is {} and not the {} Ferroan's stand-in answers on this login, read from {}; the named difference with C# is {} because {}, and {} removes the stand-in",
                        leg.label(),
                        stored
                            .as_f64()
                            .map_or_else(|| "?".to_string(), |value| value.to_string()),
                        ferroan,
                        difference.ferroan_capture,
                        difference.csharp,
                        difference.why,
                        difference.item,
                    ));
                }
            }
            None => {
                if stored != captured {
                    return Err(format!(
                        "root-arrival {} login position axis {axis} differs from C#",
                        leg.label()
                    ));
                }
            }
        }
    }
    Ok(())
}

fn online_matches(
    grid: &FieldMap,
    presence: &FieldMap,
    arrival: &ferroan_bot::scenario::RootArrival,
    ferroan: bool,
) -> bool {
    let text = |map: &FieldMap, key: &str, expected: &str| matches!(map.get(key), Some(Field::Str(value)) if value == expected);
    let position = match grid.get("LastPosition") {
        Some(Field::Str(value)) => vector(value),
        _ => None,
    };
    let look = match grid.get("LastLookAt") {
        Some(Field::Str(value)) => vector(value),
        _ => None,
    };
    // The position arm is the pin's own two samples of `AbsolutePosition`
    // (`position_matches`), which allows a vertical physics step on a C#
    // login and keeps a Ferroan one exact: Ferroan reports and sends the same
    // position. After the proxy drains we check all stored coordinates against
    // the form.
    text(grid, "Online", "True")
        && text(grid, "UserID", &arrival.agent_id.to_string())
        && text(presence, "UserID", &arrival.agent_id.to_string())
        && text(presence, "RegionID", &arrival.region_id.to_string())
        && text(grid, "LastRegionID", &arrival.region_id.to_string())
        && position.is_some_and(|p| position_matches(p, arrival.position, ferroan))
        && look == Some([0.0; 3])
}

/// The vertical step a C# login's stored row may differ from the observed
/// arrival by, in metres. The value [`online_matches`] has always carried for
/// its C# arm; [`verify_rust_login_position`] applies the same one, because
/// both read the same pair and a check stricter than the settle that wrote the
/// file would refuse a login the settle accepted.
const LOGIN_Z_STEP: f32 = 1.0;

/// Whether the row the grid-user service holds and the position the bot
/// observed over UDP agree: every axis exact, or — on a C# region only — XY
/// exact with Z inside [`LOGIN_Z_STEP`].
///
/// The pin samples `AbsolutePosition` twice on one login. `MakeRootAgent`
/// installs the physics actor (`ScenePresence.cs` 1615–1633, `AddAvatar` at
/// 5550) and then fires `TriggerOnMakeRootAgent` (1659), which
/// `ActivityDetector` answers with `SetLastPosition(…, sp.AbsolutePosition,
/// sp.Lookat)` (`ActivityDetector.cs` 90); `CompleteMovement` samples
/// `AbsolutePosition` again for `MoveAgentIntoRegion` (2451). The actor is in
/// the world between the two samples, so a ground correction can move Z and
/// the stored row and the sent arrival differ by that step — the allowance is
/// for exactly that, upward ground correction included. A Ferroan run reports
/// and sends the same position, so its arm stays exact.
fn position_matches(stored: [f32; 3], arrived: [f32; 3], ferroan: bool) -> bool {
    stored == arrived
        || (!ferroan
            && stored[..2] == arrived[..2]
            && (stored[2] - arrived[2]).abs() < LOGIN_Z_STEP)
}

pub(super) fn vector(text: &str) -> Option<[f32; 3]> {
    let text = text.strip_prefix('<')?.strip_suffix('>')?;
    let mut parts = text.split(',');
    let mut vector = [0.0_f32; 3];
    for value in &mut vector {
        *value = parts.next()?.trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
    }
    parts.next().is_none().then_some(vector)
}

/// Grid scenarios reuse accounts. A wire LogoutReply precedes asynchronous
/// service cleanup, so never let the next scenario log in before both services
/// settle. Standalone keeps using the bot's ordinary scenario runner.
/// `context` is the run's settle context (Q808): the settles after each
/// scenario recover at most one leftover Presence row per user, and a
/// cleared row stays in the ledger — the invocation's report drains it
/// once beside the summary count ([`recovery_readout`]), so a counted
/// recovery always has its naming line, from any bot run of the invocation.
/// `settle_bound` is one settle's budget; production passes a
/// [`SettleBound::Window`] of [`SERVICE_DEADLINE`], and a test drives the same
/// loop with a counted bound so the recovery path stays fast and its outcome
/// does not depend on how much processor time the first probe got (Q940).
pub async fn run_scenarios<'a, F, Fut>(
    scenario: &'a str,
    private_uri: &str,
    griduser_uri: &str,
    context: &SettleContext,
    settle_bound: SettleBound,
    mut run: F,
) -> Result<String, String>
where
    F: FnMut(&'a str) -> Fut,
    Fut: std::future::Future<Output = Result<String, String>>,
{
    // `all` appends the neighbour login. `report` keeps login, chat, the
    // in-region teleport and the neighbour teleport, and the compare keeps
    // only those lines.
    let registered = ferroan_bot::register::grid_names(scenario);
    let names: Vec<&str> = match &registered {
        Some(names) => names.to_vec(),
        None => vec![scenario],
    };
    let mut lines = Vec::new();
    for name in names {
        let result = async {
            let line = run(name).await?;
            settle_services_within(
                private_uri,
                griduser_uri,
                crate::live::ESTATE_OWNER,
                settle_bound,
                Some(context),
            )
            .await?;
            if ferroan_bot::register::get(name).is_some_and(|row| row.settle_second) {
                settle_services_within(
                    private_uri,
                    griduser_uri,
                    crate::live::CHAT_USER,
                    settle_bound,
                    Some(context),
                )
                .await?;
            }
            Ok::<_, String>(line)
        }
        .await;
        match result {
            Ok(line) => {
                lines.push(
                    line.strip_suffix("\nlive: run passed")
                        .unwrap_or(&line)
                        .to_owned(),
                );
            }
            Err(error) => {
                lines.push(format!("{name}: fail ({error})"));
                return Err(lines.join("\n"));
            }
        }
    }
    lines.push("live: run passed".into());
    Ok(lines.join("\n"))
}

pub async fn offline(private_uri: &str) -> Result<(), String> {
    offline_user(private_uri, crate::live::ESTATE_OWNER).await
}

pub(super) async fn offline_user(private_uri: &str, user: &str) -> Result<(), String> {
    await_settled(private_uri, user).await
}

/// Wait until GridUser is offline and Presence has no session, or fail with
/// the last state. The login is the caller's; this function never logs in.
/// Both reads use Robust's private proxy.
pub async fn await_settled(private_uri: &str, user: &str) -> Result<(), String> {
    settle_services(private_uri, private_uri, user).await
}

/// Same settle as [`await_settled`], with GridUser read from `griduser_uri`.
/// `--rust griduser` drops Robust's handler, so that read goes to Ferroan.
/// Presence stays on Robust's private proxy (`presence_uri`).
pub async fn settle_services(
    presence_uri: &str,
    griduser_uri: &str,
    user: &str,
) -> Result<(), String> {
    settle_services_within(
        presence_uri,
        griduser_uri,
        user,
        SettleBound::Window(SERVICE_DEADLINE),
        None,
    )
    .await
}

/// What the settle that follows a run knows about the run (Q808): the
/// sessions the run's logins issued, and the run directory whose captures
/// hold the presence calls. A settle may clear one Presence row per user the
/// service still reports once the run's logout has answered. Q974 dropped the
/// run-kind branch that kept a Ferroan-region run out of it: the row a
/// Ferroan run leaves is the service's own order and not the region's
/// (TB482), and the recovery was always keyed on which sessions this run
/// logged in, never on who ran the region.
pub struct SettleContext {
    /// The run's shared session ledger, fed by every bot login.
    pub ledger: std::sync::Arc<ferroan_bot::session_ledger::SessionLedger>,
    /// The run directory whose captures hold the presence calls (Q974), so a
    /// settle that fails can say what the service was asked and when. `None`
    /// for a test and for a caller with no run directory; the settle error then
    /// carries the state it observed and nothing else.
    pub directory: Option<std::path::PathBuf>,
}

/// [`settle_services`] for the settle that follows a run (Q808). At the
/// deadline, a run whose user is offline with only the Presence row left
/// clears that one session through the service's own `LogoutAgent` form,
/// verifies the row is gone and goes on, printing what it cleared. A
/// GridUser that is not offline, a row that does not clear, a session this
/// run did not log in, and a second leftover for the same user all stay
/// failures. The run's home region is not among them (Q974).
pub async fn settle_services_after_run(
    presence_uri: &str,
    griduser_uri: &str,
    user: &str,
    context: &SettleContext,
) -> Result<(), String> {
    settle_services_within(
        presence_uri,
        griduser_uri,
        user,
        SettleBound::Window(SERVICE_DEADLINE),
        Some(context),
    )
    .await
}

/// What bounds one settle loop, and in what (Q940).
///
/// A run against real services bounds itself with a wall-clock window: the
/// services it waits for are processes and the wait is theirs. A test that wants
/// the loop to give up on a state it can already see bounds itself with a count
/// of polls instead. Under a wall-clock window a loaded host can spend the whole
/// window on the first post, and the loop then answers with the transport error
/// rather than with the state it observed, so the test's outcome depends on how
/// much processor time the host gave the probe instead of on what the loop
/// found. A count does not: the probe gets the product's own deadline to answer
/// in, and the loop stops after the counted polls whatever the clock did.
///
/// A count never reaches the comparison production expires through, though, so a
/// test that wants *that* comparison witnessed takes the window and runs the
/// loop on the runtime's own paused clock: the sleeps between polls are then the
/// only thing that moves the clock, the window is spent by the loop and not by
/// the host, and the polls it buys are answered inside those sleeps however slow
/// the host is.
#[derive(Clone, Copy)]
pub(crate) enum SettleBound {
    /// A wall-clock window of this length, opened when the loop starts.
    Window(Duration),
    /// This many observed polls of the GridUser and Presence pair.
    ///
    /// Only a test constructs this one, so it is gated with them. A variant no
    /// build without `cfg(test)` reaches is dead code, and this crate gates an
    /// item its own tests use rather than allowing that warning.
    #[cfg(test)]
    Polls(u32),
}

/// One settle loop's bound, once it has opened.
enum SettleLimit {
    /// Give up at this instant.
    At(tokio::time::Instant),
    /// Give up once this many polls of the pair have been observed. The count
    /// lives in the bound and not beside the loop, so neither build of the
    /// crate carries a counter the other never reads.
    #[cfg(test)]
    After { count: u32, polls: u32 },
}

impl SettleBound {
    /// Open the bound for one loop. A window is measured from the moment the
    /// loop starts, so a caller that settles twice gets the whole window twice.
    fn open(&self) -> SettleLimit {
        match self {
            Self::Window(window) => SettleLimit::At(tokio::time::Instant::now() + *window),
            #[cfg(test)]
            Self::Polls(count) => SettleLimit::After {
                count: *count,
                polls: 0,
            },
        }
    }
}

impl SettleLimit {
    /// Whether the bound is used up.
    fn used_up(&self) -> bool {
        match self {
            Self::At(deadline) => tokio::time::Instant::now() >= *deadline,
            #[cfg(test)]
            Self::After { count, polls } => polls >= count,
        }
    }

    /// Record one poll whose state the loop has observed. A wall-clock bound
    /// counts nothing and keeps the instant it opened at.
    fn poll_observed(&mut self) {
        match self {
            Self::At(_) => {}
            #[cfg(test)]
            Self::After { polls, .. } => *polls += 1,
        }
    }

    /// The instant one poll's probes give up at. A wall-clock bound is its own
    /// settle deadline; a counted bound is not a window at all, so the probe
    /// gets the product's, which is what keeps a slow service a retry rather
    /// than a failure.
    fn probe_until(&self) -> tokio::time::Instant {
        match self {
            Self::At(deadline) => *deadline,
            #[cfg(test)]
            Self::After { .. } => tokio::time::Instant::now() + SERVICE_DEADLINE,
        }
    }
}

/// The polling loop of [`settle_services`] under an explicit [`SettleBound`].
/// The bound-exhaustion tests drive it with a counted bound; production callers
/// get [`SERVICE_DEADLINE`]. `context` is `Some` only for the settle that
/// follows a run (Q808), which may clear one leftover Presence row at the
/// bound.
async fn settle_services_within(
    presence_uri: &str,
    griduser_uri: &str,
    user: &str,
    bound: SettleBound,
    context: Option<&SettleContext>,
) -> Result<(), String> {
    require_principal(user)?;
    // ActivityDetector can finish after LogoutReply; observe bounded eventual
    // service state rather than accepting the viewer acknowledgement as proof.
    let mut limit = bound.open();
    let mut grid_offline = false;
    let mut presence_empty = false;
    loop {
        if limit.used_up() {
            return at_settle_deadline(presence_uri, user, grid_offline, presence_empty, context)
                .await;
        }
        let probe = limit.probe_until();
        let mut grid = fields("getgriduserinfo");
        grid.insert("UserID".into(), Field::Str(user.into()));
        let grid = match post_before(probe, &service_url(griduser_uri, "griduser"), &grid).await {
            Ok(value) => value,
            Err(error) => {
                return Err(format!(
                    "{error}; {}",
                    settle_error(
                        grid_offline,
                        presence_empty,
                        &presence_calls_seen(context, user)
                    )
                ));
            }
        };
        let mut presence = fields("getagents");
        presence.insert("uuids".into(), Field::List(vec![user.into()]));
        let presence =
            match post_before(probe, &service_url(presence_uri, "presence"), &presence).await {
                Ok(value) => value,
                Err(error) => {
                    return Err(format!(
                        "{error}; {}",
                        settle_error(
                            grid_offline,
                            presence_empty,
                            &presence_calls_seen(context, user)
                        )
                    ));
                }
            };
        grid_offline = grid_user_is_offline(&grid);
        presence_empty =
            matches!(presence.get("result"), Some(Field::Str(value)) if value == "null");
        limit.poll_observed();
        if grid_offline && presence_empty {
            return Ok(());
        }
        if limit.used_up() {
            return at_settle_deadline(presence_uri, user, grid_offline, presence_empty, context)
                .await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The deadline the polling loop reached (Q808). With a run context and the
/// last observation "GridUser offline, Presence row left", the lost C#
/// region logout may be recovered; every other state stays the settle
/// failure it was.
async fn at_settle_deadline(
    presence_uri: &str,
    user: &str,
    grid_offline: bool,
    presence_empty: bool,
    context: Option<&SettleContext>,
) -> Result<(), String> {
    let calls = presence_calls_seen(context, user);
    let Some(context) = context.filter(|_| grid_offline && !presence_empty) else {
        return Err(settle_error(grid_offline, presence_empty, &calls));
    };
    match recover_lost_logout(presence_uri, user, context).await {
        Ok(Recovery::Cleared) => Ok(()),
        Ok(Recovery::Kept(reason)) => Err(format!(
            "{}; {reason}",
            settle_error(grid_offline, presence_empty, &calls)
        )),
        Err(error) => Err(format!(
            "{error}; {}",
            settle_error(grid_offline, presence_empty, &calls)
        )),
    }
}

/// What the deadline recovery decided (Q808).
#[derive(Debug)]
enum Recovery {
    /// The lost row is cleared through the service's own `LogoutAgent` form
    /// and verified gone; the settle goes on.
    Cleared,
    /// The run relaxes nothing: the settle fails with this reason beside
    /// the observed state.
    Kept(&'static str),
}

/// A row whose session this run never logged in is not the harness's to
/// clear; neither is a second leftover for a user already recovered.
const RECOVERY_NOT_A_SESSION: &str = "the presence row is not a session this run logged in";
const RECOVERY_ALREADY_USED: &str =
    "the harness already recovered one leftover Presence row for this user this run";

/// How many of one principal's sessions a single recovery probes and clears
/// (Q812, `grid.recovery-candidates`). Q808 cleared the first session whose
/// probe answered a row and posted one `logout`; Q812 keeps to the next when
/// that session's `LogoutAgent` is refused, so one failed settle now posts a
/// probe and a clear per candidate. The ledger holds one entry per login the
/// invocation made — the `all` run logs the settled user in once per scenario
/// — so the bound is on the POSTs one failed settle may make, not on the
/// sessions it saw. The oldest entries past it are not probed, and the drop
/// reports through `ferroan_diag`.
const RECOVERY_CANDIDATES: usize = 64;

/// One row the service answered for a session this run logged the user in
/// with, and the region id it reported for it (Q812).
#[derive(Debug)]
struct ReportedRow {
    session_id: uuid::Uuid,
    region_id: String,
}

/// Clear the one Presence row a logout left behind (Q808), keeping to the
/// next session when the service refuses one (Q812). The pin answers
/// `GetAgents` without the session id (`PresenceInfo.ToKeyValuePairs`
/// carries `UserID` and `RegionID` only, `IPresenceService.cs` 49-57 at
/// Pin10), so the leftover row is named by probing each session this run
/// logged the user in with, newest first: the pin's next login deletes the
/// previous row (`PresenceService.cs` 60-77), so at most one can be left.
/// The clear is the connector's own POST (`PresenceServicesConnector.cs`
/// 124-161): `METHOD=logout` with the `SessionID`, which the service answers
/// `Success`, or `Failure` exactly when the row is already absent
/// (`PresenceServerPostHandler.cs` 129-143). The row must then verify gone
/// through the same read the settle uses.
///
/// Q812: the probe and the clear do not read the same state, which is why a
/// refused clear no longer ends the recovery. `GetAgent` answers from the
/// service's process-wide `BySessionCache` and falls back to the store
/// (`PresenceService.cs` 185-202), while `LogoutAgent` returns
/// `m_Database.Delete("SessionID", …)` and consults the caches only to decide
/// whether to drop their own entry (`PresenceService.cs` 102-121, the
/// `if(inCache)` at 114). A session whose store row is gone but whose cache
/// entry lives — which the pin's `LoginAgent` (70-78, deleting by `UserID`
/// under `if(inCache)`) and `LogoutAgent` (114-119, clearing `ByUserCache`
/// only when `BySessionCache` still had the session) can each leave behind,
/// and which `GetAgents` then promotes into the other cache (212-213 and
/// 227-228) with a fresh `EXPIREMS` — therefore answers a row and refuses to
/// be cleared.
///
/// A refusal is not the end of the recovery either, because the same call
/// that refuses it is the call that clears it. The probe above answered the
/// row and so made `inCache` true: `GetAgent` re-adds its hit to both caches
/// before it returns (193-194), and `ExpiringCacheOS.TryGetValue` does not
/// apply the 300000 ms expiry (`Source/OpenSim.Framework/ExpiringCacheOS.cs`
/// 286-293), so the entry the probe added is `inCache` for the logout that
/// follows it. `LogoutAgent` then removes this session's entry and the user's
/// entry with it (113-119) whether or not the delete found a row — and the
/// delete finds nothing exactly when the entry was store-less, which is the
/// row this walk is about. So the harness's own probe-then-clear pair is what
/// removes a store-less entry, and the row it reported can already be gone by
/// the time the walk reads it back.
///
/// That is why every clear the walk posts is verified with the settle's own
/// `getagents` read, refused or not: `null` is the state the settle's
/// predicate wants (`settle_services_within` polls the same form) and the run
/// goes on, while a reply that still carries a row means some other row is
/// visible and the walk stands — on to the next session this run logged the
/// user in with. Q808 stopped at the first match and failed the run; this
/// walks the rest of the run's own sessions and clears the first that leaves
/// the service reporting no row. Nothing is relaxed: a session this run did
/// not log in is still not the harness's to clear, and when no session the
/// walk probed left the service without a row the settle still fails — now
/// with the evidence that says whose row the service is holding
/// ([`leftover_readout`]).
async fn recover_lost_logout(
    presence_uri: &str,
    user: &str,
    context: &SettleContext,
) -> Result<Recovery, String> {
    let principal =
        uuid::Uuid::parse_str(user).map_err(|_| "the login principal is not a uuid".to_string())?;
    if !context.ledger.recovery_available(principal) {
        return Ok(Recovery::Kept(RECOVERY_ALREADY_USED));
    }
    let deadline = tokio::time::Instant::now() + RECOVERY_WINDOW;
    let issues = context.ledger.sessions_with_times_for(principal);
    report_dropped_candidates(issues.len());
    // The window the walk probes, newest first. The failure's readout prints
    // these sessions and no others, so the evidence it carries is bounded by
    // the same count as the POSTs it describes (`grid.recovery-candidates`)
    // and a ledger the invocation could grow does not grow the error text.
    let probed: Vec<ferroan_bot::session_ledger::SessionIssue> = issues
        .iter()
        .rev()
        .take(RECOVERY_CANDIDATES)
        .copied()
        .collect();
    let mut reported: Vec<ReportedRow> = Vec::new();
    for issue in probed.iter() {
        let session_id = issue.session_id;
        let Some(region_id) = reported_region(deadline, presence_uri, user, session_id).await?
        else {
            continue;
        };
        reported.push(ReportedRow {
            session_id,
            region_id,
        });
        let mut form = fields("logout");
        form.insert("SessionID".into(), Field::Str(session_id.to_string()));
        let reply = post_before(deadline, &service_url(presence_uri, "presence"), &form).await?;
        let refused = !matches!(
            reply.get("result"),
            Some(Field::Str(value)) if value.eq_ignore_ascii_case("success")
        );
        // The verification read runs after every clear the walk posts, not
        // only after one the service answered `Success` for: a refused
        // `LogoutAgent` is the store's verdict that it deleted no row, and the
        // same call dropped the caches' entries anyway (113-119), so the row
        // the probe above reported may already be gone.
        if !presence_reports_no_row(deadline, presence_uri, user).await? {
            if refused {
                // The service still reports a row for this user and it is not
                // this session's, so the walk goes on rather than failing the
                // run here.
                continue;
            }
            return Err(format!(
                "the Presence row is still there after the service's LogoutAgent answered Success{}",
                leftover_readout(user, &reported, &probed, issues.len())
            ));
        }
        context.ledger.mark_recovered(principal, session_id);
        return Ok(Recovery::Cleared);
    }
    if reported.is_empty() {
        return Ok(Recovery::Kept(RECOVERY_NOT_A_SESSION));
    }
    Err(format!(
        "the Presence service refused the harness's LogoutAgent for the leftover row{}",
        leftover_readout(user, &reported, &probed, issues.len())
    ))
}

/// The region id the service reports for one session, or `None` when it
/// answers no row for it or answers a row for another user.
async fn reported_region(
    deadline: tokio::time::Instant,
    presence_uri: &str,
    user: &str,
    session_id: uuid::Uuid,
) -> Result<Option<String>, String> {
    let mut form = fields("getagent");
    form.insert("SessionID".into(), Field::Str(session_id.to_string()));
    let reply = post_before(deadline, &service_url(presence_uri, "presence"), &form).await?;
    let Some(Field::Map(row)) = reply.get("result") else {
        // `null`, `Failure` or anything else is not the leftover row.
        return Ok(None);
    };
    if !matches!(row.get("UserID"), Some(Field::Str(value)) if value == user) {
        return Ok(None);
    }
    Ok(Some(match row.get("RegionID") {
        Some(Field::Str(value)) => value.clone(),
        _ => "not reported".to_string(),
    }))
}

/// Whether the service reports no Presence row for `user` — the settle's own
/// predicate, which [`settle_services_within`] polls every 100 ms and which
/// Q812's recovery reads back after every clear it posts. A reply that is
/// neither the pin's `null` nor a row is not "gone": the `Failure`
/// `PresenceServerPostHandler.GetAgents` answers for a request it could not
/// read at Pin10 (207-224), and a document the parser swallows into an empty
/// map with no `result` in it, both read as a row still being there. What
/// [`recover_lost_logout`] does next follows the clear it had just posted. A
/// refused clear sends the walk on to the next session this run logged the
/// user in with and, with nothing left to probe, the settle fails rather than
/// relaxing; a clear the service answered `Success` for fails where it stands,
/// which is Q808's boundary and not one this row moves.
async fn presence_reports_no_row(
    deadline: tokio::time::Instant,
    presence_uri: &str,
    user: &str,
) -> Result<bool, String> {
    let mut form = fields("getagents");
    form.insert("uuids".into(), Field::List(vec![user.into()]));
    let reply = post_before(deadline, &service_url(presence_uri, "presence"), &form).await?;
    Ok(matches!(
        reply.get("result"),
        Some(Field::Str(value)) if value == "null"
    ))
}

/// Report the sessions one recovery did not probe because the ledger holds
/// more than [`RECOVERY_CANDIDATES`] of them (Q812, `grid.recovery-candidates`).
fn report_dropped_candidates(total: usize) {
    let dropped = total.saturating_sub(RECOVERY_CANDIDATES);
    if dropped == 0 {
        return;
    }
    ensure_probe_readout();
    ferroan_diag::hit(&ferroan_diag::Hit {
        id: ferroan_diag::GRID_RECOVERY_CANDIDATES,
        kind: ferroan_diag::Kind::Hard,
        configured: u64::try_from(RECOVERY_CANDIDATES).unwrap_or(u64::MAX),
        observed: u64::try_from(total).unwrap_or(u64::MAX),
        action: ferroan_diag::Action::Drop,
        route: "presence",
        agent_id: None,
    });
}

/// The evidence a settle failure carries when no row this run logged the user
/// in with could be cleared (Q812): every row the service reported for that
/// user during this recovery, then every session the recovery probed — the
/// newest [`RECOVERY_CANDIDATES`] of them, oldest first — with the instant of
/// each login and the count of all of them the ledger holds.
///
/// Both lists come from the window the walk used, so the text is bounded by
/// the same count as the POSTs it describes; the ledger's own length reaches
/// the error only as the total the probed count is read against. Every session
/// id and every instant is of a fixed width, but the region id is not:
/// [`reported_region`] copies the reply's own `RegionID` string unchanged, so
/// the one field taken from a reply is bounded only by `post_once`'s 1 MiB cap
/// on the whole body (`LIMIT`), and up to [`RECOVERY_CANDIDATES`] of those
/// strings can reach one error. `docs/limits/grid.recovery-candidates.md`
/// records that bound rather than a fixed width.
///
/// These session ids are complete, unlike the eight-character prefix
/// [`cleared_line`] prints. That line is printed on a run that passed and
/// reaches the public CI log; this text exists only on a failed one, and an
/// unreadable prefix cannot say whose row the service is holding, which is the
/// one question the failure has to answer. Q974 lets a Ferroan-region run
/// reach a recovery too, so this text is no longer kept out of one by the run
/// kind; what keeps it out of a scanned log is that no scan reads it. The
/// redaction scan (`tools/bot/src/redact_scan.rs`) covers the region log and,
/// under docker, the container's host log dir, and a settle writes to neither
/// -- its error is returned to the harness, which prints it -- and the two
/// scans that do look for a session id (`tools/bot/src/scenario.rs` 2419 and
/// `xtask/src/ferrobot.rs` 771) run inside a bot or Ferrobot session, ahead of
/// every settle. The one that runs after (`xtask/src/grid.rs` 2222) checks
/// passwords only.
fn leftover_readout(
    user: &str,
    reported: &[ReportedRow],
    probed: &[ferroan_bot::session_ledger::SessionIssue],
    total: usize,
) -> String {
    let rows: Vec<String> = reported
        .iter()
        .map(|row| {
            format!(
                "session {} region {} user {}",
                row.session_id, row.region_id, user
            )
        })
        .collect();
    // `probed` is newest first, the order the walk used; the evidence reads
    // oldest first, as the ledger keeps them.
    let logins: Vec<String> = probed
        .iter()
        .rev()
        .map(|issue| {
            format!(
                "session {} at {}",
                issue.session_id,
                chrono::DateTime::<chrono::Utc>::from(issue.issued_at)
                    .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
            )
        })
        .collect();
    format!(
        "; the Presence service reported {} row(s) for the leftover ({}); this run logged {} in {} time(s); the recovery probed the {} newest of them, listed oldest first ({})",
        reported.len(),
        rows.join("; "),
        user,
        total,
        probed.len(),
        logins.join("; ")
    )
}

/// The one login every `xtask` caller uses. A refused or unfinished settle
/// returns before `login_to_simulator` is posted.
pub async fn login_when_settled(
    probe: &str,
    principal: &str,
    http: &reqwest::Client,
    request: &ferroan_bot::login::LoginRequest,
) -> Result<ferroan_bot::login::LoginResponse, String> {
    login_when_settled_within(
        probe,
        principal,
        http,
        request,
        SettleBound::Window(SERVICE_DEADLINE),
    )
    .await
}

/// [`login_when_settled`] with an explicit settle bound. The
/// bound-exhaustion test drives it with a counted bound; production callers
/// get a window of [`SERVICE_DEADLINE`].
async fn login_when_settled_within(
    probe: &str,
    principal: &str,
    http: &reqwest::Client,
    request: &ferroan_bot::login::LoginRequest,
    bound: SettleBound,
) -> Result<ferroan_bot::login::LoginResponse, String> {
    // The settle before a login never recovers (Q808): a row left at this
    // point is from an earlier run or was not cleared, and both stay
    // failures the login must not pass.
    settle_services_within(probe, probe, principal, bound, None).await?;
    ferroan_bot::login(http, request)
        .await
        .map_err(|error| error.to_string())
}

fn require_principal(user: &str) -> Result<(), String> {
    let id =
        uuid::Uuid::parse_str(user).map_err(|_| "the login principal is not a uuid".to_string())?;
    if id.is_nil() {
        return Err("the login principal is nil".to_string());
    }
    Ok(())
}

/// A present row is offline only when `Online` is false. No row is also
/// offline: `GetGridUserInfo` answers `Failure` (`GridUserServerPostHandler`),
/// and the first login has no griduser row until login creates one.
fn grid_user_is_offline(grid: &FieldMap) -> bool {
    match grid.get("result") {
        Some(Field::Map(info)) => matches!(
            info.get("Online"),
            Some(Field::Str(value)) if value.eq_ignore_ascii_case("false")
        ),
        Some(Field::Str(value)) if value == "Failure" || value == "null" => true,
        _ => false,
    }
}

/// The settle failure, and beside it the presence calls the run's proxies saw
/// (Q974). `calls` is [`presence_calls_seen`]'s readout, and is empty when the
/// run bound no presence capture: the line then stays the state it observed and
/// says nothing it cannot stand behind.
fn settle_error(grid_offline: bool, presence_empty: bool, calls: &str) -> String {
    let mut message = format!(
        "logout service state did not settle: GridUser offline={grid_offline}, Presence empty={presence_empty}"
    );
    if !calls.is_empty() {
        message.push_str("; ");
        message.push_str(calls);
    }
    message
}

/// The presence calls this run's proxies saw, read from its capture when the
/// context names a run directory (Q974). An empty string means the run bound no
/// presence capture; a capture that cannot be read says so in the line rather
/// than failing the settle a second time.
///
/// `user` is the one this settle was waiting for, and the readout marks every
/// batch that holds it at any position: one `getagents` can read several users
/// in a single form (`PresenceServerPostHandler.cs` 218-226, `PresenceService.cs`
/// 208), and the line prints the first of them alone.
fn presence_calls_seen(context: Option<&SettleContext>, user: &str) -> String {
    match context.and_then(|context| context.directory.as_deref()) {
        Some(directory) => super::login_capture::presence_call_readout(directory, Some(user)),
        None => String::new(),
    }
}

/// The report lines for the cleared rows taken from the ledger (Q808): one
/// line per leftover Presence row the harness cleared. The invocation's
/// report drains the ledger once through [`recovery_readout`]; a test also
/// reads the rows back this way.
pub fn cleared_lines(ledger: &ferroan_bot::session_ledger::SessionLedger) -> Vec<String> {
    ledger.drain_cleared().iter().map(cleared_line).collect()
}

/// The summary line when the run recovered at least one leftover Presence
/// row (Q808); `None` when it recovered none. The count is the invocation's
/// ledger's, so a second bot run counts with the first. Q974 dropped the
/// "lost C# region POST" this used to name: a Ferroan-region run now reaches
/// the recovery too, and there the row is the service's order and not a
/// region POST that went missing (TB482). The ledger carries no run kind to
/// word it from, and the cause is not the ledger's to know.
pub fn recovery_summary(ledger: &ferroan_bot::session_ledger::SessionLedger) -> Option<String> {
    let count = ledger.recovered_count();
    (count > 0).then(|| format!("presence logouts recovered from a leftover row: {count}"))
}

/// The recovery readout the invocation's report ends with (Q808): every
/// cleared row's naming line the shared ledger still holds — including one
/// a second bot run recorded, whose own report lines its caller may replace
/// — then the summary count that reconciles with them. Both the success and
/// the failure report end with it, so a counted recovery always has its
/// line beside it.
pub fn recovery_readout(ledger: &ferroan_bot::session_ledger::SessionLedger) -> Vec<String> {
    let mut lines = cleared_lines(ledger);
    if let Some(summary) = recovery_summary(ledger) {
        lines.push(summary);
    }
    lines
}

/// One report line naming a leftover Presence row the harness cleared
/// (Q808). The session id is a credential — `tools/bot/src/login.rs` keeps
/// it out of `LoginResponse`'s `Debug` — so the line carries a prefix of it
/// only; the run's private directory holds the rest.
fn cleared_line(cleared: &ferroan_bot::session_ledger::ClearedPresence) -> String {
    let tag: String = cleared.session_id.to_string().chars().take(8).collect();
    format!(
        "harness: cleared the leftover presence row for {} (session {tag}...): the service's own LogoutAgent form removed it and the row is verified gone",
        account_name(cleared.principal)
    )
}

fn account_name(principal: uuid::Uuid) -> &'static str {
    if principal.to_string() == crate::live::ESTATE_OWNER {
        "Test User"
    } else if principal.to_string() == crate::live::CHAT_USER {
        "Chat Bot"
    } else {
        "the harness account"
    }
}

fn service_url(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    format!("{base}/{path}")
}

fn service_name(url: &str) -> &str {
    match url.rsplit('/').next() {
        Some(name) if !name.is_empty() => name,
        _ => url,
    }
}

fn deadline_error(service: &str, abandoned: u32) -> String {
    let attempts = if abandoned == 1 {
        "1 attempt abandoned".to_owned()
    } else {
        format!("{abandoned} attempts abandoned")
    };
    format!("service-state probe exceeded its deadline ({service}); {attempts}")
}

/// `hit` only reaches a log line when a subscriber is installed. The live
/// probe does not go through `ferroan_log::install`, so this path installs
/// one before the first `probe.service-attempt` hit. A subscriber that is
/// already installed stays.
fn ensure_probe_readout() {
    use std::sync::Once;
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_target(true)
            .with_ansi(false)
            .try_init();
    });
}

fn abandon_attempt(service: &str, waited: Duration) {
    ensure_probe_readout();
    let configured = u64::try_from(SERVICE_ATTEMPT.as_millis()).unwrap_or(u64::MAX);
    let observed = u64::try_from(waited.as_millis()).unwrap_or(u64::MAX);
    ferroan_diag::hit(&ferroan_diag::Hit {
        id: ferroan_diag::PROBE_SERVICE_ATTEMPT,
        kind: ferroan_diag::Kind::Hard,
        configured,
        observed,
        action: ferroan_diag::Action::Delay,
        route: service,
        agent_id: None,
    });
}

/// Post one service-state form. Each attempt waits at most [`SERVICE_ATTEMPT`].
///
/// On Q16c `live services` (run 44963949219) `online` posted through the
/// private capture proxy and that one socket did not return for the whole
/// ten-second deadline. Robust logged no slow HTTP line. Logout then opened
/// a new connection, and GridUser and Presence answered at once. The client
/// timeout used to be that same deadline, so the first unanswered POST failed
/// the step. A timed-out attempt is dropped and retried until `deadline`.
/// A transport or HTTP error is returned as before. The deadline error names
/// how many attempts were abandoned.
async fn post_before(
    deadline: tokio::time::Instant,
    url: &str,
    fields: &FieldMap,
) -> Result<FieldMap, String> {
    let service = service_name(url);
    let mut abandoned = 0u32;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(deadline_error(service, abandoned));
        }
        let bound = SERVICE_ATTEMPT.min(deadline.saturating_duration_since(now));
        let started = tokio::time::Instant::now();
        match tokio::time::timeout(bound, post_once(url, fields)).await {
            Ok(result) => return result,
            Err(_elapsed) => {
                abandon_attempt(service, started.elapsed());
                abandoned = abandoned.saturating_add(1);
                if tokio::time::Instant::now() >= deadline {
                    return Err(deadline_error(service, abandoned));
                }
            }
        }
    }
}

async fn post_once(url: &str, fields: &FieldMap) -> Result<FieldMap, String> {
    // Longer than SERVICE_ATTEMPT so the outer timeout, not this client
    // timeout, is what abandons a stuck socket and retries.
    let client = reqwest::Client::builder()
        .timeout(SERVICE_ATTEMPT + Duration::from_millis(500))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "could not build service-state probe client".to_string())?;
    let body = ferroan_http::build_query_string(fields).map_err(|error| error.to_string())?;
    let mut response = client
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("X-Ferroan-Probe", "harness")
        .body(body)
        .send()
        .await
        .map_err(|_| "service-state probe transport failed".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "service-state probe HTTP status {}",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "service-state probe body failed".to_string())?
    {
        if bytes.len().saturating_add(chunk.len()) > LIMIT {
            return Err("service-state probe response exceeds limit".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| "service-state probe response is not UTF-8".to_string())?;
    ferroan_http::parse_xml_response(text).map_err(|error| error.to_string())
}

fn fields(method: &str) -> FieldMap {
    [("VERSIONMIN", "1"), ("VERSIONMAX", "1"), ("METHOD", method)]
        .into_iter()
        .map(|(key, value)| (key.to_string(), Field::Str(value.to_string())))
        .collect()
}

/// A deliberate query for a fixed nonexistent test session. A dedicated proxy
/// records it separately from CreateAgent's concurrent inventory prefetch.
pub async fn missing_presence(private_uri: &str) -> Result<(), String> {
    let mut request = fields("getagent");
    request.insert(
        "SessionID".into(),
        Field::Str("00000000-0000-4000-8000-000000000004".into()),
    );
    let reply = post_before(
        tokio::time::Instant::now() + SERVICE_DEADLINE,
        &service_url(private_uri, "presence"),
        &request,
    )
    .await?;
    if !matches!(reply.get("result"), Some(Field::Str(value)) if value == "null") {
        return Err("isolated missing-session probe unexpectedly found a Presence".into());
    }
    Ok(())
}

fn cases() -> Result<Vec<(&'static str, &'static str, Value)>, String> {
    let create: Value = serde_json::from_slice(include_bytes!(
        "../../fixtures/region-login/create-agent.request.json"
    ))
    .map_err(|error| error.to_string())?;
    let query: Value = serde_json::from_slice(include_bytes!(
        "../../fixtures/region-login/query-access.request.json"
    ))
    .map_err(|error| error.to_string())?;
    let mut create = create;
    create["destination_uuid"] = json!(crate::live::REGION_UUID);
    create["destination_name"] = json!(super::HOME_NAME);
    let mut missing = create.clone();
    missing["destination_uuid"] = json!("00000000-0000-4000-8000-000000000099");
    missing["destination_name"] = json!("Missing Fixture Region");
    let mut strings = query.clone();
    for field in [
        "simulation_service_supported_min",
        "simulation_service_supported_max",
        "simulation_service_accepted_min",
        "simulation_service_accepted_max",
    ] {
        strings[field] = json!("0.3");
    }
    let mut features = query.clone();
    features["features"] = json!("not an array");
    let mut overlap = query.clone();
    overlap["simulation_service_supported_min"] = json!(2.0);
    overlap["simulation_service_supported_max"] = json!(3.0);
    let mut legacy = query;
    let map = legacy
        .as_object_mut()
        .ok_or("query fixture is not an object")?;
    map.retain(|key, _| !key.starts_with("simulation_service_"));
    legacy["my_version"] = json!("SIMULATION/0.7");
    Ok(vec![
        (CASES[0], "POST", create),
        (CASES[1], "POST", missing),
        (CASES[2], "QUERYACCESS", strings),
        (CASES[3], "QUERYACCESS", features),
        (CASES[4], "QUERYACCESS", overlap),
        (CASES[5], "QUERYACCESS", legacy),
    ])
}

pub async fn probe(home_uri: &str, directory: &Path, ferroan: bool) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())?;
    let mut exchanges = serde_json::Map::new();
    for (name, method, request) in cases()? {
        let path = if method == "POST" {
            format!("/agent/{AGENT}/")
        } else {
            format!("/agent/{AGENT}/{}/", crate::live::REGION_UUID)
        };
        let mut body = serde_json::to_vec(&request).map_err(|error| error.to_string())?;
        let mut builder = client
            .request(
                reqwest::Method::from_bytes(method.as_bytes())
                    .map_err(|error| error.to_string())?,
                format!("{home_uri}{path}"),
            )
            .header("Content-Type", "application/json")
            .header("X-Ferroan-Probe", "harness");
        let encoding = if method == "POST" {
            let mut gzip =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            gzip.write_all(&body).map_err(|error| error.to_string())?;
            body = gzip.finish().map_err(|error| error.to_string())?;
            builder = builder.header("X-Content-Encoding", "gzip");
            "gzip"
        } else {
            ""
        };
        let mut response = builder
            .body(body)
            .send()
            .await
            .map_err(|_| format!("region parity probe {name} transport failed"))?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| format!("region parity probe {name} body failed"))?
        {
            if bytes.len().saturating_add(chunk.len()) > LIMIT {
                return Err(format!("region parity probe {name} exceeds response limit"));
            }
            bytes.extend_from_slice(&chunk);
        }
        let response: Value = serde_json::from_slice(&bytes).map_err(|_| {
            format!("region parity probe {name} did not return JSON (status {status})")
        })?;
        let exchange = json!({"method":method,"path":path,"request":request,"request_content_type":"application/json","request_x_content_encoding":encoding,"status":status,"content_type":content_type,"response":response});
        // All other strings are public fixture inputs or source-defined replies.
        let folded = serde_json::to_string(&exchange)
            .map_err(|error| error.to_string())?
            .replace(crate::live::REGION_UUID, REGION)
            .replace(super::HOME_NAME, "Fixture Region");
        exchanges.insert(
            name.into(),
            serde_json::from_str(&folded).map_err(|error| error.to_string())?,
        );
    }
    let report = write_observation(
        &directory.join("region-parity.json"),
        ferroan,
        json!({"exchanges":exchanges}),
    )?;
    if ferroan {
        let expected = read(&crate::repo_root().join("fixtures/region-parity/exchanges.json"))?;
        if report["exchanges"] != expected["exchanges"] {
            return Err("region parity answers differ from C#; inspect .scratch/live/grid/region-parity.json".into());
        }
    }
    Ok(format!(
        "region parity: {} captured HTTP answers {}",
        CASES.len(),
        if ferroan {
            "match C#"
        } else {
            "recorded from C#"
        }
    ))
}

fn read(path: &Path) -> Result<Value, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() > LIMIT {
        return Err("region parity report exceeds limit".into());
    }
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn write_observation(path: &Path, ferroan: bool, mut report: Value) -> Result<Value, String> {
    report["source"] = json!(if ferroan { "ferroan" } else { "csharp" });
    report["revision"] = json!(crate::live::read_pin()?);
    fs::write(
        path,
        serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(report)
}

fn require_csharp_revision(report: &Value, pin: &str) -> Result<(), String> {
    if report["source"] != "csharp" || report["revision"] != pin {
        return Err(format!("fixture requires a C# observation at {pin}"));
    }
    Ok(())
}

pub fn generate(directory: &Path) -> Result<String, String> {
    let pin = crate::live::read_pin()?;
    let mut report = read(&directory.join("region-parity.json"))?;
    require_csharp_revision(&report, &pin)?;
    if report["exchanges"].as_object().is_none_or(|exchanges| {
        exchanges.len() != CASES.len() || CASES.iter().any(|case| !exchanges.contains_key(*case))
    }) {
        return Err("region parity capture is incomplete".into());
    }
    // The probe writes `source` itself. The C#-only proof is the pinned channel
    // on this directory's login circuit, the same marker login fixtures require.
    let provenance = crate::arrival_fixtures::csharp_provenance(
        &super::login_capture::records(&directory.join("capture-udp.cap"))?,
        &pin,
    )?;
    report["provenance"] = provenance;
    report["services"] = super::login_capture::service_exchanges(directory)?;
    let target = crate::repo_root().join("fixtures/region-parity");
    fs::create_dir_all(&target).map_err(|error| error.to_string())?;
    fs::write(
        target.join("exchanges.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
        ),
    )
    .map_err(|error| error.to_string())?;
    Ok("region parity fixtures: six C# HTTP answers captured".into())
}

/// The stored row of the **first** login against the `setposition` form that
/// login sent (Q833).
///
/// Every C# login run logs in twice, so the run directory holds both legs'
/// snapshots and the live `root-arrival-online.json` holds the *second*
/// observation beside a private capture with two `setposition` records — which
/// `login_capture::verify_login_set_position` refuses as ambiguous. Naming the
/// first leg's two files is what keeps this check reading the login it is about.
pub(super) fn verify_csharp_first_login(directory: &Path) -> Result<(), String> {
    verify_csharp_login_files(
        &directory.join("root-arrival-online-first.json"),
        &directory.join("proxy-robust-private-first.cap"),
    )
}

/// The position check for a run whose GridUser service moved to
/// `ferroan-robust` (Q36g2).
///
/// The region posts `setposition` at `GridUserServerURI`, which that run
/// rewrites to the Rust listener, and no proxy of the run sits in front of
/// it — so the request side [`verify_csharp_login_files`] compares is not on
/// Robust's private proxy and the capture check has nothing to read. The two
/// witnesses the run does capture are compared instead: `arrival_position`
/// is the position the bot observed over UDP on the circuit the login
/// opened, and `last_position` is the row the grid-user service holds for
/// that principal, read after the arrival settled. They are the same claim
/// the capture check makes — what the region stored is what the region
/// sent — witnessed from the two ends instead of from one, and a run that
/// sends a position the service does not hold reddens it.
///
/// The two are compared with [`position_matches`] and not for equality, so
/// this check is no stricter than the settle that wrote the file: the pin
/// samples `AbsolutePosition` twice on one login and the row can hold a Z the
/// arrival does not, by less than [`LOGIN_Z_STEP`], on a C# region. The report
/// line says which of the two arms answered, because a run whose Z matched
/// exactly and a run whose Z differed by a ground correction are different
/// observations and a reader must not take one for the other.
///
/// The caller names the first login's snapshot, because the relog appends
/// another report and rewrites `root-arrival-online.json`; since Q833 every
/// C# login run keeps one, `--rust avatar` included.
pub(super) fn verify_rust_login_position(online_path: &Path) -> Result<String, String> {
    let online = read(online_path)?;
    let stored: [f32; 3] = serde_json::from_value(online["last_position"].clone())
        .map_err(|e| format!("invalid observed GridUser LastPosition: {e}"))?;
    let arrived: [f32; 3] = serde_json::from_value(online["arrival_position"].clone())
        .map_err(|e| format!("invalid observed arrival position: {e}"))?;
    if !position_matches(stored, arrived, false) {
        return Err(format!(
            "GridUser LastPosition {stored:?} differs from the observed arrival {arrived:?}"
        ));
    }
    Ok(if stored == arrived {
        "login position: GridUser LastPosition equals the observed arrival on all three axes; the region's setposition goes to the Rust listener, which this run does not proxy".to_string()
    } else {
        format!(
            "login position: GridUser LastPosition {stored:?} matches the observed arrival {arrived:?} on XY and within the {LOGIN_Z_STEP} m vertical step the pin's two AbsolutePosition samples allow; the region's setposition goes to the Rust listener, which this run does not proxy"
        )
    })
}

/// `setposition` from one capture against one saved GridUser observation.
/// Both files are the first login's snapshots, because the relog appends
/// another `setposition` to the live capture and rewrites the live online
/// file; [`verify_csharp_first_login`] names the pair.
pub(super) fn verify_csharp_login_files(
    online_path: &Path,
    capture_path: &Path,
) -> Result<(), String> {
    let online = read(online_path)?;
    let records = super::login_capture::records(capture_path)?;
    let stored: [f32; 3] = serde_json::from_value(online["last_position"].clone())
        .map_err(|e| format!("invalid observed GridUser LastPosition: {e}"))?;
    super::login_capture::verify_login_set_position(&records, stored)
}

/// The physics selection a C# run directory's own region ini carries.
///
/// The fixture's blocks are named by the regime they were captured in, and the
/// name is read back out of the run and not taken on trust from the command
/// line: the harness wrote the key ([`Physics::csharp_startup_lines`]), the
/// region read it, and an extractor that took the regime from its own argument
/// could label a Jolt run's observations as a no-module run's, after which the
/// gate would compare a Ferroan run against numbers no C# region produced.
fn regime_of(directory: &Path) -> Result<Physics, String> {
    let path = directory.join("home/config/RegionServer.ini");
    // The run directory is named on the command line, so the size of what it
    // holds is not. The ini is read under the bound [`read`] puts on this
    // extractor's JSON reports, and a file past that bound is refused for its
    // own size and not reported as a file the run directory does not carry.
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| {
            format!(
                "the root-arrival extractor reads a C# run directory, and {} carries no region ini to read a physics selection from: {error}",
                directory.display()
            )
        })?;
    if bytes.len() > LIMIT {
        return Err(format!(
            "{} carries a region ini past the root-arrival extractor's {LIMIT}-byte bound",
            directory.display()
        ));
    }
    let text = String::from_utf8(bytes).map_err(|error| {
        format!(
            "{} carries a region ini that is not UTF-8: {error}",
            directory.display()
        )
    })?;
    let mut startup = false;
    let mut selected = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[') {
            startup = section.trim_end_matches(']') == "Startup";
            continue;
        }
        if !startup || line.starts_with([';', '#']) {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "physics"
        {
            selected = Some(value.trim().to_ascii_lowercase());
        }
    }
    match selected.as_deref() {
        None => Ok(Physics::Shipped),
        Some("jolt") => Ok(Physics::Jolt),
        Some("basicphysics") => Ok(Physics::Basic),
        Some(other) => Err(format!(
            "the run directory's region ini selects a physics module this extractor does not name: {other}"
        )),
    }
}

/// One run directory's two online observations and the first leg's arrival
/// marker, each observation verified against the pin, the private capture and
/// the `AgentMovementComplete` its own leg sent.
///
/// The C# login run logs in twice, so the directory holds two snapshots and not
/// the live file the second login overwrote.
fn observations(directory: &Path, pin: &str) -> Result<([Value; 2], Value), String> {
    let first = read(&directory.join("root-arrival-online-first.json"))?;
    let second = read(&directory.join("root-arrival-online-second.json"))?;
    require_csharp_revision(&first, pin)?;
    require_csharp_revision(&second, pin)?;
    verify_csharp_first_login(directory)?;
    let marker = super::login_capture::root_arrival_marker(directory, pin, 0)?;
    check_csharp_arrival(&marker, &first, "first")?;
    let relog = super::login_capture::root_arrival_marker(directory, pin, 1)?;
    check_csharp_arrival(&relog, &second, "second")?;
    Ok(([first, second], marker))
}

/// The root-arrival fixture: one file holding the two C# HTTP exchanges and one
/// pair of online observations per physics regime, so that a Ferroan run of any
/// regime reads a capture taken in a region configured as that run is (Q833).
///
/// Two run directories are therefore required and neither may be ignored: a
/// fixture made from one run describes one regime, and the regimes the pin's own
/// region answers differently are not one observation. The first directory
/// supplies the exchanges and the channel marker as well as its pair, because
/// those are the run the fixture's HTTP form comparison reads. Neither may name
/// no module either: the blocks are named by the regime, and one that named none
/// would be filed under a name the gate reads for no regime.
pub fn generate_root_arrival(
    directory: &Path,
    second_directory: Option<&Path>,
) -> Result<String, String> {
    let pin = crate::live::read_pin()?;
    let Some(second) = second_directory else {
        return Err(
            "root-arrival-fixtures needs two C# run directories: the fixture holds one pair of \
             online observations per physics regime, and the pin's region answers the regimes \
             differently, so it is made from a run that selected Jolt and a run that selected \
             BasicPhysics and not from one run alone"
                .into(),
        );
    };
    let regimes = (regime_of(directory)?, regime_of(second)?);
    if regimes.0 == regimes.1 {
        return Err(format!(
            "both run directories selected {}, and the fixture holds one pair of observations \
             per regime: give one run that selected Jolt and one that selected BasicPhysics",
            regimes.0.label()
        ));
    }
    // A directory whose ini names no module is refused here, before any
    // observation is read and before the fixture is written, because the block
    // name this would file it under is not one the gate reads: the gate looks a
    // pair up by `Physics::fixture_regime`, which answers Jolt or Basic and never
    // Shipped, so a run with no `physics` key would land in `_shipped` blocks
    // nothing reads. The refusal is about the C# side alone and not about what a
    // Ferroan region reads: a C# region whose ini names no module selects no
    // module at all and answers a second-leg Z that is not bit-stable, a third
    // case this fixture does not hold.
    for (root, regime) in [(directory, regimes.0), (second, regimes.1)] {
        if regime != Physics::Shipped {
            continue;
        }
        return Err(format!(
            "{} selects no physics module, and the fixture holds one pair of observation blocks \
             per regime the gate can read: a run whose region ini names no module would be filed \
             under a name no gate reads, so give one run that selected Jolt and one that selected \
             BasicPhysics",
            root.display()
        ));
    }
    let ([first_leg, second_leg], marker) = observations(directory, &pin)?;
    let [other_first_leg, other_second_leg] = observations(second, &pin)?.0;
    // The C# baseline: both exchanges are in the private capture, because a
    // C# run posts them to Robust's own port and binds no presence capture
    // (Q36g2's proxy is a `--region ferroan --rust login` harness only). They
    // are the first login's, which is the exchange `service_exchanges_in`
    // selects out of a capture that now holds both legs'.
    let mut root_arrival = Map::new();
    root_arrival.insert("source".into(), json!("csharp"));
    root_arrival.insert("revision".into(), json!(pin));
    root_arrival.insert("channel_version".into(), marker["channel_version"].clone());
    root_arrival.insert(
        "services".into(),
        super::login_capture::root_arrival_exchanges(directory, None)?,
    );
    let own = regimes.0.fixture_suffix();
    root_arrival.insert(format!("online{own}"), first_leg);
    root_arrival.insert(format!("online_second{own}"), second_leg);
    let other = regimes.1.fixture_suffix();
    root_arrival.insert(format!("online{other}"), other_first_leg);
    root_arrival.insert(format!("online_second{other}"), other_second_leg);
    let target = crate::repo_root().join("fixtures/root-arrival");
    fs::create_dir_all(&target).map_err(|error| error.to_string())?;
    fs::write(
        target.join("exchanges.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&Value::Object(root_arrival))
                .map_err(|error| error.to_string())?
        ),
    )
    .map_err(|error| error.to_string())?;
    Ok(format!(
        "root-arrival fixtures: two C# HTTP exchanges and the online observations of both logins \
         of two runs, {} and {}",
        regimes.0.label(),
        regimes.1.label()
    ))
}

/// One leg's stored observation against the `AgentMovementComplete` the region
/// sent on that leg's circuit.
fn check_csharp_arrival(marker: &Value, online: &Value, leg: &str) -> Result<(), String> {
    for key in ["arrival_position", "arrival_look_at", "arrival_handle"] {
        if marker[key] != online[key] {
            return Err(format!(
                "the {leg} login's {key} does not match the captured C# arrival"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn next_scenario_login_waits_for_griduser_and_presence_to_settle() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let (waiting, held) = tokio::sync::oneshot::channel();
        let (release, released) = tokio::sync::oneshot::channel();
        let service = tokio::spawn(async move {
            let mut waiting = Some(waiting);
            let mut released = Some(released);
            // First only Presence is clear; then only GridUser is offline.
            // The third round is held until the test allows both to settle.
            for index in 0..6 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                loop {
                    let mut bytes = [0; 4096];
                    let n = socket.read(&mut bytes).await.unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&bytes[..n]);
                    let Some(end) = request.windows(4).position(|v| v == b"\r\n\r\n") else {
                        continue;
                    };
                    let headers = std::str::from_utf8(&request[..end]).unwrap();
                    let length: usize = headers
                        .lines()
                        .find_map(|line| {
                            let (key, value) = line.split_once(':')?;
                            key.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse().unwrap())
                        })
                        .unwrap();
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
                let request = String::from_utf8(request).unwrap();
                assert!(request.contains(if index % 2 == 0 {
                    "METHOD=getgriduserinfo"
                } else {
                    "METHOD=getagents"
                }));
                if index == 5 {
                    waiting.take().unwrap().send(()).unwrap();
                    released.take().unwrap().await.unwrap();
                }
                let result = match index {
                    0 => "<result type=\"List\"><Online>True</Online></result>",
                    2 | 4 => "<result type=\"List\"><Online>False</Online></result>",
                    3 => "<result type=\"List\"><UserID>still-present</UserID></result>",
                    _ => "<result>null</result>",
                };
                let body = format!("<ServerResponse>{result}</ServerResponse>");
                socket.write_all(format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
                ).as_bytes()).await.unwrap();
            }
        });
        let logins = Arc::new(Mutex::new(Vec::new()));
        let attempted = logins.clone();
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        let runner = tokio::spawn(async move {
            run_scenarios(
                "all",
                &uri,
                &uri,
                &context,
                SettleBound::Window(SERVICE_DEADLINE),
                |name| {
                    attempted.lock().unwrap().push(name.to_owned());
                    // Each successful scenario includes its strict LogoutReply.
                    // Stop at the next login attempt: no virtual world is needed
                    // to prove the production scenario scheduler's ordering.
                    std::future::ready(if name == "login" {
                        Ok("login: pass\nlive: run passed".into())
                    } else {
                        Err("stopped at next login attempt".into())
                    })
                },
            )
            .await
        });
        tokio::time::timeout(Duration::from_secs(3), held)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(*logins.lock().unwrap(), ["login"]);
        release.send(()).unwrap();
        let result = tokio::time::timeout(Duration::from_secs(3), runner)
            .await
            .unwrap()
            .unwrap();
        assert!(
            result
                .unwrap_err()
                .contains("walk: fail (stopped at next login attempt)")
        );
        assert_eq!(*logins.lock().unwrap(), ["login", "walk"]);
        service.await.unwrap();
    }

    #[tokio::test]
    async fn nil_principal_does_not_log_in() {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        let error = login_when_settled(
            "http://127.0.0.1:9/",
            "00000000-0000-0000-0000-000000000000",
            &http,
            &ferroan_bot::login::LoginRequest {
                login_uri: "http://127.0.0.1:9/".into(),
                username: "Test User".into(),
                password: "unused".into(),
                start: "last".into(),
            },
        )
        .await
        .unwrap_err();
        assert!(error.contains("nil"), "{error}");
    }

    #[tokio::test]
    async fn rust_griduser_settle_reads_griduser_from_its_own_listener() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        async fn serve(
            listener: tokio::net::TcpListener,
            seen: Arc<AtomicUsize>,
            body: &'static str,
        ) {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_http(&mut socket).await;
            if request.contains("METHOD=getgriduserinfo") {
                seen.fetch_add(1, Ordering::SeqCst);
            }
            if request.contains("METHOD=getagents") {
                seen.fetch_add(2, Ordering::SeqCst);
            }
            let bytes = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(bytes.as_bytes()).await.unwrap();
        }

        let grid_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let presence_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let grid_uri = format!("http://{}", grid_listener.local_addr().unwrap());
        let presence_uri = format!("http://{}", presence_listener.local_addr().unwrap());
        let grid_seen = Arc::new(AtomicUsize::new(0));
        let presence_seen = Arc::new(AtomicUsize::new(0));
        let grid_flag = grid_seen.clone();
        let presence_flag = presence_seen.clone();
        let grid = tokio::spawn(async move {
            serve(
                grid_listener,
                grid_flag,
                "<ServerResponse><result>Failure</result></ServerResponse>",
            )
            .await;
        });
        let presence = tokio::spawn(async move {
            serve(
                presence_listener,
                presence_flag,
                "<ServerResponse><result>null</result></ServerResponse>",
            )
            .await;
        });
        settle_services(&presence_uri, &grid_uri, crate::live::ESTATE_OWNER)
            .await
            .unwrap();
        grid.await.unwrap();
        presence.await.unwrap();
        assert_eq!(grid_seen.load(Ordering::SeqCst), 1);
        assert_eq!(presence_seen.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_missing_griduser_row_does_not_block_the_first_login() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let owner = crate::live::ESTATE_OWNER;
        let logins = Arc::new(AtomicUsize::new(0));
        let login_count = logins.clone();
        let service = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_http(&mut socket).await;
                if request.contains("login_to_simulator") {
                    login_count.fetch_add(1, Ordering::SeqCst);
                    socket
                        .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await
                        .unwrap();
                    break;
                }
                assert!(request.contains(owner), "probe omitted the asset account");
                let body = if request.contains("METHOD=getgriduserinfo") {
                    "<ServerResponse><result>Failure</result></ServerResponse>"
                } else {
                    "<ServerResponse><result>null</result></ServerResponse>"
                };
                let bytes = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(bytes.as_bytes()).await.unwrap();
            }
        });
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let started = tokio::time::Instant::now();
        let result = login_when_settled(
            &uri,
            owner,
            &http,
            &ferroan_bot::login::LoginRequest {
                login_uri: format!("{uri}/"),
                username: "Test User".into(),
                password: "unused".into(),
                start: "last".into(),
            },
        )
        .await;
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(result.is_err(), "the fake login reply is not a session");
        assert_eq!(logins.load(Ordering::SeqCst), 1);
        service.await.unwrap();
    }

    #[tokio::test]
    async fn asset_login_waits_while_presence_is_held() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let owner = crate::live::ESTATE_OWNER;
        let released = Arc::new(AtomicBool::new(false));
        let logins = Arc::new(AtomicUsize::new(0));
        let (waiting, held) = tokio::sync::oneshot::channel();
        let release_flag = released.clone();
        let login_count = logins.clone();
        let service = tokio::spawn(async move {
            let mut waiting = Some(waiting);
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_http(&mut socket).await;
                if request.contains("login_to_simulator") {
                    assert!(
                        release_flag.load(Ordering::SeqCst),
                        "login_to_simulator was posted while Presence was held"
                    );
                    login_count.fetch_add(1, Ordering::SeqCst);
                    socket
                        .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await
                        .unwrap();
                    break;
                }
                assert!(request.contains(owner), "probe omitted the asset account");
                let grid = request.contains("METHOD=getgriduserinfo");
                let held_presence = !release_flag.load(Ordering::SeqCst);
                if !grid
                    && held_presence
                    && let Some(sender) = waiting.take()
                {
                    sender.send(()).unwrap();
                }
                let result = if grid {
                    "<result type=\"List\"><Online>False</Online></result>"
                } else if held_presence {
                    "<result type=\"List\"><UserID>held</UserID></result>"
                } else {
                    "<result>null</result>"
                };
                let body = format!("<ServerResponse>{result}</ServerResponse>");
                let bytes = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(bytes.as_bytes()).await.unwrap();
            }
        });
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let login_uri = format!("{uri}/");
        let probe = uri.clone();
        let runner = tokio::spawn(async move {
            login_when_settled(
                &probe,
                owner,
                &http,
                &ferroan_bot::login::LoginRequest {
                    login_uri,
                    username: "Test User".into(),
                    password: "unused".into(),
                    start: "last".into(),
                },
            )
            .await
        });
        tokio::time::timeout(Duration::from_secs(3), held)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(logins.load(Ordering::SeqCst), 0);
        released.store(true, Ordering::SeqCst);
        let result = tokio::time::timeout(Duration::from_secs(3), runner)
            .await
            .unwrap()
            .unwrap();
        assert!(result.is_err(), "the fake login reply is not a session");
        assert_eq!(logins.load(Ordering::SeqCst), 1);
        service.await.unwrap();
    }

    #[tokio::test]
    async fn login_is_not_attempted_when_the_presence_bound_runs_out() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let owner = crate::live::ESTATE_OWNER;
        let logins = Arc::new(AtomicUsize::new(0));
        let login_count = logins.clone();
        let service = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let request = read_http(&mut socket).await;
                if request.contains("login_to_simulator") {
                    login_count.fetch_add(1, Ordering::SeqCst);
                    let _ = socket
                        .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    continue;
                }
                assert!(request.contains(owner), "probe omitted the asset account");
                let grid = request.contains("METHOD=getgriduserinfo");
                let result = if grid {
                    "<result type=\"List\"><Online>True</Online></result>"
                } else {
                    "<result type=\"List\"><UserID>held</UserID></result>"
                };
                let body = format!("<ServerResponse>{result}</ServerResponse>");
                let bytes = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(bytes.as_bytes()).await;
            }
        });
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        // The production bound is a window of `SERVICE_DEADLINE`; the test
        // drives the same loop with one poll, so the exhaustion path is the
        // state the loop observed and not however fast the host was (Q940).
        let error = login_when_settled_within(
            &uri,
            owner,
            &http,
            &ferroan_bot::login::LoginRequest {
                login_uri: format!("{uri}/"),
                username: "Test User".into(),
                password: "unused".into(),
                start: "last".into(),
            },
            SettleBound::Polls(1),
        )
        .await
        .unwrap_err();
        assert!(error.contains("GridUser offline=false"), "{error}");
        assert!(error.contains("Presence empty=false"), "{error}");
        assert_eq!(logins.load(Ordering::SeqCst), 0);
        service.abort();
    }

    #[test]
    fn online_probe_requires_current_identity_region_exact_position_and_live_state() {
        let fixture: Value =
            serde_json::from_slice(include_bytes!("../../fixtures/root-arrival/exchanges.json"))
                .unwrap();
        let form = ferroan_http::parse_query_string(
            fixture["services"]["griduser-setposition"]["request"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        let Field::Str(position) = &form["Position"] else {
            panic!("fixture position");
        };
        // The f32 the fixture's own form spells `26.06`, asserted against that
        // form and not only written beside it: a regenerated capture which moves
        // the position reddens here, and a transcription of it would pass.
        let centre = [128.0, 128.0, f32::from_bits(0x41d0_7ae1)];
        assert_eq!(vector(position), Some(centre), "the fixture's own position");
        let arrival = ferroan_bot::scenario::RootArrival {
            agent_id: uuid::Uuid::parse_str(AGENT).unwrap(),
            session_id: uuid::Uuid::from_u128(4),
            region_id: uuid::Uuid::parse_str(REGION).unwrap(),
            position: centre,
            look_at: [0.99, 0.042, 0.0],
            region_handle: 1_099_511_628_032_000,
        };
        let grid: FieldMap = [
            ("UserID", AGENT),
            ("LastRegionID", REGION),
            ("Online", "True"),
            ("LastPosition", position),
            ("LastLookAt", "<0, 0, 0>"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), Field::Str(v.into())))
        .collect();
        let presence: FieldMap = [("UserID", AGENT), ("RegionID", REGION)]
            .into_iter()
            .map(|(k, v)| (k.into(), Field::Str(v.into())))
            .collect();
        assert!(online_matches(&grid, &presence, &arrival, true));
        for (key, value) in [
            ("UserID", "wrong"),
            ("LastRegionID", "00000000-0000-0000-0000-000000000000"),
            ("Online", "False"),
            ("LastPosition", "<128, 128, 26.05>"),
            ("LastLookAt", "<0.99, 0.042, 0>"),
        ] {
            let mut stale = grid.clone();
            stale.insert(key.into(), Field::Str(value.into()));
            assert!(!online_matches(&stale, &presence, &arrival, true), "{key}");
        }
        for key in ["UserID", "RegionID"] {
            let mut wrong = presence.clone();
            wrong.insert(key.into(), Field::Str("wrong".into()));
            assert!(!online_matches(&grid, &wrong, &arrival, true));
        }
        // Delay the C# setposition request by 220 ms and physics moves the
        // viewer to 26.023798 while GridUser correctly retains the fixture's
        // 26.06: inside the pin's own vertical step, so the C# arm takes it and
        // the Ferroan arm, which reports and sends one position, does not.
        let mut later = arrival;
        later.position[2] = 26.023798;
        assert!(online_matches(&grid, &presence, &later, false));
        assert!(!online_matches(&grid, &presence, &later, true));
        later.position[0] += 0.01;
        assert!(!online_matches(&grid, &presence, &later, false));
        later.position = [128.0, 128.0, 28.0];
        assert!(!online_matches(&grid, &presence, &later, false));
        for invalid in ["128, 128, 0", "<0, 0>", "<0, 0, 0, 1>", "<NaN, 0, 0>"] {
            assert!(vector(invalid).is_none());
        }
        assert_eq!(
            fixture["online"]["last_position"],
            fixture["online"]["arrival_position"]
        );
        assert_ne!(
            fixture["online"]["last_look_at"],
            fixture["online"]["arrival_look_at"]
        );
        // Q833: the fixture holds both logins of one C# run, and the two legs are
        // not one observation written twice. The second arrives at the row the
        // first one's logout left, so it differs from the first laterally and
        // vertically while carrying the same look and the same handle. A fixture
        // that repeated one block, or that held the same triple for both legs,
        // would let a comparison of the second login against the first pass.
        assert_eq!(
            fixture["online_second"]["last_position"],
            fixture["online_second"]["arrival_position"]
        );
        assert_ne!(
            fixture["online"]["last_position"],
            fixture["online_second"]["last_position"]
        );
        assert_eq!(
            fixture["online"]["arrival_look_at"],
            fixture["online_second"]["arrival_look_at"]
        );
        assert_eq!(
            fixture["online"]["arrival_handle"],
            fixture["online_second"]["arrival_handle"]
        );
        assert_eq!(
            fixture["online"]["revision"],
            fixture["online_second"]["revision"]
        );
    }

    /// Q833: the comparison a Ferroan login makes, offline over the committed
    /// fixture. What passes is each leg's own observation read against its own
    /// block in its own regime; every refusal below is a wrong implementation,
    /// and each names the axis, the key or the regime it reddens on.
    #[test]
    fn the_two_legs_are_read_against_their_own_blocks_in_every_regime_on_three_axes() {
        let fixture: Value =
            serde_json::from_slice(include_bytes!("../../fixtures/root-arrival/exchanges.json"))
                .unwrap();
        let first = fixture["online"].clone();
        let second = fixture["online_second"].clone();
        let basic_first = fixture["online_basic"].clone();
        let basic_second = fixture["online_second_basic"].clone();
        // The block is selected from the committed fixture and not handed to the
        // comparison, so a read that always took one block — or the first one's —
        // reddens here and not only in the refusals below.
        assert_eq!(
            arrival_block(&fixture, LoginLeg::Second, Physics::Jolt).unwrap(),
            &second
        );
        assert_ne!(first["last_position"], second["last_position"]);
        // The regime is read and not assumed. The two captures in one file are
        // different observations of two regions, and no block serves for both.
        assert_eq!(
            arrival_block(&fixture, LoginLeg::Second, Physics::Basic).unwrap(),
            &basic_second
        );
        assert_ne!(basic_first["last_position"], first["last_position"]);
        assert_ne!(basic_second["last_position"], second["last_position"]);
        // Q924: the shipped selection reads the Jolt pair and not the BasicPhysics
        // one, because the harness writes no `physics` key for it, the region
        // inherits `physics = ubODE` from the pin's shipped ini master, and
        // Ferroan has no ubODE and answers that value with the Jolt characters.
        // The fixture holds no no-module pair, and a read that asked for one by
        // name would find none.
        assert_eq!(Physics::Jolt.fixture_regime(), Physics::Jolt);
        assert_eq!(Physics::Basic.fixture_regime(), Physics::Basic);
        assert_eq!(Physics::Shipped.fixture_regime(), Physics::Jolt);
        for (leg, block) in [(LoginLeg::First, &first), (LoginLeg::Second, &second)] {
            assert_eq!(
                arrival_block(&fixture, leg, Physics::Shipped.fixture_regime()).unwrap(),
                block,
                "the shipped selection's {} login block",
                leg.label()
            );
        }
        let mut without = fixture.clone();
        without
            .as_object_mut()
            .expect("the fixture is an object")
            .remove("online_second_basic");
        let error = arrival_block(&without, LoginLeg::Second, Physics::Basic).unwrap_err();
        assert!(
            error.contains(
                "the root-arrival fixture holds no second login observation captured in the \
                 BasicPhysics regime"
            ),
            "{error}"
        );
        // The selector is proved per (leg, regime) on its own: the four blocks are
        // pairwise distinct in position, so a selector that mixed a leg or a
        // regime reddens here and not only in the refusals below.
        assert_eq!(POSITION_AXES, 3);
        for (leg, regime, block) in [
            (LoginLeg::First, Physics::Jolt, &first),
            (LoginLeg::Second, Physics::Jolt, &second),
            (LoginLeg::First, Physics::Basic, &basic_first),
            (LoginLeg::Second, Physics::Basic, &basic_second),
        ] {
            assert_eq!(
                arrival_block(&fixture, leg, regime).unwrap(),
                block,
                "the {} regime's {} login block",
                regime.label(),
                leg.label()
            );
        }
        // Every regime's own pair passes on its own leg. The BasicPhysics first
        // leg's passing observation is **not** C#'s block: it is that block with
        // the one axis the named difference holds answered by Ferroan's stand-in,
        // so a gate that compared C#'s number on that leg reddens here and so
        // does one that waived the axis instead of holding the pair.
        let held = named_difference(Physics::Basic, LoginLeg::First, 2)
            .expect("the BasicPhysics first leg carries the named difference");
        assert_eq!(
            held.csharp,
            basic_first["last_position"][2].as_f64().unwrap()
        );
        // Ferroan's half of the pair is read out of the committed capture that
        // sits beside the C# fixture, and not out of this source: the file the
        // entry names is the one the reader opens, the run's own `source` key says
        // which arm measured it, and the number the gate holds is the one in it.
        let capture: Value = serde_json::from_slice(include_bytes!(
            "../../fixtures/root-arrival/ferroan-first-basic.json"
        ))
        .unwrap();
        assert_eq!(
            leg_stand_in_capture(Physics::Basic, LoginLeg::First).unwrap(),
            Some(capture.clone())
        );
        let ferroan = stand_in_number(&capture, held).unwrap();
        assert_eq!(Some(ferroan), capture["last_position"][2].as_f64());
        // The pair is a pair and not one number written twice: the two files hold
        // different numbers on that axis, so neither side can be copied onto the
        // other and still pass.
        assert_ne!(ferroan, basic_first["last_position"][2].as_f64().unwrap());
        let mut stand_in = basic_first.clone();
        stand_in["last_position"][2] = json!(ferroan);
        for (leg, regime, observed) in [
            (LoginLeg::First, Physics::Jolt, first.clone()),
            (LoginLeg::Second, Physics::Jolt, second.clone()),
            (LoginLeg::First, Physics::Basic, stand_in.clone()),
            (LoginLeg::Second, Physics::Basic, basic_second.clone()),
        ] {
            let block = arrival_block(&fixture, leg, regime).unwrap();
            // The capture is read per leg and not handed over ready-made, so a leg
            // that holds no difference reads none and one that does reads its own.
            let leg_capture = leg_stand_in_capture(regime, leg).unwrap();
            compare_arrival(&observed, block, leg_capture.as_ref(), leg, regime).unwrap();
        }
        // The second leg read against the first reddens, which is the defect the
        // leg marker exists to remove: the two rows differ laterally and
        // vertically, so one block read for the other refuses an agreeing run.
        let error =
            compare_arrival(&second, &first, None, LoginLeg::Second, Physics::Jolt).unwrap_err();
        assert!(error.contains("second login position axis 0"), "{error}");
        let error =
            compare_arrival(&first, &second, None, LoginLeg::First, Physics::Jolt).unwrap_err();
        assert!(error.contains("first login position axis 0"), "{error}");
        // One regime's observation read against the other's reddens, on the axis
        // the two captures disagree about first: a gate that took the regime as
        // given and compared a Jolt row against a no-Jolt capture lands here.
        let error = compare_arrival(
            &second,
            &basic_second,
            None,
            LoginLeg::Second,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(error.contains("second login position axis 0"), "{error}");
        // And the vertical axis binds on its own inside one regime, when the
        // lateral pair agrees: an observation that landed where the module's
        // second login landed, in a run that selected no module, is refused and
        // the refusal names the axis and not the laterals.
        let mut vertical = basic_second.clone();
        vertical["last_position"][2] = second["last_position"][2].clone();
        let error = compare_arrival(
            &vertical,
            &basic_second,
            None,
            LoginLeg::Second,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(error.contains("second login position axis 2"), "{error}");
        // Each of the three axes reddens on its own in each regime, so a run is
        // proved to read X and Y and not only Z, in both captures.
        for (observed, regime) in [(&second, Physics::Jolt), (&basic_second, Physics::Basic)] {
            for axis in 0..POSITION_AXES {
                let mut mutated = observed.clone();
                mutated["last_position"][axis] = json!(0.0);
                let error = compare_arrival(&mutated, observed, None, LoginLeg::Second, regime)
                    .unwrap_err();
                assert!(
                    error.contains(&format!("second login position axis {axis}")),
                    "{error}"
                );
            }
        }
        // Each non-positional key binds in both regimes: the position comparison
        // is exact everywhere now, and nothing else is waived to pay for it.
        for (observed, regime) in [(&second, Physics::Jolt), (&basic_second, Physics::Basic)] {
            for (key, wrong) in [
                ("arrival_handle", json!(0)),
                ("arrival_look_at", json!([0.0, 0.0, 0.0])),
                ("last_region", json!("elsewhere")),
            ] {
                let mut mutated = observed.clone();
                mutated[key] = wrong;
                let error = compare_arrival(&mutated, observed, None, LoginLeg::Second, regime)
                    .unwrap_err();
                assert!(
                    error.contains(&format!("{key} differs from C#")),
                    "{error} in the {} regime",
                    regime.label()
                );
            }
        }
        // The named difference is held on **both** sides and on its own leg, its
        // own regime and its own axis, and nowhere else.
        //
        // C#'s own number on that leg reddens, which is the half that stops the
        // gate from reading as a waiver: a run that answered what the pin answers
        // is refused for answering the pin, because Ferroan's stand-in does not.
        let error = compare_arrival(
            &basic_first,
            &basic_first,
            Some(&capture),
            LoginLeg::First,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(
            error.contains(&ferroan.to_string()) && error.contains("Q196"),
            "{error}"
        );
        // A third number on Ferroan's side reddens too, so the held pair is the
        // only thing that passes and no tolerance sits around it.
        let mut third = stand_in.clone();
        third["last_position"][2] = json!(25.9);
        let error = compare_arrival(
            &third,
            &basic_first,
            Some(&capture),
            LoginLeg::First,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(error.contains("axis 2"), "{error}");
        // And a third number on C#'s side reddens first, so a fixture regenerated
        // from a pin that moved cannot be answered by a Ferroan number the pair no
        // longer describes.
        let mut moved = basic_first.clone();
        moved["last_position"][2] = json!(25.96);
        let error = compare_arrival(
            &stand_in,
            &moved,
            Some(&capture),
            LoginLeg::First,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(error.contains("named Q196 difference holds"), "{error}");
        // The difference belongs to its own leg and its own regime: the Jolt
        // first leg's Z is exact against C#, the BasicPhysics second leg's Z is
        // exact against C#, and the BasicPhysics first leg holds the same
        // difference.
        let mut jolt_first = first.clone();
        jolt_first["last_position"][2] = json!(ferroan);
        let error =
            compare_arrival(&jolt_first, &first, None, LoginLeg::First, Physics::Jolt).unwrap_err();
        assert!(error.contains("first login position axis 2"), "{error}");
        let mut basic_second_off = basic_second.clone();
        basic_second_off["last_position"][2] = json!(ferroan);
        let error = compare_arrival(
            &basic_second_off,
            &basic_second,
            None,
            LoginLeg::Second,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(error.contains("second login position axis 2"), "{error}");
        let error = compare_arrival(
            &basic_first,
            &basic_first,
            Some(&capture),
            LoginLeg::First,
            Physics::Basic,
        )
        .unwrap_err();
        assert!(error.contains("Q196"), "{error}");
        // Since Q924 the shipped selection's regime is Jolt and not BasicPhysics,
        // so a run that selected no module reads the Jolt pair, holds no
        // difference on either leg, and must answer C# exactly: a capture offered
        // for it is refused and not read as a waiver.
        let error = compare_arrival(
            &first,
            &first,
            Some(&capture),
            LoginLeg::First,
            Physics::Shipped.fixture_regime(),
        )
        .unwrap_err();
        assert!(
            error.contains(
                "first login holds no named difference in the Jolt regime, so no Ferroan \
                 capture belongs to it"
            ),
            "{error}"
        );
        // A leg that holds no named difference reads no capture, and a capture
        // read for such a leg is refused rather than spent as a waiver: the pair
        // belongs to the one leg and axis its entry names and to nowhere else.
        for (regime, leg) in [
            (Physics::Jolt, LoginLeg::First),
            (Physics::Jolt, LoginLeg::Second),
            (Physics::Basic, LoginLeg::Second),
        ] {
            assert_eq!(leg_stand_in_capture(regime, leg).unwrap(), None);
        }
        let error = compare_arrival(
            &second,
            &second,
            Some(&capture),
            LoginLeg::Second,
            Physics::Jolt,
        )
        .unwrap_err();
        assert!(
            error.contains(
                "second login holds no named difference in the Jolt regime, so no Ferroan \
                 capture belongs to it"
            ),
            "{error}"
        );
        // And the reader refuses a capture that is not Ferroan's own, or one whose
        // named axis is missing, so a file copied from the C# fixture or from
        // another leg cannot stand in for the run's answer.
        let mut borrowed = basic_first.clone();
        borrowed["source"] = json!("csharp");
        let error = stand_in_number(&borrowed, held).unwrap_err();
        assert!(
            error.contains("is not a Ferroan run's observation"),
            "{error}"
        );
        let mut axisless = capture.clone();
        axisless["last_position"][2] = Value::Null;
        let error = stand_in_number(&axisless, held).unwrap_err();
        assert!(
            error.contains("holds no numeric position axis 2"),
            "{error}"
        );
        let truncated = json!({ "source": "ferroan" });
        let error = stand_in_number(&truncated, held).unwrap_err();
        assert!(
            error.contains("holds no numeric position axis 2"),
            "{error}"
        );
        // The capture is the first login's row and not the second's: the two legs'
        // rows differ, so a capture filed under the wrong leg refuses on the axis
        // it belongs to instead of agreeing with one it was never measured on.
        assert_ne!(capture["last_position"], basic_second["last_position"]);
    }

    #[test]
    fn probes_keep_the_captured_request_shapes_and_double_precision() {
        let fixture: Value = serde_json::from_slice(include_bytes!(
            "../../fixtures/region-parity/exchanges.json"
        ))
        .unwrap();
        for (name, method, request) in cases().unwrap() {
            let folded = serde_json::to_string(&request)
                .unwrap()
                .replace(crate::live::REGION_UUID, REGION)
                .replace(super::super::HOME_NAME, "Fixture Region");
            assert_eq!(
                serde_json::from_str::<Value>(&folded).unwrap(),
                fixture["exchanges"][name]["request"]
            );
            assert_eq!(method, fixture["exchanges"][name]["method"]);
        }
        assert_eq!(
            fixture["exchanges"]["query-numeric-strings"]["response"]["negotiated_inbound_version"]
                .as_f64(),
            Some(f64::from(0.3_f32))
        );
    }

    #[test]
    fn observations_use_the_reference_pin_and_extractors_refuse_stale_reports() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(uuid::Uuid::new_v4().to_string());
        // Q833: the root-arrival generator reads two run directories and one
        // snapshot per login in each, so a stale report has to be stale in all of
        // them before the refusal it gets can be read as the pin's rather than a
        // missing file's. It reads each directory's own region ini to learn the
        // regime before it reads any observation, so both inis are here too and
        // they differ, or the refusal would be the regime's and not the pin's.
        let second_directory = crate::repo_root()
            .join(".scratch")
            .join(uuid::Uuid::new_v4().to_string());
        let pin =
            crate::asset_oracle::pinned_revision(include_str!("../../docs/REFERENCES.md")).unwrap();
        for (root, physics) in [(&directory, "Jolt"), (&second_directory, "basicphysics")] {
            fs::create_dir_all(root).unwrap();
            let config = root.join("home/config");
            fs::create_dir_all(&config).unwrap();
            fs::write(
                config.join("RegionServer.ini"),
                format!("[Startup]\nphysics = {physics}\n"),
            )
            .unwrap();
            for name in [
                "region-parity.json",
                "root-arrival-online-first.json",
                "root-arrival-online-second.json",
            ] {
                let path = root.join(name);
                write_observation(&path, false, json!({"online": true})).unwrap();
                let report = read(&path).unwrap();
                assert_eq!(report["revision"], pin);
                assert_eq!(report["source"], "csharp");
                fs::write(
                    path,
                    br#"{"source":"csharp","revision":"0000000000000000000000000000000000000000"}"#,
                )
                .unwrap();
            }
        }
        for result in [
            generate(&directory),
            generate_root_arrival(&directory, Some(&second_directory)),
        ] {
            assert!(result.unwrap_err().contains(&pin));
        }
        // A single directory is refused by name and never silently treated as
        // both regimes' fixture.
        let error = generate_root_arrival(&directory, None).unwrap_err();
        assert!(
            error.contains("root-arrival-fixtures needs two C# run directories"),
            "{error}"
        );
        fs::remove_dir_all(directory).unwrap();
        fs::remove_dir_all(second_directory).unwrap();
    }

    /// Q833: the regime a run directory's own region ini carries is read out of
    /// that file, so an extractor cannot label a run by what its command line
    /// said. The ini is the harness's own output, and the key is the one the
    /// harness wrote ([`Physics::csharp_startup_lines`]).
    #[test]
    fn the_physics_regime_is_read_from_the_runs_region_ini() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("regime-test-{}", uuid::Uuid::new_v4()));
        let config = directory.join("home/config");
        fs::create_dir_all(&config).unwrap();
        let path = config.join("RegionServer.ini");
        for (text, expected) in [
            ("[Startup]\nphysics = Jolt\n", Physics::Jolt),
            ("[Startup]\nphysics = basicphysics\n", Physics::Basic),
            ("[Startup]\nmeshing = Meshmerizer\n", Physics::Shipped),
            (
                ";[Startup]\nphysics = Jolt\n[Environment]\nphysics = basicphysics\n",
                Physics::Shipped,
            ),
            (
                "[Startup]\nphysics = Jolt\n; physics = basicphysics\n",
                Physics::Jolt,
            ),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(regime_of(&directory).unwrap(), expected, "{text}");
        }
        // A module this extractor does not name is refused rather than read as
        // no module: guessing would label the run's observations with a block
        // name no other run of that regime carries.
        fs::write(&path, "[Startup]\nphysics = ODE\n").unwrap();
        let error = regime_of(&directory).unwrap_err();
        assert!(error.contains("ode"), "{error}");
        // The directory is named on the command line, so what it holds is not:
        // the ini is read under the bound this extractor puts on its JSON
        // reports, and a file past that bound is refused for its own size and
        // not reported as a file the run directory does not carry.
        fs::write(&path, vec![b'#'; LIMIT + 1]).unwrap();
        let error = regime_of(&directory).unwrap_err();
        assert!(
            error.contains(&format!(
                "past the root-arrival extractor's {LIMIT}-byte bound"
            )),
            "{error}"
        );
        // An ini the harness could not have written is refused as itself for the
        // same reason.
        fs::write(&path, [0xff, 0xfe, b'=', b'J', b'o', b'l', b't']).unwrap();
        let error = regime_of(&directory).unwrap_err();
        assert!(error.contains("is not UTF-8"), "{error}");
        fs::remove_dir_all(&directory).unwrap();
        // A directory that is not a run directory at all is refused by name.
        let missing = crate::repo_root()
            .join(".scratch")
            .join(format!("regime-missing-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&missing).unwrap();
        let error = regime_of(&missing).unwrap_err();
        assert!(
            error.contains("carries no region ini to read a physics selection from"),
            "{error}"
        );
        fs::remove_dir_all(missing).unwrap();
    }

    /// Q833: the extractor files each directory's observations under the block
    /// name its own regime spells, and the gate reads them by
    /// [`Physics::fixture_regime`], which maps both non-Jolt selections onto the
    /// BasicPhysics pair. A directory whose ini names no module would therefore be
    /// filed under `_shipped`, a name no gate reads, while the fixture lost the
    /// `_basic` pair every non-Jolt Ferroan login reads. It is refused before any
    /// observation is read and before the fixture is written. The refused runs
    /// carry nothing but an ini, so the byte comparison at the end witnesses the
    /// order: a refusal that came after the write would have left the committed
    /// fixture rewritten, and one that came after the observation read would have
    /// failed on the missing capture instead of naming the regime.
    #[test]
    fn a_run_directory_that_names_no_physics_module_cannot_poison_the_fixture() {
        fn run_directory(startup: &str) -> std::path::PathBuf {
            let root = crate::repo_root()
                .join(".scratch")
                .join(format!("regime-poison-{}", uuid::Uuid::new_v4()));
            let config = root.join("home/config");
            fs::create_dir_all(&config).unwrap();
            fs::write(
                config.join("RegionServer.ini"),
                format!("[Startup]\n{startup}"),
            )
            .unwrap();
            root
        }
        let fixture = crate::repo_root().join("fixtures/root-arrival/exchanges.json");
        let committed = fs::read(&fixture).unwrap();
        let jolt = run_directory("physics = Jolt\n");
        let basic = run_directory("physics = basicphysics\n");
        // A region ini carrying every key the harness writes but `physics`, which
        // is what a Ferroan region's ini looks like outside the Jolt selection.
        let no_module = run_directory("meshing = Meshmerizer\n");
        let no_module_text = no_module.display().to_string();
        // The no-module directory sits in each seat in turn, so the refusal names
        // the directory it refused and not whichever one was read first.
        for (first, second) in [
            (jolt.as_path(), no_module.as_path()),
            (no_module.as_path(), jolt.as_path()),
            (no_module.as_path(), basic.as_path()),
            (basic.as_path(), no_module.as_path()),
        ] {
            let error = generate_root_arrival(first, Some(second)).unwrap_err();
            assert!(
                error.contains("selects no physics module") && error.contains(&no_module_text),
                "{error}"
            );
        }
        // Two directories naming no module are refused by the same-regime guard
        // and refused all the same, so neither seat escapes the rule.
        let none = no_module.as_path();
        let error = generate_root_arrival(none, Some(none)).unwrap_err();
        assert!(error.contains("both run directories selected"), "{error}");
        // And the committed fixture is the fixture this test started with.
        assert_eq!(fs::read(&fixture).unwrap(), committed);
        fs::remove_dir_all(jolt).unwrap();
        fs::remove_dir_all(basic).unwrap();
        fs::remove_dir_all(no_module).unwrap();
    }

    #[test]
    fn fixture_generator_rejects_rust_and_incomplete_captures() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("parity-fixture-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let mut complete = serde_json::Map::new();
        for case in CASES {
            complete.insert((*case).to_string(), json!({}));
        }
        let pin = crate::live::read_pin().unwrap();
        for (report, reason) in [
            (
                json!({"source":"ferroan","revision":pin}),
                "requires a C# observation",
            ),
            (
                json!({"source":"csharp","revision":pin,"exchanges":{}}),
                "capture is incomplete",
            ),
            (
                json!({"source":"csharp","revision":pin,"exchanges":complete}),
                "capture-udp.cap",
            ),
        ] {
            fs::write(
                directory.join("region-parity.json"),
                serde_json::to_vec(&report).unwrap(),
            )
            .unwrap();
            let error = generate(&directory).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_rust_login_position_check_reads_both_fields_and_refuses_a_difference() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("rust-login-position-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("root-arrival-online-first.json");

        // The pair the run measures: the row the grid-user service holds and
        // the position the bot observed over UDP on the circuit the login
        // opened agree exactly, Z included. The line says so, because the
        // other arm — a Z the ground correction moved — prints a different one
        // and a reader must not take the two for each other.
        fs::write(
            &path,
            br#"{"last_position":[128.0,128.0,26.0],"arrival_position":[128.0,128.0,26.0]}"#,
        )
        .unwrap();
        let line = verify_rust_login_position(&path).unwrap();
        assert!(
            line.starts_with("login position: GridUser LastPosition equals the observed arrival on all three axes"),
            "{line}"
        );
        assert!(
            line.ends_with(
                "the region's setposition goes to the Rust listener, which this run does not proxy"
            ),
            "{line}"
        );

        // The step the pin's two `AbsolutePosition` samples leave: the actor is
        // installed before `ActivityDetector` stores the row and
        // `MoveAgentIntoRegion` samples it again, so a ground correction can
        // move Z by less than a metre between the two. The settle that wrote
        // this file accepted it (`online_matches`'s C# arm), so the check that
        // reads it has to accept it too, and the line names the allowance
        // rather than claiming equality.
        fs::write(
            &path,
            br#"{"last_position":[128.0,128.0,26.0],"arrival_position":[128.0,128.0,25.4]}"#,
        )
        .unwrap();
        let line = verify_rust_login_position(&path).unwrap();
        assert!(
            line.starts_with("login position: GridUser LastPosition [128.0, 128.0, 26.0] matches the observed arrival [128.0, 128.0, 25.4] on XY and within the 1 m vertical step"),
            "{line}"
        );
        // Upward correction is the same step in the other direction.
        fs::write(
            &path,
            br#"{"last_position":[128.0,128.0,25.4],"arrival_position":[128.0,128.0,26.0]}"#,
        )
        .unwrap();
        verify_rust_login_position(&path).unwrap();

        // A Z the service does not hold, by a step the pin's two samples cannot
        // leave and by exactly the allowance's own boundary, which `<` refuses.
        // The refusal names the stored row first and the observed arrival
        // second, so a check that read the two fields the wrong way round, or
        // that answered Ok on a difference, reddens here instead of letting the
        // run's only witness pass.
        for (stored, arrived) in [
            ([128.0, 128.0, 26.0], [128.0, 128.0, 25.0]),
            ([128.0, 128.0, 26.0], [128.0, 129.0, 26.0]),
            ([128.0, 128.0, 26.0], [127.0, 128.0, 26.0]),
        ] {
            fs::write(
                &path,
                format!("{{\"last_position\":{stored:?},\"arrival_position\":{arrived:?}}}"),
            )
            .unwrap();
            let error = verify_rust_login_position(&path).unwrap_err();
            assert!(
                error.starts_with(&format!("GridUser LastPosition {stored:?} differs")),
                "{error}"
            );
            assert!(
                error.ends_with(&format!("the observed arrival {arrived:?}")),
                "{error}"
            );
        }

        // A field the observation does not carry refuses with its own message
        // rather than reading as a position, which is the shape a run whose
        // report moved produces. The order follows the reads: the stored row
        // first, then the observed arrival.
        for (body, reason) in [
            (
                r#"{"last_position":[128.0,128.0,26.0]}"#,
                "invalid observed arrival position",
            ),
            (
                r#"{"arrival_position":[128.0,128.0,26.0]}"#,
                "invalid observed GridUser LastPosition",
            ),
        ] {
            fs::write(&path, body).unwrap();
            let error = verify_rust_login_position(&path).unwrap_err();
            assert!(error.contains(reason), "{error} does not name {reason}");
        }

        fs::remove_file(&path).unwrap();
        assert!(verify_rust_login_position(&path).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_two_login_position_readers_share_one_vertical_allowance() {
        // The settle that writes `root-arrival-online.json` and the check that
        // reads it apply one predicate, so a run cannot be accepted by one and
        // refused by the other. Every row is a pair the pin's two
        // `AbsolutePosition` samples can leave, and the answer each `ferroan`
        // value gives: every axis exact, or — on a C# region only — XY exact
        // with Z inside `LOGIN_Z_STEP`. The last row is the one an XY difference
        // with a step inside the allowance cannot buy.
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("login-position-allowance-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("root-arrival-online.json");
        for (stored, arrived, csharp, ferroan) in [
            ([128.0, 128.0, 26.0], [128.0, 128.0, 26.0], true, true),
            ([128.0, 128.0, 26.0], [128.0, 128.0, 25.4], true, false),
            ([128.0, 128.0, 25.4], [128.0, 128.0, 26.0], true, false),
            ([128.0, 128.0, 26.0], [128.0, 128.0, 25.0], false, false),
            ([128.0, 128.0, 26.0], [128.0, 128.0, 27.0], false, false),
            ([128.0, 128.0, 26.0], [129.0, 128.0, 26.0], false, false),
            ([128.0, 128.0, 26.0], [128.0, 129.0, 25.5], false, false),
        ] {
            let pair = format!("{stored:?} against {arrived:?}");
            assert_eq!(
                position_matches(stored, arrived, false),
                csharp,
                "the C# arm, {pair}"
            );
            assert_eq!(
                position_matches(stored, arrived, true),
                ferroan,
                "the Ferroan arm, {pair}"
            );
            // The reader the C# login run calls answers the same over the file
            // the settle wrote, so the pair it accepted is a pair this check
            // accepts and the pair it refused is refused here with its own
            // message rather than read as a difference of some other kind.
            fs::write(
                &path,
                format!("{{\"last_position\":{stored:?},\"arrival_position\":{arrived:?}}}"),
            )
            .unwrap();
            let answer = verify_rust_login_position(&path);
            assert_eq!(answer.is_ok(), csharp, "{pair}: {answer:?}");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn an_expired_probe_deadline_names_the_service() {
        let deadline = tokio::time::Instant::now();
        tokio::time::sleep(Duration::from_millis(20)).await;
        let started = tokio::time::Instant::now();
        let error = post_before(deadline, "http://127.0.0.1:9/presence", &fields("getagent"))
            .await
            .unwrap_err();
        assert!(started.elapsed() < Duration::from_millis(500), "{error}");
        assert!(error.contains("exceeded its deadline"), "{error}");
        assert!(error.contains("presence"), "{error}");
        assert!(error.contains("0 attempts abandoned"), "{error}");
        assert!(!error.contains("127.0.0.1"), "{error}");
    }

    #[test]
    fn a_probe_limit_hit_reaches_the_readout() {
        ensure_probe_readout();
        assert!(
            tracing::enabled!(target: "ferroan::limit", tracing::Level::WARN),
            "probe.service-attempt has no log subscriber"
        );
        abandon_attempt("presence", Duration::from_secs(1));
        assert!(
            ferroan_diag::render().contains("probe.service-attempt"),
            "{}",
            ferroan_diag::render()
        );
    }

    #[tokio::test]
    async fn a_probe_deadline_names_the_abandoned_attempts() {
        use tokio::io::AsyncReadExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = tokio::spawn(async move {
            let mut held = Vec::new();
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                held.push(socket);
            }
        });
        let error = post_before(
            tokio::time::Instant::now() + Duration::from_millis(3500),
            &format!("http://{address}/presence"),
            &fields("getagent"),
        )
        .await
        .unwrap_err();
        service.abort();
        let _ = service.await;
        assert!(error.contains("exceeded its deadline"), "{error}");
        assert!(error.contains("presence"), "{error}");
        assert!(!error.contains("127.0.0.1"), "{error}");
        let count: u32 = error
            .split(" attempts abandoned")
            .next()
            .and_then(|prefix| prefix.rsplit([' ', ';']).next())
            .and_then(|text| text.parse().ok())
            .unwrap_or(0);
        assert!(count >= 2, "{error}");
    }

    #[tokio::test]
    async fn a_stalled_service_post_is_abandoned_inside_one_second() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let accepts = Arc::new(AtomicUsize::new(0));
        let count = accepts.clone();
        let service = tokio::spawn(async move {
            let mut held = Vec::new();
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let index = count.fetch_add(1, Ordering::SeqCst);
                let request = read_http(&mut socket).await;
                assert!(request.contains("METHOD=getagent"), "{request}");
                if index == 0 {
                    held.push(socket);
                    continue;
                }
                let body = "<ServerResponse><result>null</result></ServerResponse>";
                let bytes = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(bytes.as_bytes()).await.unwrap();
                break;
            }
            drop(held);
        });
        let started = tokio::time::Instant::now();
        missing_presence(&uri).await.unwrap();
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(800),
            "the first socket was not abandoned: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(4),
            "one stuck socket still spent the whole deadline budget: {elapsed:?}"
        );
        assert!(accepts.load(Ordering::SeqCst) >= 2);
        let metrics = ferroan_diag::metrics();
        assert!(
            metrics.contains("limit=\"probe.service-attempt\",action=\"delay\""),
            "{metrics}"
        );
        service.await.unwrap();
    }

    /// Run 44992751146: every `getgriduserinfo` attempt through the private
    /// capture proxy used its one-second budget, and Robust logged no handler.
    /// The capture write was still on the path in front of the response.
    #[tokio::test]
    #[cfg(unix)]
    async fn a_blocked_capture_write_does_not_stop_the_griduser_probe() {
        use std::sync::mpsc;
        use std::time::Instant;
        use tokio::io::AsyncWriteExt;

        let dir = crate::repo_root().join(".scratch/proxy-tests");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("probe-block-{}.fifo", uuid::Uuid::new_v4()));
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let fifo = path.clone();
        let (file_tx, file_rx) = mpsc::channel();
        let opener = std::thread::spawn(move || {
            let file = fs::File::open(fifo).unwrap();
            file_tx.send(file).unwrap();
        });
        let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();
        let body = vec![b'x'; 96 * 1024];
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let server = tokio::spawn(async move {
            let (mut socket, _) = upstream.accept().await.unwrap();
            let _ = read_http(&mut socket).await;
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&body).await.unwrap();
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let capture_path = path.clone();
        let forwarding = tokio::spawn(async move {
            let _ = ferroan_capture::serve_on(listener, upstream_addr, &capture_path).await;
        });
        let reader = tokio::task::spawn_blocking(move || {
            file_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("capture fifo reader")
        })
        .await
        .unwrap();
        let started = Instant::now();
        let result = post_before(
            tokio::time::Instant::now() + Duration::from_secs(3),
            &format!("http://{address}/griduser"),
            &fields("getgriduserinfo"),
        )
        .await;
        let elapsed = started.elapsed();
        drop(reader);
        opener.join().unwrap();
        forwarding.abort();
        let _ = forwarding.await;
        server.abort();
        let _ = server.await;
        let _ = fs::remove_file(&path);
        assert!(
            elapsed < Duration::from_millis(1500),
            "griduser probe waited {elapsed:?} ({result:?})"
        );
        let timed_out = result
            .as_ref()
            .err()
            .is_some_and(|error| error.contains("deadline"));
        assert!(!timed_out, "{result:?}");
    }

    async fn read_http(socket: &mut tokio::net::TcpStream) -> String {
        use tokio::io::AsyncReadExt;
        let mut request = Vec::new();
        loop {
            let mut bytes = [0; 4096];
            let n = socket.read(&mut bytes).await.unwrap();
            assert!(n > 0);
            request.extend_from_slice(&bytes[..n]);
            let Some(end) = request.windows(4).position(|window| window == b"\r\n\r\n") else {
                continue;
            };
            let headers = std::str::from_utf8(&request[..end]).unwrap();
            let length = headers
                .lines()
                .find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    key.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if request.len() >= end + 4 + length {
                break;
            }
        }
        String::from_utf8(request).unwrap()
    }

    // ---- Q808: the settle after a run and the leftover Presence row ----

    use std::sync::{Arc, Mutex};

    /// One Presence row the stub's service holds: the session id and the
    /// UserID, the two fields a `PresenceInfo` carries
    /// (`Source/OpenSim.Services.Interfaces/IPresenceService.cs` 49-57 at
    /// Pin10). The region id every answer carries is [`REGION`].
    #[derive(Clone, Debug)]
    struct StubRow {
        session: String,
        user: String,
    }

    /// A store or cache entry for `session` under `user`.
    fn stub_row(session: &str, user: &str) -> StubRow {
        StubRow {
            session: session.to_string(),
            user: user.to_string(),
        }
    }

    /// The state of the stub Presence/GridUser service the Q808 and Q812 tests
    /// drive: the pin's three pieces of presence state and nothing else.
    /// `PresenceService.cs` at Pin10 keeps the store (`m_Database`) and two
    /// process-wide caches, `BySessionCache` (45) and `ByUserCache` (46), and
    /// its three forms do not agree about which of them is authoritative:
    ///
    /// * `GetAgent(session)` answers from `BySessionCache` and falls back to
    ///   the store, then re-adds the hit to both caches before it returns
    ///   (185-202, the `Add` pair at 193-194);
    /// * `GetAgents(userIDs)` answers from `ByUserCache` and falls back to
    ///   `m_Database.Get("UserID", …)`, taking the first row and again
    ///   re-adding the hit to both caches (204-241, 212-213 and 227-228;
    ///   `Source/OpenSim.Data.Null/NullPresenceData.cs` 192-197 shows the
    ///   store can hold more than one row for a UserID, which
    ///   `AllowDuplicatePresences` (`PresenceService.cs` 56, 70) permits);
    /// * `LogoutAgent(session)` returns `m_Database.Delete("SessionID", …)` —
    ///   `false` exactly when it removed nothing
    ///   (`NullPresenceData.cs` 198-234, the count check at 231-234) — and, on
    ///   the `inCache` it read from `BySessionCache` at 104, removes the
    ///   session and the user's entry whether or not the delete found a row
    ///   (113-119).
    ///
    /// `TryGetValue` does not apply the 300000 ms expiry
    /// (`Source/OpenSim.Framework/ExpiringCacheOS.cs` 286-293), so the entry a
    /// probe adds is `inCache` for the logout that follows it — which is what
    /// makes Q812's refused clear also the call that removes a store-less
    /// entry. A test that wants the store-less cache entry this row is about
    /// puts the row in `session_cache` and leaves `store` without it; one that
    /// wants a `Success` puts it in `store`.
    #[derive(Default)]
    struct StubState {
        /// GridUser answers `Online=False`.
        offline: bool,
        /// The store (`m_Database`), one entry per session.
        store: Vec<StubRow>,
        /// `BySessionCache`: session id → row.
        session_cache: Vec<StubRow>,
        /// `ByUserCache`: UserID → row.
        user_cache: Vec<StubRow>,
        /// The `getagents` verification read answers this body instead of the
        /// state, for the one outcome of `presence_reports_no_row` that no row
        /// set can produce: the pin's own recorded `Failure` for a request its
        /// handler could not read, or a document the parser reads as no `result`
        /// at all. `None`, the default, reads the state.
        getagents_reply: Option<String>,
        /// Every request body, in order.
        seen: Vec<String>,
    }

    /// `BySessionCache.Add` and `ByUserCache.Add`, the pair both reads run
    /// before answering (`PresenceService.cs` 193-194, 212-213 and 227-228).
    fn add_to_caches(state: &mut StubState, row: &StubRow) {
        state
            .session_cache
            .retain(|cached| cached.session != row.session);
        state.session_cache.push(row.clone());
        state.user_cache.retain(|cached| cached.user != row.user);
        state.user_cache.push(row.clone());
    }

    /// Spawn the stub: one listener answers the four forms the settle and the
    /// recovery post — `getgriduserinfo`, `getagents`, `getagent` and
    /// `logout` — from `state`, in the shapes the pin's handlers build
    /// (`PresenceServerPostHandler.cs` and `ServerUtils.BuildXmlData`'s
    /// `type="List"` at Pin10), and records every body.
    async fn spawn_stub(state: Arc<Mutex<StubState>>) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let request = read_http(&mut socket).await;
                let body = request
                    .split_once("\r\n\r\n")
                    .map(|(_, body)| body.to_string())
                    .unwrap_or_default();
                let reply = {
                    let mut state = state.lock().unwrap();
                    state.seen.push(body.clone());
                    stub_reply(&mut state, &body)
                };
                let bytes = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(bytes.as_bytes()).await;
            }
        });
        (uri, task)
    }

    fn stub_reply(state: &mut StubState, body: &str) -> String {
        let param = |name: &str| {
            body.split_once(name)
                .and_then(|(_, rest)| rest.split(['&', '\r', '\n']).next())
                .map(str::to_string)
        };
        if body.contains("METHOD=getgriduserinfo") {
            let online = if state.offline { "False" } else { "True" };
            return format!(
                "<ServerResponse><result type=\"List\"><Online>{online}</Online></result></ServerResponse>"
            );
        }
        if body.contains("METHOD=getagents") {
            // A test that wants the verification read to answer something other
            // than a row or the pin's `null` sets this and no state reaches it.
            if let Some(reply) = &state.getagents_reply {
                return reply.clone();
            }
            // The handler reads the `uuids` list parameter and refuses a request
            // that is not a list (`PresenceServerPostHandler.cs` 207-224); the
            // wire renders one entry per `uuids[]=<id>`, which is the shape the
            // pin's own recording carries (`no known users`). The first entry is
            // the one read, which is all the settle and the recovery post.
            let user = param("uuids[]=").unwrap_or_default();
            // `GetAgents` answers the user's cache entry, else the store's
            // first row for that UserID, and re-adds whichever hit to both
            // caches (204-241). The handler answers `null` when the array it
            // got back is empty (`PresenceServerPostHandler.cs` 226-230).
            let hit = state
                .user_cache
                .iter()
                .find(|row| row.user == user)
                .or_else(|| state.store.iter().find(|row| row.user == user))
                .cloned();
            return match hit {
                Some(row) => {
                    add_to_caches(state, &row);
                    // The handler puts each row under its own `presence<i>` key
                    // of the response root rather than under `result`
                    // (`PresenceServerPostHandler.cs` 226-238, which is the
                    // shape the pin's own recording carries), so a row answer
                    // has no `result` field at all and the settle's predicate
                    // reads it as not empty.
                    format!(
                        "<ServerResponse><presence0 type=\"List\"><UserID>{}</UserID><RegionID>{REGION}</RegionID></presence0></ServerResponse>",
                        row.user
                    )
                }
                None => "<ServerResponse><result>null</result></ServerResponse>".to_string(),
            };
        }
        if body.contains("METHOD=getagent") {
            let probe = param("SessionID=").unwrap_or_default();
            // `GetAgent` answers `BySessionCache` first and the store second
            // (187-188), then re-adds the hit to both caches (193-194) — the
            // side effect that makes the `logout` which follows it `inCache`.
            let hit = state
                .session_cache
                .iter()
                .find(|row| row.session == probe)
                .or_else(|| state.store.iter().find(|row| row.session == probe))
                .cloned();
            return match hit {
                Some(row) => {
                    add_to_caches(state, &row);
                    format!(
                        "<ServerResponse><result type=\"List\"><UserID>{}</UserID><RegionID>{REGION}</RegionID></result></ServerResponse>",
                        row.user
                    )
                }
                None => "<ServerResponse><result>null</result></ServerResponse>".to_string(),
            };
        }
        if body.contains("METHOD=logout") {
            let probe = param("SessionID=").unwrap_or_default();
            // `LogoutAgent` (102-121): `inCache` is about `BySessionCache`
            // (104), the verdict is the store's `Delete` (113), and the two
            // cache removals sit behind `if(inCache)` (114-119) — so a refused
            // clear still drops the entries the probe added, which is why Q812
            // reads the presence back after every clear it posts.
            let in_cache = state.session_cache.iter().any(|row| row.session == probe);
            let presence = state
                .session_cache
                .iter()
                .find(|row| row.session == probe)
                .or_else(|| state.store.iter().find(|row| row.session == probe))
                .cloned();
            let removed = match state.store.iter().position(|row| row.session == probe) {
                Some(index) => {
                    state.store.remove(index);
                    true
                }
                None => false,
            };
            if in_cache {
                state.session_cache.retain(|row| row.session != probe);
                if let Some(row) = &presence {
                    state.user_cache.retain(|cached| cached.user != row.user);
                }
            }
            // The clear moves before the reply is written, so the next
            // `getagents` the recovery posts reads the state the clear left.
            return if removed {
                "<ServerResponse><result>Success</result></ServerResponse>".to_string()
            } else {
                "<ServerResponse><result>Failure</result></ServerResponse>".to_string()
            };
        }
        "<ServerResponse><result>Failure</result></ServerResponse>".to_string()
    }

    fn owner() -> uuid::Uuid {
        uuid::Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap()
    }

    fn session(a: u128) -> uuid::Uuid {
        uuid::Uuid::from_u128(a)
    }

    /// One step of the Pin10 presence recording, found by its label. The
    /// recording is the presence oracle's capture of the pinned handlers
    /// (`fixtures/presence/service.json`, regenerated with
    /// `cargo xtask presence service-generate`), so a test that needs a shape
    /// the pin itself produces takes the bytes from here rather than writing
    /// them by hand. Its own `pin` field is asserted on every read.
    fn recorded_step(label: &str) -> Value {
        let text = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/presence/service.json"),
        )
        .expect("the presence service fixture");
        let fixture: Value = serde_json::from_str(&text).expect("fixture json");
        assert_eq!(
            fixture["pin"].as_str().expect("the fixture's pin"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the presence fixture was recorded at another pin; re-read the handlers there"
        );
        fixture["steps"]
            .as_array()
            .expect("fixture steps")
            .iter()
            .find(|entry| entry["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("the fixture has no {label:?} step"))
            .clone()
    }

    /// A recorded reply's bytes, decoded from the fixture's hex.
    fn hex(text: &str) -> Vec<u8> {
        assert_eq!(text.len() % 2, 0, "hex text with an odd length");
        text.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).expect("hex pair"), 16)
                    .expect("hex digits")
            })
            .collect()
    }

    /// The happy path: a C#-region run whose user is offline with only the
    /// presence row left clears that one session through the service's own
    /// `LogoutAgent` form, verifies the row gone and records it.
    #[tokio::test]
    async fn a_csharp_region_run_clears_the_row_a_lost_logout_left() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0001);
        // The store holds the row and both caches start empty, which is what
        // `LoginAgent` leaves behind (88-90) before any read promotes it into
        // them: the probe answers it from the store and the clear removes it.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(matches!(result, Recovery::Cleared), "{result:?}");
        let seen = state.lock().unwrap().seen.clone();
        let logout = seen
            .iter()
            .find(|body| body.contains("METHOD=logout"))
            .expect("the recovery posted the service's LogoutAgent form");
        assert!(logout.contains(&format!("SessionID={left}")), "{logout}");
        assert!(logout.contains("VERSIONMIN=1"), "{logout}");
        assert!(logout.contains("VERSIONMAX=1"), "{logout}");
        assert!(
            seen.iter().any(|body| {
                body.contains("METHOD=getagent") && body.contains(&format!("SessionID={left}"))
            }),
            "{seen:?}"
        );
        drop(seen);
        assert_eq!(context.ledger.recovered_count(), 1);
        assert_eq!(
            context.ledger.drain_cleared(),
            vec![ferroan_bot::session_ledger::ClearedPresence {
                principal: owner(),
                session_id: left,
            }]
        );
        stub.abort();
        let _ = stub.await;
    }

    /// The settle that reaches its deadline clears the leftover row, counts it
    /// and goes on, driven through the whole path and not through
    /// [`recover_lost_logout`] alone (Q974).
    ///
    /// This is the shape a Ferroan-region run used to stop at. The recovery's
    /// first guard returned `Kept("a Ferroan-region run relaxes nothing")` for
    /// any run whose home region is Ferroan, so the settle failed with that
    /// reason beside the state it observed and posted no clear at all -- and
    /// the row a Ferroan run leaves is not the region's to lose. Ours awaits
    /// the arrival report and the logout one after another on the same
    /// per-agent task under `agent.lock_lifecycle()`, while the pinned service
    /// writes both of its static caches from a row it read and a report or a
    /// read landing across the `LogoutAgent` leaves one the store no longer
    /// has (TB482, reproduced with the region's writes already in order). What
    /// decides whether the row is the harness's to clear is therefore the
    /// ownership check -- a session this run logged the user in with -- and not
    /// the run kind, so the run kind is no longer part of the settle's context.
    #[tokio::test]
    async fn a_settle_that_reaches_its_deadline_clears_the_row_and_counts_it() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0002);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        settle_services_within(
            &uri,
            &uri,
            crate::live::ESTATE_OWNER,
            // One poll, then the state the loop observed: a loaded host cannot
            // spend the bound on the first post and answer with the transport
            // error instead (Q940). The stub still holds the row after that
            // poll, so the bound is what this test drives the settle to, and a
            // wall-clock window would spend the whole of it sleeping 100 ms
            // between polls before it got there.
            SettleBound::Polls(1),
            Some(&context),
        )
        .await
        .expect("the row this run logged the user in with cleared, so the settle goes on");
        let seen = state.lock().unwrap().seen.clone();
        let logout = seen
            .iter()
            .find(|body| body.contains("METHOD=logout"))
            .expect("the settle posted the service's LogoutAgent form");
        assert!(logout.contains(&format!("SessionID={left}")), "{logout}");
        assert_eq!(context.ledger.recovered_count(), 1);
        assert_eq!(
            context.ledger.drain_cleared(),
            vec![ferroan_bot::session_ledger::ClearedPresence {
                principal: owner(),
                session_id: left,
            }]
        );
        stub.abort();
        let _ = stub.await;
    }

    /// The production window expiring is what clears the row, and the clock that
    /// expires it is the loop's own (Q940).
    ///
    /// [`SettleBound::Polls`] reaches its bound without spending anything, which
    /// is what keeps the bound-exhaustion cases off a loaded host's clock, and
    /// it is a variant only a test builds. Nothing but a test therefore reached
    /// a deadline through the comparison production does -- `used_up`'s `>=`, at
    /// the loop's top and again after the observation -- and changing that
    /// comparison to `==` left all 38 login-probe tests green: a wall clock is
    /// nowhere at an instant exactly, so the loop polled on past its window and
    /// `post_before` answered the transport error instead of the state it had
    /// observed. Driving the production variant needs the window spent by
    /// something other than the host, so this runs on the runtime's own paused
    /// clock, where the loop's 100 ms sleeps are the only thing that moves it:
    /// the three polls a 250 ms window buys are answered inside those sleeps
    /// however slow the host is, and the deadline is reached at 300 ms against a
    /// window that is not a multiple of the sleep, a figure the clock cannot
    /// read exactly and so one `==` cannot expire by landing on.
    #[tokio::test(start_paused = true)]
    async fn a_settle_bounded_by_a_window_clears_the_row_at_its_deadline() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_000f);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        settle_services_within(
            &uri,
            &uri,
            crate::live::ESTATE_OWNER,
            SettleBound::Window(Duration::from_millis(250)),
            Some(&context),
        )
        .await
        .expect("the window expired with the row still held, so the settle goes on");
        let seen = state.lock().unwrap().seen.clone();
        let logout = seen
            .iter()
            .position(|body| body.contains("METHOD=logout"))
            .expect("the settle posted the service's LogoutAgent form");
        let posted = &seen[logout];
        assert!(posted.contains(&format!("SessionID={left}")), "{posted}");

        // The order the recovery stands on. `at_settle_deadline` clears the row
        // on the state the last observation left and not on a state it never
        // took, so a loop that reached its deadline before polling would answer
        // with that state's readout and post no logout at all. The read the
        // clear is followed by is a `getagents` of its own, so the polls this
        // counts are the ones before the logout and not the whole log.
        assert!(
            seen[..logout]
                .iter()
                .any(|body| body.contains("METHOD=getagents")),
            "the loop polled the presence pair before its deadline: {seen:?}"
        );
        assert_eq!(context.ledger.recovered_count(), 1);
        assert_eq!(
            context.ledger.drain_cleared(),
            vec![ferroan_bot::session_ledger::ClearedPresence {
                principal: owner(),
                session_id: left,
            }]
        );
        stub.abort();
        let _ = stub.await;
    }

    /// A failed settle names the presence calls its run directory holds, in the
    /// order the run's proxies saw them (Q974). The clause is wired through the
    /// real path rather than left to the readout's own tests: the directory is
    /// the `SettleContext` field `grid.rs` passes, the capture is the file a
    /// Ferroan run's presence calls land in when the run bound no `--rust login`
    /// proxy, and the settle is the one that failed on 31 December with nothing
    /// to show but a state. The poll is a batch of two with the settling user
    /// **last**, so the mark in the failure is the only thing that says the batch
    /// asked about the user being settled -- and so this test, and not the
    /// readout's, witnesses the settle handing its own user to the readout.
    #[tokio::test]
    async fn a_failed_settle_names_the_presence_calls_the_run_directory_holds() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0004);
        // The second user in the poll's batch, and never the one this settle was
        // waiting for.
        let other = "eeeeeeee-0000-4000-8000-000000000009";
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        // A report, the settle's own poll and a logout, in that order: the shape
        // a leftover row arrives in, and the one the readout has to be readable
        // from. The poll is a read and is listed beside the writes, with the
        // time it arrived, because a read writes both caches too. It is a batch
        // of two with the settling user **last**, which is the shape a viewer's
        // online-notification request leaves (`PresenceModule.cs` 116 and 124)
        // and not the single-term form the settle's own poll posts, so the mark
        // in the failure is the only thing that says the batch asked about the
        // user being settled, and this test, and not the readout's, witnesses
        // the settle handing its own user to the readout. The two marks the
        // clause carries are two different keys, the report under its `UserID`
        // and the poll under the `uuids` list, and that key is the one the
        // refused `login` carries (`PresenceServerPostHandler.cs` 105-127, which
        // `fixtures/presence/service.json` step 0 records) and not one the
        // connector posts on a report (`PresenceServicesConnector.cs` 199-210,
        // which sends a session and a region): the form is richer than the wire
        // in the way a scan over all five keys rather than over the one a batch
        // is spelled with exists to cover. The logout carries a session and no
        // user, which is the form the connector posts for one
        // (`PresenceServicesConnector.cs` 124-134) and the only key its handler
        // reads (`PresenceServerPostHandler.cs` 129-143); a `UserID` beside it
        // would be a form nothing posts, and it would mark the entry through a
        // key the scan covers and contradict the row's claim that a logout
        // carries no mark.
        let dir = ferroan_testkit::TempDir::new("settle-presence-calls");
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            ferroan_capture::write_capture(&[
                presence_call(
                    0,
                    &format!(
                        "METHOD=report&SessionID={left}&UserID={}&RegionID={REGION}",
                        crate::live::ESTATE_OWNER
                    ),
                ),
                presence_call(
                    412,
                    &format!(
                        "METHOD=getagents&uuids[]={other}&uuids[]={}",
                        crate::live::ESTATE_OWNER
                    ),
                ),
                presence_call(900, &format!("METHOD=logout&SessionID={left}")),
            ])
            .unwrap(),
        )
        .unwrap();
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: Some(dir.path().to_path_buf()),
        };
        // Nothing recorded in the ledger, so the recovery probes no session and
        // the settle fails with the reason that says so: Q974 removed the
        // run-kind guard this test used to fail on, and an unknown session is
        // the refusal that is left. The clause under test is the one beside it.
        let error = settle_services_within(
            &uri,
            &uri,
            crate::live::ESTATE_OWNER,
            // One poll, then the state the loop observed: a loaded host cannot
            // spend the bound on the first post and answer with the transport
            // error instead (Q940).
            SettleBound::Polls(1),
            Some(&context),
        )
        .await
        .unwrap_err();
        // The state it always said, and the order it now says beside it.
        assert!(error.contains("did not settle"), "{error}");
        assert!(
            error.contains("the presence row is not a session this run logged in"),
            "{error}"
        );
        assert!(
            error.contains("presence calls the proxy saw in proxy-robust-private.cap"),
            "{error}"
        );
        assert!(error.contains("2 of 3 changed state"), "{error}");
        assert!(error.contains("+0ms report session="), "{error}");
        assert!(error.contains("+900ms logout session="), "{error}");
        assert!(error.contains("+412ms getagents user="), "{error}");
        // The whole clause rather than the fragments above, because the mark is
        // the half of it this test exists for: the report is marked under its
        // own `UserID`, the poll is marked with the settling user last and its
        // `user=` another user, and the logout between them carries none.
        let left8 = &left.to_string()[..8];
        let owner8 = &crate::live::ESTATE_OWNER[..8];
        assert!(
            error.contains(&format!(
                "presence calls the proxy saw in proxy-robust-private.cap, in \
                 the order they arrived: 2 of 3 changed state — +0ms report \
                 session={left8} user={owner8} region=00000000 settling=\
                 {owner8}; +412ms getagents user=eeeeeeee settling={owner8}; \
                 +900ms logout session={left8}"
            )),
            "{error}"
        );
        // A session id is a credential, so the line carries a prefix of it and
        // no more, even in a failure the harness prints in full.
        assert!(!error.contains(&left.to_string()), "{error}");
        stub.abort();
        let _ = stub.await;
    }

    /// One presence call as this run's proxy records it: the request line, the
    /// length the parser needs and the form the service answers.
    fn presence_call(time_ms: u64, form: &str) -> ferroan_capture::Record {
        ferroan_capture::Record {
            kind: ferroan_capture::Kind::HttpRequest,
            time_ms,
            bytes: format!(
                "POST /presence HTTP/1.1\r\nContent-Length: {}\r\n\r\n{form}",
                form.len()
            )
            .into_bytes(),
        }
    }

    /// GridUser not offline stays a failure, and the recovery never runs.
    #[tokio::test]
    async fn a_griduser_that_is_not_offline_stays_a_failure() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0003);
        let state = Arc::new(Mutex::new(StubState {
            offline: false,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        let error = settle_services_within(
            &uri,
            &uri,
            crate::live::ESTATE_OWNER,
            // One poll, then the state the loop observed, as above.
            SettleBound::Polls(1),
            Some(&context),
        )
        .await
        .unwrap_err();
        assert!(error.contains("GridUser offline=false"), "{error}");
        let seen = state.lock().unwrap().seen.clone();
        assert!(
            seen.iter().all(|body| !body.contains("METHOD=logout")),
            "{seen:?}"
        );
        assert_eq!(context.ledger.recovered_count(), 0);
        stub.abort();
        let _ = stub.await;
    }

    /// A row that survives the clear stays a failure.
    #[tokio::test]
    async fn a_row_that_survives_a_success_stays_a_failure() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0004);
        let behind = session(0x812_0000_0000_0000_0000_0000_0000_0006);
        // The store holds a second row for the same user, which
        // `AllowDuplicatePresences` permits (`PresenceService.cs` 56 and 70: the
        // delete of the previous row is skipped when the key is set, and the
        // live grid leaves it unset and so runs the pin's default `false`), and
        // `GetAgents` answers the first row the store returns for that UserID
        // (`NullPresenceData.cs` 192-197, `PresenceService.cs` 223-226). Clearing
        // one session therefore leaves the other visible. A `Success` that leaves
        // a row is Q808's boundary and Q812 does not move it.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![
                stub_row(&left.to_string(), crate::live::ESTATE_OWNER),
                stub_row(&behind.to_string(), crate::live::ESTATE_OWNER),
            ],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        let error = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap_err();
        assert!(error.contains("still there"), "{error}");
        assert_eq!(context.ledger.recovered_count(), 0);
        stub.abort();
        let _ = stub.await;
    }

    /// Q812: the verification read's third outcome. `presence_reports_no_row`
    /// wants the pin's `null` and nothing else, so a reply that is neither a
    /// row nor `null` reads as a row still being there — and no row set the
    /// stub can be given produces one, because `GetAgents` answers a row or
    /// `null` and nothing between (`PresenceServerPostHandler.cs` 226-238). The
    /// two shapes that are neither are the pin's own and the parser's:
    /// `getagents missing list` is the `FailureResult()` the handler answers for
    /// a `getagents` request it could not read (213-216, 270-287), and a
    /// document the parser swallows carries no `result` at all, because
    /// `ParseXmlResponse` returns an empty map on the exception it swallows
    /// (`crates/ferroan-http/src/xml.rs`, `parse_xml_response`).
    ///
    /// Two disclosures. The recorded refusal was captured for the request
    /// `METHOD=getagents` with no `uuids` argument, which the pin would never
    /// send itself — the recovery's own request is the well-formed one the pin
    /// answers with a row or `null`. Phase 1 serves those bytes anyway, because
    /// that is the point: the predicate must not read a refusal as a row gone
    /// whatever request drew it. Phase 2's HTML body is a proxy's error page
    /// behind a 200, which nothing in the pin produces and `post_once` accepts,
    /// because that is the shape the parser swallows.
    ///
    /// Phase 1 is the boundary Q808 set and this row does not move: a clear the
    /// service answered `Success` for, whose read cannot then be verified,
    /// fails where it stands instead of walking on. Phase 2 is the walk the
    /// predicate's own comment claims: a refused clear sends it to the next
    /// session, and with nothing left to probe the settle fails carrying the
    /// readout. Neither phase records a cleared row.
    #[tokio::test]
    async fn a_verify_reply_that_is_neither_null_nor_a_row_stays_a_failure() {
        // Phase 1: the pin's recorded refusal behind a clear that succeeded.
        let left = session(0x812_0000_0000_0000_0000_0000_0000_0009);
        let behind = session(0x812_0000_0000_0000_0000_0000_0000_000a);
        let refusal = recorded_step("getagents missing list");
        assert_eq!(
            refusal["body"].as_str().expect("the step's body"),
            "METHOD=getagents",
            "the recorded refusal is not of a getagents request"
        );
        let refused = hex(refusal["reply"].as_str().expect("the step's reply"));
        let refused = String::from_utf8(refused).expect("the recorded reply is UTF-8");
        assert!(refused.contains(">Failure<"), "{refused}");
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            // Both sessions hold a store row, so the newest clear answers
            // `Success` and removes the row it named.
            store: vec![
                stub_row(&left.to_string(), crate::live::ESTATE_OWNER),
                stub_row(&behind.to_string(), crate::live::ESTATE_OWNER),
            ],
            getagents_reply: Some(refused),
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), behind);
        context.ledger.record(owner(), left);
        let error = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap_err();
        assert!(error.contains("still there"), "{error}");
        assert!(error.contains("answered Success"), "{error}");
        // The readout says whose row the service is holding, and the walk
        // stopped at the session it had just cleared: `behind` is the older
        // login and was never probed. A recovery that read the refusal as
        // "gone" would have reported `Cleared` here and recorded `left`.
        assert!(
            error.contains(&format!(
                "session {left} region {REGION} user {}",
                crate::live::ESTATE_OWNER
            )),
            "{error}"
        );
        assert!(error.contains("reported 1 row(s)"), "{error}");
        let seen = state.lock().unwrap().seen.clone();
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert!(
            seen.iter()
                .all(|body| !body.contains(&format!("SessionID={behind}"))),
            "the walk went on past a Success it could not verify: {seen:?}"
        );
        assert_eq!(context.ledger.recovered_count(), 0);
        assert!(context.ledger.drain_cleared().is_empty());
        drop(seen);
        stub.abort();
        let _ = stub.await;

        // Phase 2: a body the parser reads as no result, behind a refused clear.
        let older = session(0x812_0000_0000_0000_0000_0000_0000_000b);
        let newest = session(0x812_0000_0000_0000_0000_0000_0000_000c);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            // Both store-less `BySessionCache` entries, so the probe answers a
            // row for each and both clears are refused.
            session_cache: vec![
                stub_row(&older.to_string(), crate::live::ESTATE_OWNER),
                stub_row(&newest.to_string(), crate::live::ESTATE_OWNER),
            ],
            getagents_reply: Some(
                "<html><head><title>502 Bad Gateway</title></head><body></body></html>".to_string(),
            ),
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        let early = std::time::UNIX_EPOCH;
        context.ledger.record_at(owner(), older, early);
        context
            .ledger
            .record_at(owner(), newest, early + Duration::from_secs(42));
        let error = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap_err();
        assert!(error.contains("refused"), "{error}");
        // Both sessions were probed, newest first: the unreadable read sent the
        // walk on to the older one instead of reading it as a row gone, and
        // with nothing left to probe the settle fails carrying the readout.
        assert!(error.contains("reported 2 row(s)"), "{error}");
        assert!(error.contains("in 2 time(s)"), "{error}");
        assert!(
            error.contains(&format!("session {older} at 1970-01-01T00:00:00Z")),
            "{error}"
        );
        assert!(
            error.contains(&format!("session {newest} at 1970-01-01T00:00:42Z")),
            "{error}"
        );
        let seen = state.lock().unwrap().seen.clone();
        assert_eq!(seen.len(), 6, "{seen:?}");
        assert_eq!(context.ledger.recovered_count(), 0);
        assert!(context.ledger.drain_cleared().is_empty());
        drop(seen);
        stub.abort();
        let _ = stub.await;
    }

    /// Q812: a refused clear is not the end of the recovery, because the call
    /// that refuses it is the call that removes a store-less entry. The probe
    /// answered the row and so made `inCache` true — `GetAgent` re-adds its hit
    /// to both caches before it returns (`PresenceService.cs` 193-194) and
    /// `TryGetValue` does not apply the 300000 ms expiry
    /// (`Source/OpenSim.Framework/ExpiringCacheOS.cs` 286-293) — so
    /// `LogoutAgent` removed this session's entry and the user's entry with it
    /// (113-119) whether or not its `Delete` found a row, and the store had no
    /// row for this session, which is exactly when `NullPresenceData.Delete`
    /// returns `false` (231-234) and the handler turns it into `Failure`
    /// (`PresenceServerPostHandler.cs` 129-143). The verification read then
    /// answers `null`, which is the state the settle's own predicate wants, so
    /// the run goes on. This is the occurrence the grid reported and the one this
    /// row's first pass still failed: one session in the ledger, a row the probe
    /// answered, a refusal, and no row left behind it.
    #[tokio::test]
    async fn a_refused_clear_whose_read_answers_null_goes_on() {
        let left = session(0x812_0000_0000_0000_0000_0000_0000_0005);
        // The store-less cache entry: `BySessionCache` holds the session and the
        // store does not, so the probe answers a row and the clear refuses it.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            session_cache: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(matches!(result, Recovery::Cleared), "{result:?}");
        let seen = state.lock().unwrap().seen.clone();
        // The three POSTs in order: the probe that reported the row, the clear
        // the service refused, and the verification read that found nothing. A
        // recovery that stopped at the refusal posted two and failed the run.
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert!(
            seen[0].contains(&format!("METHOD=getagent&SessionID={left}")),
            "{seen:?}"
        );
        assert!(
            seen[1].contains(&format!("METHOD=logout&SessionID={left}")),
            "{seen:?}"
        );
        assert!(
            seen[2].contains(&format!(
                "METHOD=getagents&uuids[]={}",
                crate::live::ESTATE_OWNER
            )),
            "{seen:?}"
        );
        assert_eq!(context.ledger.recovered_count(), 1);
        assert_eq!(
            context.ledger.drain_cleared(),
            vec![ferroan_bot::session_ledger::ClearedPresence {
                principal: owner(),
                session_id: left,
            }]
        );
        stub.abort();
        let _ = stub.await;
    }

    /// Q812: a row the service reports but refuses to clear does not end the
    /// recovery. The pinned service answers `getagent` from its process-wide
    /// `BySessionCache` and `logout` from the store only
    /// (`PresenceService.cs` 185-202 against 102-121 at Pin10), so the newest
    /// session can answer a row whose store row is already gone. Q808 stopped at
    /// that first match and failed the run; the harness now keeps to the older
    /// session this run also logged the user in with and clears that one. The
    /// refused clear drops the entries it read (113-119), so the verification
    /// read behind it answers the store's older row rather than `null` — and the
    /// walk goes on to it, which is the six-POST order asserted below.
    #[tokio::test]
    async fn a_row_the_service_refuses_does_not_stop_the_clear_behind_it() {
        let older = session(0x812_0000_0000_0000_0000_0000_0000_0001);
        let ghost = session(0x812_0000_0000_0000_0000_0000_0000_0002);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            // The real row is in the store; the ghost is a store-less
            // `BySessionCache` entry, the shape the pin's own guards leave.
            store: vec![stub_row(&older.to_string(), crate::live::ESTATE_OWNER)],
            session_cache: vec![stub_row(&ghost.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        // Login order, so the newest-first walk meets the ghost before the row
        // behind it.
        context
            .ledger
            .record_at(owner(), older, std::time::UNIX_EPOCH);
        context.ledger.record_at(
            owner(),
            ghost,
            std::time::UNIX_EPOCH + Duration::from_secs(5),
        );
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(matches!(result, Recovery::Cleared), "{result:?}");
        let seen = state.lock().unwrap().seen.clone();
        let logouts: Vec<String> = seen
            .iter()
            .filter(|body| body.contains("METHOD=logout"))
            .cloned()
            .collect();
        // The refused clear is posted and then the one behind it, newest first.
        assert_eq!(logouts.len(), 2, "{seen:?}");
        assert!(
            logouts[0].contains(&format!("SessionID={ghost}")),
            "{seen:?}"
        );
        assert!(
            logouts[1].contains(&format!("SessionID={older}")),
            "{seen:?}"
        );
        // The whole walk, POST by POST: three per candidate — the probe that
        // reported the row, the clear, and the verification read — newest
        // first. The ghost's verification read answers the store's older row,
        // so the walk continues instead of ending at the refusal; a recovery
        // that skipped the read after a refused clear posted four bodies here
        // and cleared nothing.
        let user = crate::live::ESTATE_OWNER;
        assert_eq!(
            seen,
            vec![
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getagent&SessionID={ghost}"),
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=logout&SessionID={ghost}"),
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getagents&uuids[]={user}"),
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getagent&SessionID={older}"),
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=logout&SessionID={older}"),
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getagents&uuids[]={user}"),
            ],
            "{seen:?}"
        );
        assert_eq!(
            context.ledger.drain_cleared(),
            vec![ferroan_bot::session_ledger::ClearedPresence {
                principal: owner(),
                session_id: older,
            }]
        );
        stub.abort();
        let _ = stub.await;
    }

    /// Q812: when nothing this run logged in clears, the failure names the row
    /// the service reported — session id, region id and user in full — and every
    /// session this run logged the user in with with the instant of each. The
    /// complete ids are the point: the eight-character prefix `cleared_line`
    /// prints cannot say whose row the service is holding, which is the one
    /// question this failure has to answer. The state is the one the pin can
    /// actually leave: both of this run's sessions are store-less
    /// `BySessionCache` entries, so both clears are refused, and the store
    /// holds a row for a session this run never logged in — Q808's boundary,
    /// not the harness's to clear — so the verification read behind every
    /// refused clear keeps answering a row and the walk runs to its end.
    #[tokio::test]
    async fn the_failure_names_the_row_and_every_session_with_its_time() {
        let first = session(0x812_0000_0000_0000_0000_0000_0000_0003);
        let last = session(0x812_0000_0000_0000_0000_0000_0000_0004);
        let stranger = session(0x812_0000_0000_0000_0000_0000_0000_0007);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&stranger.to_string(), crate::live::ESTATE_OWNER)],
            session_cache: vec![
                stub_row(&first.to_string(), crate::live::ESTATE_OWNER),
                stub_row(&last.to_string(), crate::live::ESTATE_OWNER),
            ],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        let early = std::time::UNIX_EPOCH;
        let late = early + Duration::from_secs(42);
        context.ledger.record_at(owner(), first, early);
        context.ledger.record_at(owner(), last, late);
        let error = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap_err();
        assert!(error.contains("refused"), "{error}");
        // Both rows the service reported, each in full.
        assert!(
            error.contains(&format!(
                "session {first} region {REGION} user {}",
                crate::live::ESTATE_OWNER
            )),
            "{error}"
        );
        assert!(
            error.contains(&format!(
                "session {last} region {REGION} user {}",
                crate::live::ESTATE_OWNER
            )),
            "{error}"
        );
        // Both sessions this run logged in, each with its instant, in login order.
        assert!(
            error.contains(&format!("session {first} at 1970-01-01T00:00:00Z")),
            "{error}"
        );
        assert!(
            error.contains(&format!("session {last} at 1970-01-01T00:00:42Z")),
            "{error}"
        );
        assert!(error.contains("reported 2 row(s)"), "{error}");
        assert!(error.contains("in 2 time(s)"), "{error}");
        // Inside the bound the two counts are the same number, and the clause
        // that says so is part of the text rather than implied by it.
        assert!(
            error.contains("probed the 2 newest of them, listed oldest first"),
            "{error}"
        );
        assert_eq!(context.ledger.recovered_count(), 0);
        stub.abort();
        let _ = stub.await;
    }

    /// Q812: the bound on one recovery's candidates. A ledger longer than
    /// `RECOVERY_CANDIDATES` reports the drop through `ferroan_diag` and probes
    /// only the newest bound of them, so a failed settle posts a bounded number
    /// of forms whatever the invocation logged in.
    #[tokio::test]
    async fn the_recovery_probes_only_the_newest_bound_of_sessions_and_reports_the_drop() {
        ensure_probe_readout();
        let total = RECOVERY_CANDIDATES + 6;
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            // Nothing answers a row, in the store or in either cache, so the
            // walk ends at `Kept` and the only thing under observation is how
            // many probes it posted.
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        let base = std::time::UNIX_EPOCH;
        for index in 0..total {
            context.ledger.record_at(
                owner(),
                uuid::Uuid::from_u128(0x812_0000_0000_0000_0000_0000_0000_0100 + index as u128),
                base + Duration::from_secs(index as u64),
            );
        }
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(
            matches!(result, Recovery::Kept(reason) if reason == RECOVERY_NOT_A_SESSION),
            "{result:?}"
        );
        let seen = state.lock().unwrap().seen.clone();
        let probes = seen
            .iter()
            .filter(|body| body.contains("METHOD=getagent"))
            .count();
        // The documented value is asserted literally, not read back from the
        // constant under test: a bound loosened or tightened reddens here and
        // has to be re-recorded in `docs/limits/grid.recovery-candidates.md`
        // in the same change.
        assert_eq!(
            probes, 64,
            "the recovery probed {} of {} sessions in the ledger",
            probes, total
        );
        assert!(
            probes < total,
            "the bound did not bind: {probes} of {total}"
        );
        assert!(
            seen.iter().all(|body| !body.contains("METHOD=logout")),
            "{seen:?}"
        );
        // The report's own fields rather than a substring of the whole render:
        // the id, the kind, the action, the bound, the count that crossed it
        // and the route, which is what `ferroan_diag` logs for the id.
        let rendered = ferroan_diag::render();
        assert!(
            rendered.contains(&format!(
                "limit grid.recovery-candidates hard drop configured=64 observed={total} route=presence"
            )),
            "{rendered}"
        );
        let metrics = ferroan_diag::metrics();
        assert!(
            metrics.contains("limit=\"grid.recovery-candidates\",action=\"drop\""),
            "{metrics}"
        );
        stub.abort();
        let _ = stub.await;
    }

    /// Q812: the bound reaches the failure's own text. A ledger longer than
    /// `RECOVERY_CANDIDATES` in which every probed session answers a row and
    /// every `LogoutAgent` is refused ends in the readout above, and that text
    /// names the newest bound of the sessions and no others — the count
    /// `docs/limits/grid.recovery-candidates.md` documents — carrying the
    /// ledger's whole length as a figure and not as a list.
    #[tokio::test]
    async fn the_failure_readout_names_the_bound_of_sessions_not_the_ledger() {
        let total = RECOVERY_CANDIDATES + 6;
        let sessions: Vec<uuid::Uuid> = (0..total)
            .map(|index| {
                uuid::Uuid::from_u128(0x812_0000_0000_0000_0000_0000_0000_0200 + index as u128)
            })
            .collect();
        let stranger = session(0x812_0000_0000_0000_0000_0000_0000_0008);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            // Every one of the sessions is a store-less cache entry, so every
            // probe answers a row and every clear is refused, and the store
            // holds a row for a session this run never logged in — which keeps
            // the verification read behind each refused clear non-null and
            // runs the walk to the end of its window.
            store: vec![stub_row(&stranger.to_string(), crate::live::ESTATE_OWNER)],
            session_cache: sessions
                .iter()
                .map(|value| stub_row(&value.to_string(), crate::live::ESTATE_OWNER))
                .collect(),
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        let base = std::time::UNIX_EPOCH;
        for (index, value) in sessions.iter().enumerate() {
            context
                .ledger
                .record_at(owner(), *value, base + Duration::from_secs(index as u64));
        }
        let error = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap_err();
        // The two counts the readout carries: what the service reported for the
        // sessions it probed, and what the ledger holds altogether.
        assert!(error.contains("reported 64 row(s)"), "{error}");
        assert!(error.contains(&format!("in {total} time(s)")), "{error}");
        assert!(
            error.contains("probed the 64 newest of them, listed oldest first"),
            "{error}"
        );
        // The newest bound of the sessions is named and the older ones past it
        // are not. A uuid reaches the text only if the walk probed it, in
        // either its reported-row line or its login line.
        for (index, value) in sessions.iter().enumerate() {
            let named = error.contains(&value.to_string());
            assert_eq!(
                named,
                index >= total - RECOVERY_CANDIDATES,
                "session {value} at ledger index {index} of {total} named={named}"
            );
        }
        stub.abort();
        let _ = stub.await;
    }

    /// A session id that is not one this run logged in stays a failure: an
    /// empty ledger, a ledger whose sessions the row is not, and a row that
    /// belongs to another user all refuse the clear and post nothing.
    #[tokio::test]
    async fn a_session_this_run_did_not_log_in_stays_a_failure() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0005);
        let other = session(0x808_0000_0000_0000_0000_0000_0000_0006);
        let stranger = uuid::Uuid::parse_str("99999999-9999-4999-8999-999999999999").unwrap();

        // Phase 1: this run logged nobody in.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(
            matches!(result, Recovery::Kept(reason) if reason == RECOVERY_NOT_A_SESSION),
            "{result:?}"
        );
        assert!(state.lock().unwrap().seen.is_empty(), "a clear was posted");
        stub.abort();
        let _ = stub.await;

        // Phase 2: the row is a session this run never logged in.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), other);
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(
            matches!(result, Recovery::Kept(reason) if reason == RECOVERY_NOT_A_SESSION),
            "{result:?}"
        );
        let seen = state.lock().unwrap().seen.clone();
        assert!(
            seen.iter()
                .any(|body| body.contains(&format!("SessionID={other}"))),
            "the run's session was not probed: {seen:?}"
        );
        assert!(
            seen.iter().all(|body| !body.contains("METHOD=logout")),
            "{seen:?}"
        );
        drop(seen);
        stub.abort();
        let _ = stub.await;

        // Phase 3: the row belongs to another user.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), &stranger.to_string())],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(
            matches!(result, Recovery::Kept(reason) if reason == RECOVERY_NOT_A_SESSION),
            "{result:?}"
        );
        let seen = state.lock().unwrap().seen.clone();
        assert!(
            seen.iter().all(|body| !body.contains("METHOD=logout")),
            "{seen:?}"
        );
        stub.abort();
        let _ = stub.await;
    }

    /// The recovery happens at most once per user per run: the second
    /// leftover for the same user stays a failure.
    #[tokio::test]
    async fn the_recovery_happens_once_per_user_per_run() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_0007);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), left);
        let first = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(matches!(first, Recovery::Cleared), "{first:?}");
        // A second lost logout for the same user leaves a fresh row.
        state
            .lock()
            .unwrap()
            .store
            .push(stub_row(&left.to_string(), crate::live::ESTATE_OWNER));
        let second = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(
            matches!(second, Recovery::Kept(reason) if reason == RECOVERY_ALREADY_USED),
            "{second:?}"
        );
        let seen = state.lock().unwrap().seen.clone();
        assert_eq!(
            seen.iter()
                .filter(|body| body.contains("METHOD=logout"))
                .count(),
            1,
            "{seen:?}"
        );
        assert_eq!(context.ledger.recovered_count(), 1);
        stub.abort();
        let _ = stub.await;
    }

    /// The cleared session is the newest one this run logged in: the pin
    /// deletes the previous row at the next login, so the leftover the lost
    /// logout named is the last session.
    #[tokio::test]
    async fn the_newest_session_is_the_one_the_lost_logout_named() {
        let older = session(0x808_0000_0000_0000_0000_0000_0000_0008);
        let newest = session(0x808_0000_0000_0000_0000_0000_0000_0009);
        // Both sessions answer the probe, and the store holds only the newest
        // row: the pin's `LoginAgent` deletes every store row for the user
        // before it stores the new one (70-78, 88), so the older session
        // answers from `BySessionCache` alone — the store-less entry Q812 is
        // about (`PresenceService.cs` 70-78 under the `if(inCache)` at 73).
        // What that shape proves is the probe order and nothing else. An
        // oldest-first harness probes the older session, is refused on it and
        // then clears the newest, because Q812's verification read answers the
        // store's row and sends the walk on — so it ends on the same cleared
        // row this harness does, and the assertion below that the older session
        // was never probed is the only witness of the order. Q808's comment
        // claimed the fixture made an oldest-first harness clear the wrong
        // session; the read Q812 added is what falsified that, and the comment
        // says what the fixture proves now rather than what it proved before.
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&newest.to_string(), crate::live::ESTATE_OWNER)],
            session_cache: vec![stub_row(&older.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let context = SettleContext {
            ledger: std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new()),
            directory: None,
        };
        context.ledger.record(owner(), older);
        context.ledger.record(owner(), newest);
        let result = recover_lost_logout(&uri, crate::live::ESTATE_OWNER, &context)
            .await
            .unwrap();
        assert!(matches!(result, Recovery::Cleared), "{result:?}");
        let seen = state.lock().unwrap().seen.clone();
        let logout = seen
            .iter()
            .find(|body| body.contains("METHOD=logout"))
            .expect("a clear was posted");
        assert!(logout.contains(&format!("SessionID={newest}")), "{logout}");
        assert!(
            !seen.iter().any(|body| body.contains("METHOD=getagent")
                && body.contains(&format!("SessionID={older}"))),
            "the older session was probed first: {seen:?}"
        );
        assert_eq!(context.ledger.drain_cleared()[0].session_id, newest);
        stub.abort();
        let _ = stub.await;
    }

    /// Q808: the recovery runs on the bytes the Pin10 presence handler
    /// recorded. `fixtures/presence/service.json` holds the oracle's request
    /// bodies and reply bytes at Pin10 `7dbaf74dd6` (its own `pin` field,
    /// asserted below; regenerate with `cargo xtask presence service-generate`).
    /// All three request bodies the recovery posts are asserted byte-for-byte
    /// against the recording — the `getagent` probe (`after logout`), the
    /// `LogoutAgent` clear (`logout`) and the `getagents` verify (`no known
    /// users`) — and the replies the stub serves are recorded bytes: the
    /// `Success` from `logout`, the `null` from `no known users`, and the row
    /// shape from `local login`. The recovery runs twice over those six
    /// connections: once with the clear answered `Success`, and once — on a
    /// fresh ledger, because the recovery is once per user per run — with the
    /// clear answered by `repeat logout`, the pin's own `Failure` for the
    /// byte-identical request. That second run is Q812's refused clear, and it
    /// is the only shape the recording carries for one. Two disclosures. The
    /// recording logged session `…0007` out without ever probing `getagent` for
    /// it, so no row reply for that exact session exists; the stub serves the
    /// pin's recorded row reply shape for the probe, which the production
    /// parser reads through the real `parse_xml_response` path. And the
    /// recorded `repeat logout` reached `Failure` with `BySessionCache` already
    /// empty, where Q812's occurrence reaches the same bytes with a store-less
    /// cache entry the probe made `inCache`; the handler returns the service's
    /// boolean and nothing else (`PresenceServerPostHandler.cs` 129-143), so
    /// the two are the same bytes and no recording can tell them apart — which
    /// is why the state-driven stub in this module carries the difference.
    /// A key-casing, envelope or form-order difference reddens this test.
    #[tokio::test]
    async fn the_recovery_runs_on_the_pins_recorded_presence_replies() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/presence/service.json"),
        )
        .expect("the presence service fixture");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("fixture json");
        assert_eq!(
            fixture["pin"].as_str().expect("the fixture's pin"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the presence fixture was recorded at another pin; re-read the handlers there"
        );
        let steps = fixture["steps"].as_array().expect("fixture steps");
        let step = |label: &str| {
            steps
                .iter()
                .find(|entry| entry["label"].as_str() == Some(label))
                .unwrap_or_else(|| panic!("the fixture has no {label:?} step"))
        };
        let row = step("local login");
        let logged_out = step("logout");
        let after = step("after logout");
        let known = step("no known users");
        let refusal = step("repeat logout");
        let row_reply = hex(row["reply"].as_str().expect("row reply"));
        let logout_reply = hex(logged_out["reply"].as_str().expect("logout reply"));
        let null_reply = hex(known["reply"].as_str().expect("null reply"));
        let refusal_reply = hex(refusal["reply"].as_str().expect("refusal reply"));
        let after_body = after["body"].as_str().expect("after body").to_string();
        let logout_body = logged_out["body"]
            .as_str()
            .expect("logout body")
            .to_string();
        let known_body = known["body"].as_str().expect("known body").to_string();

        // The recorded IDs: the principal from the row reply's UserID, the
        // session from the logout request.
        let reply = String::from_utf8_lossy(&row_reply).into_owned();
        let principal = reply
            .split("<UserID>")
            .nth(1)
            .and_then(|rest| rest.split("</UserID>").next())
            .expect("the row reply carries a UserID")
            .to_string();
        let session = logout_body
            .split("SessionID=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .expect("the logout request carries a SessionID")
            .to_string();
        // The guards on the recorded shapes the recovery reads.
        assert!(reply.contains("<result type=\"List\">"), "{reply}");
        assert!(
            reply.contains(&format!("<UserID>{principal}</UserID>")),
            "{reply}"
        );
        assert!(
            String::from_utf8_lossy(&logout_reply).contains(">Success<"),
            "the logout reply"
        );
        assert!(
            String::from_utf8_lossy(&null_reply).contains(">null<"),
            "the getagents reply"
        );
        assert!(
            known_body.contains(&format!("uuids[]={principal}")),
            "{known_body}"
        );
        assert!(
            after_body.contains(&format!("SessionID={session}")),
            "{after_body}"
        );
        assert!(
            String::from_utf8_lossy(&refusal_reply).contains(">Failure<"),
            "the refusal reply"
        );
        // The pin's refusal is of the same request as its `Success`, asserted
        // rather than assumed: the handler returns the service's boolean and
        // nothing else (`PresenceServerPostHandler.cs` 129-143), so the two
        // replies are the only difference and the second run below changes no
        // other byte.
        assert_eq!(
            refusal["body"].as_str(),
            Some(logout_body.as_str()),
            "the recording's refusal is not of the same request as its Success"
        );

        // The stub serves the recorded reply bytes and records the bodies
        // the recovery posts.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let probe = format!("METHOD=getagent&SessionID={session}");
        let clear = format!("METHOD=logout&SessionID={session}");
        let verify = format!("METHOD=getagents&uuids[]={principal}");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        let server = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            // Six connections: the recovery's three POSTs twice, the second
            // time with the clear answered by the recorded refusal.
            for served in 0..6usize {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let request = read_http(&mut socket).await;
                let body = request
                    .split_once("\r\n\r\n")
                    .map(|(_, body)| body.to_string())
                    .unwrap_or_default();
                let refusing = served >= 3;
                let reply: &[u8] = if body.contains(&probe) {
                    &row_reply
                } else if body.contains(&clear) {
                    if refusing {
                        &refusal_reply
                    } else {
                        &logout_reply
                    }
                } else if body.contains(&verify) {
                    &null_reply
                } else {
                    &[]
                };
                recorder.lock().unwrap().push(body);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(reply).await;
                let _ = socket.shutdown().await;
            }
        });
        let principal_uuid = uuid::Uuid::parse_str(&principal).expect("a uuid");
        let session_uuid = uuid::Uuid::parse_str(&session).expect("a uuid");
        let ledger = Arc::new(ferroan_bot::session_ledger::SessionLedger::new());
        ledger.record(principal_uuid, session_uuid);
        let context = SettleContext {
            ledger: Arc::clone(&ledger),
            directory: None,
        };
        let result = recover_lost_logout(&uri, &principal, &context)
            .await
            .expect("the recorded replies must clear the row");
        assert!(matches!(result, Recovery::Cleared), "{result:?}");
        let bodies = seen.lock().unwrap().clone();
        assert_eq!(bodies.len(), 3, "{bodies:?}");
        assert_eq!(bodies[0], after_body, "the probe is not the pin's bytes");
        assert_eq!(bodies[1], logout_body, "the clear is not the pin's bytes");
        assert_eq!(bodies[2], known_body, "the verify is not the pin's bytes");
        assert_eq!(
            ledger.drain_cleared()[0].session_id,
            session_uuid,
            "the recorded session is the one cleared"
        );
        // The second run: the same three POSTs, and the clear answered with the
        // pin's recorded `Failure` for the byte-identical request. The
        // verification read then answers the recorded `null`, so the run goes
        // on — which is Q812's fix on the pin's own bytes, and the run a
        // recovery that stopped at a refusal would have failed. A fresh ledger
        // because the recovery is once per user per run.
        let refusal_ledger = Arc::new(ferroan_bot::session_ledger::SessionLedger::new());
        refusal_ledger.record(principal_uuid, session_uuid);
        let refusal_context = SettleContext {
            ledger: Arc::clone(&refusal_ledger),
            directory: None,
        };
        let second_result = recover_lost_logout(&uri, &principal, &refusal_context)
            .await
            .expect("a refused clear whose read answers null must not fail the run");
        assert!(
            matches!(second_result, Recovery::Cleared),
            "{second_result:?}"
        );
        let bodies = seen.lock().unwrap().clone();
        assert_eq!(bodies.len(), 6, "{bodies:?}");
        assert_eq!(
            bodies[3], after_body,
            "the second probe is not the pin's bytes"
        );
        assert_eq!(
            bodies[4], logout_body,
            "the second clear is not the pin's bytes"
        );
        assert_eq!(
            bodies[5], known_body,
            "the second verify is not the pin's bytes"
        );
        assert_eq!(
            refusal_ledger.drain_cleared()[0].session_id,
            session_uuid,
            "the refused clear is the one the ledger records as recovered"
        );
        server.abort();
        let _ = server.await;
    }

    /// The end-to-end wiring: `run_scenarios` settles after the scenario,
    /// recovers the lost logout at its window's deadline, and leaves the
    /// cleared row in the shared ledger, where the invocation's report
    /// drains it beside the summary count — so a counted recovery always
    /// has its naming line, from any bot run of the invocation.
    #[tokio::test]
    async fn run_scenarios_leaves_the_cleared_row_for_the_readout() {
        let left = session(0x808_0000_0000_0000_0000_0000_0000_000a);
        let state = Arc::new(Mutex::new(StubState {
            offline: true,
            store: vec![stub_row(&left.to_string(), crate::live::ESTATE_OWNER)],
            ..Default::default()
        }));
        let (uri, stub) = spawn_stub(state.clone()).await;
        let ledger = std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new());
        ledger.record(owner(), left);
        let context = SettleContext {
            ledger: std::sync::Arc::clone(&ledger),
            directory: None,
        };
        let output = run_scenarios(
            "login",
            &uri,
            &uri,
            &context,
            // One poll reaches the bound with the row still there, so the
            // recovery runs whatever the host's speed (Q940).
            SettleBound::Polls(1),
            |_name| std::future::ready(Ok("login: pass".to_string())),
        )
        .await
        .unwrap();
        assert!(output.contains("login: pass"), "{output}");
        assert!(output.contains("live: run passed"), "{output}");
        assert_eq!(ledger.recovered_count(), 1);
        let readout = recovery_readout(&ledger);
        assert_eq!(readout.len(), 2, "{readout:?}");
        assert!(
            readout[0].contains("harness: cleared the leftover presence row for Test User"),
            "{readout:?}"
        );
        assert!(
            readout[0].contains(&format!("(session {}...", &left.to_string()[..8])),
            "{readout:?}"
        );
        assert!(
            !readout[0].contains(&left.to_string()),
            "the full session id reached the report: {}",
            readout[0]
        );
        assert_eq!(
            readout[1],
            "presence logouts recovered from a leftover row: 1"
        );
        assert_eq!(
            recovery_readout(&ledger),
            vec!["presence logouts recovered from a leftover row: 1".to_string()],
            "the naming line drained once; the count is the ledger's and stays"
        );
        let seen = state.lock().unwrap().seen.clone();
        assert!(
            seen.iter().any(|body| body.contains("METHOD=logout")),
            "{seen:?}"
        );
        stub.abort();
        let _ = stub.await;
    }

    /// The readout is empty while nothing was recovered, so the report adds
    /// neither a naming line nor a count.
    #[test]
    fn the_recovery_readout_is_empty_until_a_recovery_is_counted() {
        let ledger = ferroan_bot::session_ledger::SessionLedger::new();
        assert!(recovery_readout(&ledger).is_empty());
        ledger.mark_recovered(owner(), session(0x808_0000_0000_0000_0000_0000_0000_000e));
        let readout = recovery_readout(&ledger);
        assert_eq!(readout.len(), 2, "{readout:?}");
        assert!(
            readout[0].starts_with("harness: cleared the leftover presence row"),
            "{readout:?}"
        );
        assert_eq!(
            readout[1],
            "presence logouts recovered from a leftover row: 1"
        );
    }

    /// The report line names the account and carries a prefix of the session
    /// only: the session id is a credential and stays out of the public run
    /// report.
    #[test]
    fn the_report_line_names_the_account_and_only_a_session_prefix() {
        let ledger = ferroan_bot::session_ledger::SessionLedger::new();
        let chat = uuid::Uuid::parse_str(crate::live::CHAT_USER).unwrap();
        let stranger = uuid::Uuid::from_u128(7);
        let left = session(0x808_0000_0000_0000_0000_0000_0000_000b);
        ledger.mark_recovered(owner(), left);
        let lines = cleared_lines(&ledger);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("Test User"), "{}", lines[0]);
        assert!(lines[0].contains(&left.to_string()[..8]), "{}", lines[0]);
        assert!(
            !lines[0].contains(&left.to_string()),
            "the full session id reached the report: {}",
            lines[0]
        );
        assert_eq!(
            recovery_summary(&ledger).as_deref(),
            Some("presence logouts recovered from a leftover row: 1")
        );
        ledger.mark_recovered(chat, session(0x808_0000_0000_0000_0000_0000_0000_000c));
        ledger.mark_recovered(stranger, session(0x808_0000_0000_0000_0000_0000_0000_000d));
        assert_eq!(
            recovery_summary(&ledger).as_deref(),
            Some("presence logouts recovered from a leftover row: 3")
        );
        let lines = cleared_lines(&ledger);
        assert_eq!(lines.len(), 2);
        assert!(
            lines.iter().any(|line| line.contains("Chat Bot")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("the harness account")),
            "{lines:?}"
        );
        assert!(
            lines.iter().all(|line| !line
                .contains(&session(0x808_0000_0000_0000_0000_0000_0000_000c).to_string())),
            "{lines:?}"
        );
        assert!(recovery_summary(&ferroan_bot::session_ledger::SessionLedger::new()).is_none());
    }
}
