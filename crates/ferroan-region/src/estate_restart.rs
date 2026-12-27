// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Region/RestartModule.cs
//     (`ScheduleRestart` 119–176 with its stop-and-reschedule 121–125 and its
//     no-presence branch 134–141, the countdown ladder 143–156, `DoOneNotice`
//     178–220, `SetTimer` 222–243, `OnTimer` 245–258, `DelayRestart` 260–283,
//     `AbortRestart` 285–298, `CreateMarkerFile` 332–350 and `CountAgents`
//     352–380)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (`HandleEstateRestartSimRequest` 758–785, the `AllowRegionRestartFromClient`
//     gate 760–764, the `-1` delay and its `m_delayCount > 3` cap 769–777, and
//     the 783 schedule that arms the same module the admin door's does)
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//     (`XmlRpcRestartMethod`'s cancel 331–337, whose 333 hands `AbortRestart`
//     the text 291–292 notifies with, and its 386 schedule)
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//     (`SendNotificationToUsersInRegion` 189–195, the delay's notification)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (`RestartNow` 1498–1515,
//     the restart the countdown ends in)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's region-restart countdown (Q726, P5.19).
//!
//! A viewer's `restart` command (`LLClientView.cs` 11126–11136, the
//! `OnEstateRestartSimRequest` raise) reaches
//! `EstateManagementModule.HandleEstateRestartSimRequest` (758–785), which gates
//! on `AllowRegionRestartFromClient`, sends the disabled alert, and otherwise
//! calls `IRestartModule.ScheduleRestart`, `DelayRestart` (`-1`) or nothing. This
//! module is the `IRestartModule` half: the countdown ladder
//! (`RestartModule.cs` 119–258) that posts one `RegionRestartSeconds` notice per
//! rung to every root client and ends in the region's restart, and the `-1`
//! delay (260–283) and abort (285–298) around it.
//!
//! Q692 read this module for the remote-admin restart door and left the ladder,
//! its marker file and its notices unported (`notice/q692-remote-admin-...md`);
//! the admin door is [`crate::region_lifecycle`], a one-shot schedule, and this
//! is the viewer's multi-rung ladder beside it. Both end at the same stop: the
//! ladder's last hop is [`crate::region_restart::request`], the one door Q802
//! extends to save script state before the region stops, so a viewer countdown
//! and an admin restart restart the region the same way.
//!
//! The ladder is a pure [`Ladder`] state machine the worker drives one step at a
//! time, and the worker is one long-lived task per start reached through the
//! process-wide command slot below, the shape [`crate::region_restart`] and
//! [`crate::region_lifecycle`] take. [`spawn`] installs the slot for the start
//! now running; [`schedule`], [`delay`] and [`abort`] are the three commands the
//! dispatch arm and the remote-admin cancel send into it.
//!
//! Three things the pin does are not reproduced and are recorded in
//! [docs/found/Q726.md](../../../docs/found/Q726.md): the empty-region
//! short-circuits (`ScheduleRestart` 134–141 and `OnTimer` 248–255 under
//! `SkipDelayOnEmptyRegion`), a negative countdown — the pin reads `m_Alerts[0]`
//! at 166 and throws on the empty list, where this stands down — and the
//! countdown bound, which refuses a countdown past a week under
//! `estate.restart-countdown` rather than build the ladder the pin would.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Duration;
use std::time::Instant;

use ferroan_diag::{self, ESTATE_RESTART_COMMANDS, ESTATE_RESTART_COUNTDOWN, Kind};
use ferroan_scene::TerrainFrame;
use tokio::sync::mpsc;

use crate::region_restart;

/// The longest countdown the ladder is built for (`estate.restart-countdown`).
///
/// `RestartModule.ScheduleRestart` (143–153) walks the seconds down to zero by
/// 120, 30 and 15, so an `int` countdown near `i32::MAX` builds a ladder of some
/// eighteen million rungs. A week is the longest countdown a region restart is
/// for; past it the command is refused under the limit rather than built.
const MAX_COUNTDOWN_SECONDS: i32 = 604_800;

/// The commands the worker's queue holds (`estate.restart-commands`).
///
/// The depth the estate connector's send queue holds
/// (`estate.post-queue`), drained by one long-lived task. A full queue refuses
/// the command under the limit; the pin has no queue here, `ScheduleRestart`
/// running on the caller's thread.
const COMMAND_QUEUE: usize = 16;

/// The seconds `-1` adds to a running countdown (`DelayRestart`'s argument,
/// `EstateManagementModule.cs` 775).
const DELAY_SECONDS: i32 = 3600;

/// The most `-1` delays one region takes (`m_delayCount > 3`,
/// `EstateManagementModule.cs` 772). The fourth and every later `-1` is ignored.
const MAX_DELAYS: i32 = 3;

/// The notification the delay sends to every root client
/// (`DialogModule.cs` 189–195 through `DelayRestart` 267–270).
const DELAY_MESSAGE: &str = "Region restart has been delayed.";

/// The notification the operator's cancel sends to every root client
/// (`DialogModule.cs` 189–195 through `AbortRestart` 291–292), and the text
/// `RemoteAdminPlugin.cs` 333 hands that call:
/// `"Region restart has been aborted\n"`, newline and all, since the pin sends
/// the string as it is. The console's own abort (`RestartModule.cs` 312–318)
/// passes `String.Empty` unless the operator typed text and so stays silent;
/// ferroan has no console door for the ladder, and [`Command::Abort`] carries
/// the message the way the pin's parameter does.
pub const ABORT_MESSAGE: &str = "Region restart has been aborted\n";

/// One command the dispatch arm or the remote-admin cancel sends to the worker.
enum Command {
    /// `ScheduleRestart(seconds)` (119), a countdown other than `-1`.
    Schedule(i32),
    /// `DelayRestart(3600)` (260), the `-1` command.
    Delay,
    /// `AbortRestart(message)` (285), the remote-admin cancel, carrying the text
    /// 291–292 notifies with and whether the pin's one countdown timer had its
    /// other Ferroan half standing.
    ///
    /// The pin holds one `m_CountdownTimer` (46) for both doors that arm it — the
    /// admin's `ScheduleRestart` (`RemoteAdminPlugin.cs` 386) and the viewer's
    /// (`EstateManagementModule.cs` 783) — so `AbortRestart`'s 287 guard reads
    /// one object and one object alone. Ferroan splits that timer in two, and the
    /// flag is the half the caller owns: `region_lifecycle`'s one-shot, stopped
    /// the moment before this command was queued. Either half standing is the
    /// pin's timer standing, so either means 291–292 notifies.
    Abort {
        message: String,
        other_standing: bool,
    },
}

/// What the worker does for one [`Ladder`] step, after any notification.
#[derive(Debug, PartialEq)]
enum Step {
    /// Post this rung's notice to every root client, then run the next step
    /// after `interval` (`SetTimer` 222–231).
    Notice { seconds: i32, interval: Duration },
    /// Run the next step after `interval` without posting — the delay's silent
    /// pop (`DoOneNotice(false)` 280).
    Wait { interval: Duration },
    /// The countdown is over: fire the region's restart door now (`RestartNow`
    /// 130, 139, 169, 183, 252).
    Restart,
    /// Nothing stands; the deadline, if any, is dropped.
    Idle,
    /// The command returned before the pin reached the timer it would have
    /// stopped, so whatever stands keeps standing and nothing is posted.
    /// `EstateManagementModule.cs` 772–773's `-1` cap returns ahead of
    /// `DelayRestart` and leaves `m_CountdownTimer` running; the worker stores
    /// what [`apply`] answers, so this is the one step that answers the deadline
    /// it was given rather than one of its own.
    Keep,
}

/// One step plus the notification the pin sends alongside it, if any. The pin's
/// `DelayRestart` notifies (267–270) before it stops the timer and rebuilds
/// (272–282), and `AbortRestart` notifies inside the timer block (291–292), so
/// the notification is carried ahead of the step the worker applies.
struct Outcome {
    /// The text for [`TerrainFrame::estate_alert`] to fan out to every root
    /// client, or nothing.
    notify: Option<String>,
    /// The step the worker applies.
    step: Step,
}

/// What [`Ladder::do_one_notice`] drew: the countdown is over, or a rung with
/// the seconds to the next one.
enum Draw {
    /// `m_Alerts` is empty or its head is zero (180–185): the restart is due.
    Restart,
    /// A rung was popped (199–201). `seconds` is the rung, `interval` the
    /// seconds to the next distinct rung (219, `currentAlert - nextAlert`).
    Rung { seconds: i32, interval: i32 },
}

/// The countdown ladder, the pin's `RestartModule` fields ported to a value the
/// worker owns: `m_Alerts` and `m_CurrentAlerts` (48, 52), the `-1` counter
/// `m_delayCount` (`EstateManagementModule.cs` 771) and whether a timer stands
/// (`m_CountdownTimer != null`, 46). It is pure — no frame, no timer, no I/O —
/// so the ladder's shapes are unit-tested without a region.
struct Ladder {
    /// `m_Alerts` (48): the rungs left, descending. `DoOneNotice` pops the head.
    alerts: Vec<i32>,
    /// `m_CurrentAlerts` (52): the pristine ladder a `-1` delay restores from
    /// (275). Never popped, never updated by a delay.
    current_alerts: Vec<i32>,
    /// `m_delayCount` (`EstateManagementModule.cs` 771): the `-1` delays taken,
    /// capped at [`MAX_DELAYS`].
    delay_count: i32,
    /// Whether a countdown timer stands — the pin's `m_CountdownTimer != null`,
    /// which `DelayRestart` (262) and `AbortRestart` (287) both gate on.
    armed: bool,
}

impl Ladder {
    /// An empty ladder with no delay taken and no timer standing.
    fn new() -> Self {
        Ladder {
            alerts: Vec::new(),
            current_alerts: Vec::new(),
            delay_count: 0,
            armed: false,
        }
    }

    /// `ScheduleRestart` (119–176): stop any standing timer, then build the
    /// ladder for `seconds` and post its first notice.
    fn schedule(&mut self, seconds: i32) -> Outcome {
        // 121–125: a standing timer is stopped and dropped before anything else.
        self.armed = false;
        if seconds == 0 {
            // 127–132: CreateMarkerFile (no marker path is configured, so this
            // is the no-op at 334–335) and RestartNow.
            return Outcome {
                notify: None,
                step: Step::Restart,
            };
        }
        // The bound the free `schedule` refuses past, and a negative countdown,
        // which builds no ladder: the pin walks `while (seconds > 0)` (144), so a
        // negative leaves `times` empty and `m_Alerts[0]` at 166 throws. Ferroan
        // stands down instead of throwing (docs/found/Q726.md).
        if !(0..=MAX_COUNTDOWN_SECONDS).contains(&seconds) {
            return Outcome {
                notify: None,
                step: Step::Idle,
            };
        }
        // 143–156: the rung ladder, descending. The pin's no-presence branch
        // (134–141) is deferred: the viewer that issues `restart` is itself a
        // root presence, so `GetScenePresences().Count` is never zero on this
        // path (docs/found/Q726.md).
        let ladder = build_ladder(seconds);
        // 160–164: m_CurrentAlerts is the pristine copy a delay restores; the
        // working copy is the same descending list.
        self.current_alerts = ladder.clone();
        self.alerts = ladder;
        // 166–171 reads m_Alerts[0]; a positive countdown always built a non-empty
        // ladder whose head is above zero, so this is the pin's dead branch here.
        match self.do_one_notice() {
            // 173: the first notice; 175 arms the timer for the interval.
            Draw::Restart => Outcome {
                notify: None,
                step: Step::Restart,
            },
            Draw::Rung { seconds, interval } => {
                self.armed = true;
                Outcome {
                    notify: None,
                    step: Step::Notice {
                        seconds,
                        interval: secs(interval),
                    },
                }
            }
        }
    }

    /// `DelayRestart` (260–283), gated by the `-1` arm of
    /// `HandleEstateRestartSimRequest` (769–777): take one more delay, and if the
    /// cap allows it and a timer stands, restore the pristine ladder with the
    /// delay's seconds added, pop the head silently and re-arm.
    fn delay(&mut self) -> Outcome {
        // EstateManagementModule.cs 771: the counter is taken before the module
        // is reached, so it rises whether or not a timer stands, and nothing
        // ever resets it (77), so a countdown scheduled after the cap meets the
        // same return on its first `-1`. The `message` the handler passes (775)
        // is never read — `DelayRestart` takes one and does not use it, which
        // docs/found/Q726.md records.
        self.delay_count += 1;
        // 772–773: the cap returns *before* `DelayRestart`, so the standing
        // timer is neither stopped (272–273) nor rebuilt (275–282) and the wait
        // it armed still runs. `Step::Keep` carries that past the worker, which
        // would otherwise store the `None` an `Idle` answers and so drop the
        // countdown's deadline while `armed` stayed true.
        if self.delay_count > MAX_DELAYS {
            return Outcome {
                notify: None,
                step: Step::Keep,
            };
        }
        // 262–263: `DelayRestart` returns when no timer stands. Nothing stands,
        // so there is no wait to preserve and the worker's deadline is already
        // none — the one return here that `Idle` describes.
        if !self.armed {
            return Outcome {
                notify: None,
                step: Step::Idle,
            };
        }
        // 267–270: the notification to every root client, ahead of the stop.
        let notify = Some(DELAY_MESSAGE.to_owned());
        // 272–273: the standing timer is stopped and dropped.
        self.armed = false;
        // 275–278: the pristine ladder, the delay's seconds added, descending.
        self.alerts = self.current_alerts.clone();
        self.alerts.push(DELAY_SECONDS);
        self.alerts.sort_unstable();
        self.alerts.reverse();
        match self.do_one_notice() {
            // 280 draws with sendOut false: the head is popped without a notice.
            Draw::Restart => Outcome {
                notify,
                step: Step::Restart,
            },
            Draw::Rung { interval, .. } => {
                // 282: re-arm for the seconds to the next rung, which resumes the
                // pristine ladder — the delay pushed the restart out, it did not
                // rewrite the countdown.
                self.armed = true;
                Outcome {
                    notify,
                    step: Step::Wait {
                        interval: secs(interval),
                    },
                }
            }
        }
    }

    /// `OnTimer` (245–258): the timer fired, so draw the next notice and re-arm.
    fn on_timer(&mut self) -> Outcome {
        // The timer that fired is spent; 257 re-arms only if a rung remains.
        self.armed = false;
        match self.do_one_notice() {
            // 180–185: the ladder is over, the restart is due.
            Draw::Restart => Outcome {
                notify: None,
                step: Step::Restart,
            },
            Draw::Rung { seconds, interval } => {
                // 248–255's SkipDelayOnEmptyRegion short-circuit is deferred
                // (docs/found/Q726.md); 257 arms the next rung.
                self.armed = true;
                Outcome {
                    notify: None,
                    step: Step::Notice {
                        seconds,
                        interval: secs(interval),
                    },
                }
            }
        }
    }

    /// `AbortRestart` (285–298): stand a running countdown down. The pin's whole
    /// body up to the marker file sits inside the 287 timer guard, and 291–292's
    /// notification sits inside that block behind an empty-message test, so the
    /// operator's cancel — `RemoteAdminPlugin.cs` 331–333, which hands the call
    /// `"Region restart has been aborted\n"` — tells every root client, while a
    /// cancel that finds no timer standing, and the console's abort with no text
    /// (312–318), tell nobody.
    ///
    /// `other_standing` is the guard's other half. The pin's one
    /// `m_CountdownTimer` (46) is two objects here — this ladder's `armed` and
    /// [`crate::region_lifecycle`]'s one-shot — and 287 reads whichever stands,
    /// so the caller carries the half it stopped and the notification goes when
    /// either did. A second cancel finds both down and is silent, as 287's guard
    /// makes it.
    fn abort(&mut self, message: &str, other_standing: bool) -> Outcome {
        // 291–292: the notification, inside the timer block and behind the
        // `message != String.Empty` test. The pin has one countdown timer, so
        // this covers a viewer schedule and an admin schedule alike.
        let notify = if (self.armed || other_standing) && !message.is_empty() {
            Some(message.to_owned())
        } else {
            None
        };
        // 287–290: the standing timer is stopped and dropped.
        self.armed = false;
        // 295–297 deletes the marker file; no marker path is configured, so there
        // is none to delete (334–335).
        Outcome {
            notify,
            step: Step::Idle,
        }
    }

    /// `DoOneNotice` (178–220): pop the head rung, collapsing a run of equal
    /// heads onto the first distinct rung, and report the seconds to it. Whether
    /// the popped rung is posted is the caller's — `schedule` and `on_timer`
    /// post it as a [`Step::Notice`], `delay` pops it silently as a
    /// [`Step::Wait`] — so this helper carries no `sendOut`.
    fn do_one_notice(&mut self) -> Draw {
        // 180–185: an empty ladder or a zero head is the restart, CreateMarkerFile
        // (the no-op) and RestartNow aside.
        if self.alerts.is_empty() || self.alerts[0] == 0 {
            return Draw::Restart;
        }
        // 187–197: walk past a run of heads equal to the next rung, landing on the
        // first distinct one; with a single rung left, nextAlert stays zero.
        let mut next_alert = 0;
        while self.alerts.len() > 1 {
            if self.alerts[1] == self.alerts[0] {
                self.alerts.remove(0);
                continue;
            }
            next_alert = self.alerts[1];
            break;
        }
        // 199–201: the rung drawn is the head, now popped.
        let current_alert = self.alerts.remove(0);
        // 219: the seconds to the next rung.
        Draw::Rung {
            seconds: current_alert,
            interval: current_alert - next_alert,
        }
    }
}

/// `ScheduleRestart`'s countdown ladder (143–156): the seconds walked down by
/// 120 above 300, by 30 above 30 and by 15 to zero, then sorted descending. A
/// countdown of zero or less builds no rung.
fn build_ladder(seconds: i32) -> Vec<i32> {
    let mut times: Vec<i32> = Vec::new();
    let mut remaining = seconds;
    while remaining > 0 {
        times.push(remaining);
        if remaining > 300 {
            remaining -= 120;
        } else if remaining > 30 {
            remaining -= 30;
        } else {
            remaining -= 15;
        }
    }
    times.sort_unstable();
    times.reverse();
    times
}

/// A rung interval as a wait. An interval is always above zero — the dedup at
/// 188–197 leaves the next rung strictly below the head, and a single rung's
/// interval is the rung against zero — so the floor is only the shape
/// `SetTimer` (224) gives a non-positive interval.
fn secs(seconds: i32) -> Duration {
    Duration::from_secs(seconds.max(0) as u64)
}

/// The command slot the start now running installed, the one `OnceLock<Mutex<…>>`
/// shape [`crate::region_restart::request`] and [`crate::region_lifecycle`] take
/// so the dispatch arm and the remote-admin cancel reach the worker without a
/// handle threaded through both.
static COMMANDS: OnceLock<Mutex<Option<mpsc::Sender<Command>>>> = OnceLock::new();

fn command_sender() -> &'static Mutex<Option<mpsc::Sender<Command>>> {
    COMMANDS.get_or_init(|| Mutex::new(None))
}

/// Install the command slot for the start now running and spawn its worker, the
/// per-start shape [`crate::region_restart::arm`] takes. The previous start's
/// sender leaves the slot here, so the worker holding the previous start's read
/// end finds its channel closed once its queue drains and returns; one process
/// holds one region, so one worker stands at a time.
///
/// The frame is the start's region, or nothing for a start that reached this
/// without one; a worker with no frame posts no notice and fans out no
/// notification, and the ladder still ends in the restart door.
pub fn spawn(frame: Option<Arc<TerrainFrame>>) {
    let (sender, receiver) = mpsc::channel(COMMAND_QUEUE);
    let mut slot = command_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *slot = Some(sender);
    drop(slot);
    tokio::spawn(run(receiver, frame));
}

/// One command into the bounded queue, the shape the estate connector's
/// `enqueue` takes: a full queue refuses under the limit with a warning, a closed
/// one or an absent worker drops the command with a warning.
fn send(command: Command) {
    let slot = command_sender()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    match slot.as_ref() {
        Some(sender) => match sender.try_send(command) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                ferroan_diag::refuse(
                    ESTATE_RESTART_COMMANDS,
                    Kind::Hard,
                    COMMAND_QUEUE as u64,
                    COMMAND_QUEUE as u64 + 1,
                    "estate-restart",
                );
                tracing::warn!(
                    "ferroan-region: the restart command queue is full; the command was refused under estate.restart-commands"
                );
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                tracing::warn!(
                    "ferroan-region: the estate restart worker is gone; the command was dropped"
                );
            }
        },
        None => {
            tracing::warn!(
                "ferroan-region: no estate restart worker stands; the command was dropped"
            );
        }
    }
}

/// `ScheduleRestart` for a countdown other than `-1`, behind the bound: a
/// countdown past a week is refused under `estate.restart-countdown` and changes
/// nothing, as a refused request does in the pin's gate.
pub fn schedule(seconds: i32) {
    if seconds > MAX_COUNTDOWN_SECONDS {
        ferroan_diag::refuse(
            ESTATE_RESTART_COUNTDOWN,
            Kind::Hard,
            MAX_COUNTDOWN_SECONDS as u64,
            seconds as u64,
            "estate-restart",
        );
        tracing::warn!(
            "ferroan-region: the {seconds}-second restart countdown was refused under estate.restart-countdown"
        );
        return;
    }
    send(Command::Schedule(seconds));
}

/// `DelayRestart` for the `-1` command. The cap and the standing-timer gate are
/// the worker's (769–777 and 262–263); this only sends.
pub fn delay() {
    send(Command::Delay);
}

/// `AbortRestart(message)`, the remote-admin cancel's stand-down of a running
/// countdown, carrying the text 291–292 notifies with and the caller's own
/// empty-means-silent gate. [`ABORT_MESSAGE`] is the operator's text.
///
/// `other_standing` is whether the cancel also stopped the pin's countdown
/// timer's other Ferroan half — `region_lifecycle`'s one-shot, which is what an
/// admin-scheduled restart stands in. The pin's 287 guard reads one timer for
/// both doors, so a cancel notifies when either half was standing; see
/// [`Command::Abort`].
pub fn abort(message: &str, other_standing: bool) {
    send(Command::Abort {
        message: message.to_owned(),
        other_standing,
    });
}

/// What woke the worker: a command, or the deadline a [`Step`] armed.
enum Wake {
    /// A command off the queue, or `None` when the channel closed.
    Command(Option<Command>),
    /// The armed deadline elapsed.
    Timer,
}

/// The worker: one ladder, the deadline it armed, and the frame it posts through.
///
/// A command and the deadline are selected together with the command preferred,
/// the shape [`crate::region_lifecycle`]'s wait takes, so a schedule, delay or
/// abort that arrives in the window before a rung's timer fires is answered
/// before that rung posts. When the channel closes — a new start replaced the
/// sender, or the worker is stood down — the worker returns.
async fn run(mut receiver: mpsc::Receiver<Command>, frame: Option<Arc<TerrainFrame>>) {
    let mut ladder = Ladder::new();
    let mut deadline: Option<Instant> = None;
    loop {
        let wake = match deadline {
            Some(at) => {
                let delay = at.saturating_duration_since(Instant::now());
                tokio::select! {
                    biased;
                    command = receiver.recv() => Wake::Command(command),
                    _ = tokio::time::sleep(delay) => Wake::Timer,
                }
            }
            None => Wake::Command(receiver.recv().await),
        };
        let outcome = match wake {
            Wake::Timer => ladder.on_timer(),
            Wake::Command(None) => return,
            Wake::Command(Some(Command::Schedule(seconds))) => ladder.schedule(seconds),
            Wake::Command(Some(Command::Delay)) => {
                let outcome = ladder.delay();
                // 265's console output, which ferroan has no console for. The
                // pin writes it inside `DelayRestart`'s body, so the `-1` cap's
                // return (EstateManagementModule.cs 772–773) and the no-timer
                // return (262–263) never reach it, and only a delay that was
                // taken logs. The line goes out before `apply`, as 265's does
                // before the notification at 267–270.
                if !matches!(outcome.step, Step::Idle | Step::Keep) {
                    tracing::info!(
                        "ferroan-region: the region restart is delayed for {DELAY_SECONDS} seconds"
                    );
                }
                outcome
            }
            Wake::Command(Some(Command::Abort {
                message,
                other_standing,
            })) => ladder.abort(&message, other_standing),
        };
        deadline = apply(&outcome, &frame, deadline).await;
    }
}

/// Apply one [`Outcome`]: fan out its notification, then take its step, and
/// answer the deadline the worker is to hold. The notification goes first, as the
/// pin's delay (267–270 before the stop at 272) and abort (291–292 inside the
/// timer block) order it.
///
/// `standing` is the deadline the worker already holds, which is the answer only
/// [`Step::Keep`] gives back: that step is the pin returning before it touched
/// its timer, so the wait it armed is the wait that continues.
async fn apply(
    outcome: &Outcome,
    frame: &Option<Arc<TerrainFrame>>,
    standing: Option<Instant>,
) -> Option<Instant> {
    if let Some(message) = &outcome.notify {
        send_notify(frame, message).await;
    }
    match &outcome.step {
        Step::Notice { seconds, interval } => {
            send_notice(frame, *seconds).await;
            arm(interval)
        }
        Step::Wait { interval } => arm(interval),
        // The ladder's last hop is the region's own restart door, the one Q802
        // extends to save script state before the region stops.
        Step::Restart => {
            region_restart::request();
            None
        }
        Step::Idle => None,
        Step::Keep => standing,
    }
}

/// The deadline a step armed, or nothing when the interval is not a wait.
/// `SetTimer` (224–236) arms only a positive interval and drops a standing timer
/// on a non-positive one, which the ladder's rungs never produce.
fn arm(interval: &Duration) -> Option<Instant> {
    if interval.is_zero() {
        None
    } else {
        Some(Instant::now() + *interval)
    }
}

/// One rung's notice to every root client, `DoOneNotice`'s
/// `ForEachRootClient(SendAlertMessage)` walk (211–213) and the log at 216. The
/// pin posts and does not wait; Ferroan's frame answers the fan-out with a count,
/// which this awaits for its error and drops otherwise — the wire effect, one
/// alert per root, is the pin's. A stopped frame's refusal is the other error
/// worth a line.
async fn send_notice(frame: &Option<Arc<TerrainFrame>>, seconds: i32) {
    let Some(frame) = frame else { return };
    match frame.restart_notice(seconds) {
        Ok(pending) => {
            tracing::info!("ferroan-region: the region will restart in {seconds} seconds");
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: the restart notice was not delivered: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: the restart notice was not sent: {error}")
        }
    }
}

/// An all-roots notification, `SendNotificationToUsersInRegion`
/// (`DialogModule.cs` 189–195) through `DelayRestart` (267–270) or
/// `AbortRestart` (291–292), the two the ladder carries. The pin does not log
/// either, so neither does this beyond a delivery that did not land; a stopped
/// frame's refusal and a failed fan-out are each worth a line.
async fn send_notify(frame: &Option<Arc<TerrainFrame>>, message: &str) {
    let Some(frame) = frame else { return };
    match frame.estate_alert(message.to_owned()) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: the restart notice was not delivered: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: the restart notice was not sent: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ScheduleRestart`'s ladder (143–156): 120 walks 120, 90, 60, 30, 15 and 60
    /// walks 60, 30, 15; zero and a negative build no rung; a week builds a
    /// bounded, strictly descending ladder.
    #[test]
    fn build_ladder_matches_the_pin_shapes() {
        assert_eq!(build_ladder(120), vec![120, 90, 60, 30, 15]);
        assert_eq!(build_ladder(60), vec![60, 30, 15]);
        assert!(build_ladder(0).is_empty());
        assert!(build_ladder(-5).is_empty());
        // The bound refuses past a week, but the ladder itself stays small.
        let week = build_ladder(MAX_COUNTDOWN_SECONDS);
        assert!(week.len() < 5_100);
        assert!(week.windows(2).all(|pair| pair[0] > pair[1]));
    }

    /// `seconds == 0` is `RestartNow` (127–132), ahead of any ladder.
    #[test]
    fn schedule_zero_restarts_now() {
        let mut ladder = Ladder::new();
        assert_eq!(ladder.schedule(0).step, Step::Restart);
    }

    /// The whole walk: 120 posts 120, then 90, 60, 30, 15, and the draw after the
    /// last rung finds the ladder empty and restarts. The intervals are 30, 30,
    /// 30, 15, 15 — the two low rungs are 15 apart, not 30.
    #[test]
    fn schedule_walks_the_ladder_to_the_restart() {
        let mut ladder = Ladder::new();
        assert_eq!(
            ladder.schedule(120).step,
            Step::Notice {
                seconds: 120,
                interval: secs(30)
            }
        );
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 90,
                interval: secs(30)
            }
        );
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 60,
                interval: secs(30)
            }
        );
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 30,
                interval: secs(15)
            }
        );
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 15,
                interval: secs(15)
            }
        );
        assert_eq!(ladder.on_timer().step, Step::Restart);
    }

    /// A negative countdown builds no ladder and stands down. The pin reads
    /// `m_Alerts[0]` at 166 and throws on the empty list; ferroan does not.
    #[test]
    fn schedule_negative_stands_down_without_panicking() {
        let mut ladder = Ladder::new();
        assert_eq!(ladder.schedule(-5).step, Step::Idle);
        assert!(!ladder.armed);
    }

    /// A countdown past the bound stands down (the free `schedule` refuses it
    /// under the limit before it is sent; the ladder guards it too).
    #[test]
    fn schedule_past_the_bound_stands_down() {
        let mut ladder = Ladder::new();
        assert_eq!(ladder.schedule(MAX_COUNTDOWN_SECONDS + 1).step, Step::Idle);
        assert!(!ladder.armed);
    }

    /// The `-1` delay notifies, restores the pristine ladder with 3600 added,
    /// pops the head silently and re-arms: 3600 against the next rung 120 is
    /// 3480, and the draw after it resumes the original ladder at 120.
    #[test]
    fn delay_notifies_and_resumes_the_original_ladder() {
        let mut ladder = Ladder::new();
        ladder.schedule(120);
        let outcome = ladder.delay();
        assert_eq!(outcome.notify.as_deref(), Some(DELAY_MESSAGE));
        assert_eq!(
            outcome.step,
            Step::Wait {
                interval: secs(3480)
            }
        );
        assert!(ladder.armed);
        // The pristine ladder resumes: the head is 120 again, with 90 next.
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 120,
                interval: secs(30)
            }
        );
    }

    /// The `-1` cap: three delays are taken, and the fourth is ignored without
    /// touching the timer (772–773). Each delay restores the pristine 120 ladder
    /// with 3600 added, so the silent pop draws 3600 against 120 — a 3480 s wait
    /// — every time. The fourth posts nothing, leaves the ladder armed and
    /// leaves the rung it re-armed in place, because the pin returns before
    /// `DelayRestart` stops or rebuilds anything.
    #[test]
    fn delay_beyond_the_cap_leaves_the_standing_countdown_alone() {
        let mut ladder = Ladder::new();
        ladder.schedule(120);
        for _ in 0..MAX_DELAYS {
            assert_eq!(
                ladder.delay().step,
                Step::Wait {
                    interval: secs(3480)
                }
            );
        }
        let capped = ladder.delay();
        assert_eq!(capped.step, Step::Keep, "the pin returned before 265");
        assert_eq!(capped.notify, None, "the cap notifies nobody");
        assert!(ladder.armed, "272–273 never ran, so the timer stands");
        // The wait the third delay armed is still the ladder's own: its next
        // draw is the resumed rung, not an empty ladder.
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 120,
                interval: secs(30)
            }
        );
    }

    /// `m_delayCount` is never reset (EstateManagementModule.cs 77), so a
    /// countdown scheduled after the cap meets the same return on its first `-1`
    /// and the timer that new schedule armed must survive it.
    #[test]
    fn a_countdown_scheduled_after_the_cap_keeps_its_own_timer() {
        let mut ladder = Ladder::new();
        for _ in 0..MAX_DELAYS {
            assert_eq!(ladder.delay().step, Step::Idle);
        }
        ladder.schedule(120);
        assert!(ladder.armed, "the new schedule armed its own timer");
        let capped = ladder.delay();
        assert_eq!(capped.step, Step::Keep);
        assert_eq!(capped.notify, None);
        assert!(ladder.armed);
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 90,
                interval: secs(30)
            },
            "the rung the new schedule armed still posts"
        );
    }

    /// The worker stores what [`apply`] answers as the next deadline, so the cap
    /// is only worth porting if `apply` hands that deadline back: a `Keep` mapped
    /// to `None` the way `Idle` is clears the wait a standing rung armed and the
    /// countdown never fires, which is the defect this row's review found. The
    /// other two answers are the pin's own — `ScheduleRestart` stops the timer at
    /// 121–125 before the empty-ladder throw at 166, so its stand-down drops the
    /// wait, and a rung replaces it with the one it arms.
    #[tokio::test]
    async fn apply_keeps_a_standing_deadline_only_for_the_cap() {
        let mut ladder = Ladder::new();
        ladder.schedule(120);
        let standing = Some(Instant::now() + Duration::from_secs(3480));
        for _ in 0..MAX_DELAYS {
            ladder.delay();
        }

        let capped = ladder.delay();
        assert_eq!(capped.step, Step::Keep);
        assert_eq!(
            apply(&capped, &None, standing).await,
            standing,
            "the capped `-1` dropped a standing countdown"
        );

        let stood_down = ladder.schedule(-5);
        assert_eq!(stood_down.step, Step::Idle);
        assert_eq!(
            apply(&stood_down, &None, standing).await,
            None,
            "a stand-down must stop the timer, as 121–125 does"
        );

        let rung = ladder.schedule(120);
        assert!(
            apply(&rung, &None, standing)
                .await
                .is_some_and(|at| at > Instant::now()),
            "a rung arms the deadline of its own interval"
        );
    }

    /// A `-1` with no countdown running is `DelayRestart`'s no-op (262–263), and
    /// the counter still rose (771), so the cap counts it.
    #[test]
    fn delay_without_a_running_restart_stands_down() {
        let mut ladder = Ladder::new();
        assert_eq!(ladder.delay().step, Step::Idle);
        assert_eq!(ladder.delay_count, 1);
        assert!(!ladder.armed);
    }

    /// `AbortRestart` stands a running countdown down (287–290) and tells every
    /// root client with the text the operator's cancel carries (291–292 through
    /// `RemoteAdminPlugin.cs` 333); a delay after it is the no-op, the timer
    /// gone.
    #[test]
    fn abort_stands_the_ladder_down_and_tells_every_root() {
        let mut ladder = Ladder::new();
        ladder.schedule(120);
        assert!(ladder.armed);
        let outcome = ladder.abort(ABORT_MESSAGE, false);
        assert_eq!(
            outcome.notify.as_deref(),
            Some(ABORT_MESSAGE),
            "the pin's 291–292 notification is the abort's only wire effect"
        );
        assert_eq!(outcome.step, Step::Idle);
        assert!(!ladder.armed);
        assert_eq!(ladder.delay().step, Step::Idle);
    }

    /// 287's timer guard and 291's empty-message test: a cancel that finds no
    /// timer standing notifies nobody, and neither does an empty message — the
    /// console's `region restart abort` with no text (312–318) — even with a
    /// timer standing.
    #[test]
    fn abort_with_nothing_standing_or_no_message_tells_nobody() {
        let mut idle = Ladder::new();
        assert_eq!(idle.abort(ABORT_MESSAGE, false).notify, None);

        let mut standing = Ladder::new();
        standing.schedule(120);
        let silent = standing.abort("", false);
        assert_eq!(silent.notify, None, "291's `message != String.Empty`");
        assert!(!standing.armed, "287–290 still stopped the timer");
    }

    /// The admin half of 287's guard. The pin's one `m_CountdownTimer` (46) is
    /// armed by the admin door too — `RemoteAdminPlugin.cs` 386 asks the same
    /// module the viewer's `EstateManagementModule.cs` 783 asks — so a cancel of
    /// an admin-scheduled restart finds a timer standing and 291–292 notifies,
    /// with this ladder idle and the flag carrying the guard's whole weight. A
    /// second cancel finds both halves down and is silent, which is 287's guard
    /// on a timer that is no longer standing.
    ///
    /// The flag alone cannot be the whole witness: it is carried by the caller
    /// and read here, so a worker that dropped it on the way would leave this
    /// row green. The round that reads it off a seated root through the real
    /// listener is `the_cancel_of_an_admin_scheduled_restart_tells_every_root` in
    /// `remote_admin.rs`.
    #[test]
    fn an_admin_halves_cancel_tells_every_root_once_and_a_second_tells_nobody() {
        let mut idle = Ladder::new();
        assert_eq!(
            idle.abort(ABORT_MESSAGE, true).notify.as_deref(),
            Some(ABORT_MESSAGE),
            "an admin-scheduled restart's cancel notified nobody: 287's guard \
             reads the pin's one timer, and the admin armed it"
        );
        assert_eq!(
            idle.abort(ABORT_MESSAGE, false).notify,
            None,
            "a second cancel found no timer standing and told a root"
        );

        // Both halves standing, as a viewer schedule beside an admin one leaves
        // them: 291–292 sends one notification, not one per half.
        let mut both = Ladder::new();
        both.schedule(120);
        assert_eq!(
            both.abort(ABORT_MESSAGE, true).notify.as_deref(),
            Some(ABORT_MESSAGE)
        );
        assert!(!both.armed, "287–290 stopped this ladder's half too");
    }

    /// `DoOneNotice`'s dedup (188–197): a delay whose seconds duplicate a rung
    /// the pristine ladder already holds collapses the run onto one head.
    #[test]
    fn do_one_notice_collapses_equal_heads() {
        let mut ladder = Ladder::new();
        // 3600 is in the pristine ladder, so the delay's 3600 duplicates its head.
        ladder.schedule(3600);
        ladder.delay();
        // The duplicate head collapsed: the next draw is the rung below 3600.
        assert_eq!(
            ladder.on_timer().step,
            Step::Notice {
                seconds: 3480,
                interval: secs(120)
            }
        );
    }
}
