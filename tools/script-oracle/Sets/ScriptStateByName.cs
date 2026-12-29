// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// script-state-by-name.txt: P4.G12.12b's recording (Q509a): one prim carrying
// two scripts, the callee rez'd first and waited for, and the caller working
// the three calls that name a script in the calling script's own prim instead
// of taking the engine's item id — llResetOtherScript, llGetScriptState and
// llSetScriptState — through the order their pin's bodies describe
// (LSLSystemAPI.cs 2837-2853, 2922-2939 and 2941-2960 at Pin10 7dbaf74dd6,
// over FindInventoryItem 19519-19527, the shout pair ScriptShoutError 269-273
// with ShoutError 658-663 and its ChatSleep 258-261, and the pending window
// m_PendingEnable at PhloxExecutionScheduler.cs 134-138 read ahead of the
// owner's flag by GetScriptRunning 924-939).
//
// The lines read: `pin` and `engine`; the SHA-256 of each of the two sources
// with its two pinned keys, so a run reproduces and the loader's bytecode cache
// cannot hand one script the other's compilation; the two inventory names the
// calls take, which the run reads back off the prim's inventory rather than
// assumes; then every said line with its channel and its bytes as hex. Ten
// answers ride channel 0, the target's own two ride channel 1, and the three
// misses ride DEBUG_CHANNEL (2147483647, SlConst.cs 77), each shout standing
// where the call that raised it stood, so the recording carries the order as
// well as the text.
//
// What the target's two lines carry, and why the callee is not silent. The
// review's fourth finding was that this recording passed with the successful
// reset dispatch cut out of `scene_script_state.rs`: both resets it recorded
// were one the gate declines (the target was stopped) and one of a name no
// inventory holds, so neither reached the engine and neither could fail. The
// callee now counts a global it says on channel 1, and the caller's last stage
// resets it while it is running. A reset clears the global, so the entry counts
// from 1 again and the second line reads `up 1`; cut the dispatch and that line
// is gone, and break the gate at 2851 so the mid-entry reset of the stopped
// target went through too and a third appears. The target's preservation across
// the stopped reset and the start it follows is the absence of that third line:
// a start resumes a stopped script and does not re-enter it, which the pin's
// own `StoppedScriptResetTests.cs` 192-205 holds with a posted touch and a
// harness read of the global, and which the count here holds with the entry's
// own figure.
//
// What the recording carries and the frame's rig cannot. `ss_pending_stop` is
// the pending window: `llSetScriptState` reaches `ChangeEnabledStatus`, which
// writes `m_PendingEnable` under the queue's own lock and enqueues the request
// (PhloxExecutionScheduler.cs 774-783), and `GetScriptRunning` reads that entry
// ahead of `st.GeneralEnable` (`bool on = asked ?? st.GeneralEnable`, 931-936),
// so the read inside the same drive answers the state asked for and not the
// applied one. `crates/ferroan-scene/src/frame/tests/script_state.rs` builds
// that window by hand and cannot hold it open: its rig settles between the two
// calls, so the thread applies what the frame queued in the gap and the reading
// passes with the publication cut — measured at one run of five in the row's
// battery and at none of the five run alongside the replay's. The replay of this
// recording holds it, because one drive on a frozen clock leaves no gap: cutting
// the publication fails `ss_pending_stop` there in five runs of five. The engine
// below is the one pumping and nothing applies the request inside the drive
// either. `ss_applied_stop` is the same figure after the script sleeps, which is
// the state the applied request leaves, and the pair is the immediacy the row
// ports — the gap between them is what Ferroan's publication into `SharedRuntime`
// exists to close (D181).
//
// What it does not carry, and why. The terminated gate — `llSetScriptState`
// refusing the start of a script the engine killed and `llResetOtherScript`
// being the call that restarts one (2852, 2951-2953) — needs a script that has
// crashed, and a script crashes itself only from inside its own drive, which
// would leave the callee's first figure a miss rather than the running 1 every
// later line reads against. `crates/ferroan-scene/src/frame/tests/script_state.rs`
// carries that gate with a script killed by `llModPow(1, 1, 0)`, the call the
// pin's own capture ends one with. Nor is the chat throttle's 15 ms recorded:
// this run takes the throttle off, so a miss's ChatSleep is zero and the
// script's two sleeps are the only pauses, and the frame test carries both
// figures. And no `queue` line: the run needs no EventTap, since a rez posts no
// object event and the only stimulus is the load itself.
//
// The names are the harness's own sequence, `script1` for the callee and
// `script2` for the caller (SchedulerHarness.cs 255-266, "script" +
// ++m_scriptSeq per harness, and the constructor rez's nothing), which the run
// verifies off the inventory below rather than takes on trust.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ScriptStateByNameSet : RecordingSet
    {
        public override string Name => "script-state-by-name";

        public override string Record(string revision, bool yengine)
        {
            // The pin's compiler's verdict on both sources first, as the
            // profiler set takes it: a script it refuses never reaches an
            // interpreter and the loader drops the load to the engine's log,
            // which the run cannot see, so the run's own failure would say only
            // that nothing was said.
            foreach (var (file, source) in new[]
                     {
                         ("script-state-by-name-callee.lsl", ScriptStateByNameCallee),
                         ("script-state-by-name.lsl", ScriptStateByNameCaller),
                     })
            {
                var compiled = PhloxCompiler.Compile(source);
                if (compiled.HasErrors())
                {
                    throw new InvalidOperationException($"{file} does not compile: {compiled.Report}");
                }
            }
            return RunScriptStateByName(revision, yengine);
        }

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("script-state-by-name-callee.lsl", ScriptStateByNameCallee),
                ("script-state-by-name.lsl", ScriptStateByNameCaller),
            };
    }

    // The keys the run rez's with (Q509a). Four of them and not two: the
    // loader's bytecode cache keys on the asset id, so the two scripts must not
    // share one or the second load would compile against the first's source.
    private static readonly UUID ScriptStateByNameCalleeAsset = new("00000000-0000-0000-0000-0000000050a1");
    private static readonly UUID ScriptStateByNameCalleeItem = new("00000000-0000-0000-0000-0000000050a2");
    private static readonly UUID ScriptStateByNameCallerAsset = new("00000000-0000-0000-0000-0000000050a3");
    private static readonly UUID ScriptStateByNameCallerItem = new("00000000-0000-0000-0000-0000000050a4");

    // The two channels the run reads. The caller answers on 0 and the target
    // speaks on 1, so the target's lines are a second ordered sequence and not
    // noise interleaved into the first one's order.
    private const int ScriptStateByNameAnswerChannel = 0;
    private const int ScriptStateByNameTargetChannel = 1;

    // The two inventory names the calls take, in the order the run rez's them.
    // The callee goes in first so the caller's first drive reads a script the
    // engine already holds a session for.
    private const string ScriptStateByNameCalleeName = "script1";
    private const string ScriptStateByNameCallerName = "script2";

    // The ten answers on channel 0, in the order the script says them, as the
    // label each line opens with. The run refuses to record any other shape.
    private static readonly string[] ScriptStateByNameLabels =
    {
        "ss_run",
        "ss_self",
        "ss_pending_stop",
        "ss_gate",
        "ss_applied_stop",
        "ss_pending_start",
        "ss_applied_start",
        "ss_miss_read",
        "ss_miss_done",
        "ss_reset_running",
    };

    // The target's own lines, in order, on channel 1 (Q509a's review FIX 4).
    // Two and not one: the second is the running reset at the end of the
    // caller's entry restarting the target, and its figure is back at 1 because
    // a reset clears the global the entry counts. Three would mean the gate at
    // 2851 had let the mid-entry reset of the stopped target through as well.
    private static readonly string[] ScriptStateByNameTargetLines =
    {
        "up 1",
        "up 1",
    };

    // The callee (Q509a). A target with observable state, and the reason this
    // recording can tell a restart from a re-entry: `n` is a global the engine
    // clears on a reset and not on a stop or a start, so the figure the entry
    // counts is 1 after a reset and 2 after anything that only re-entered. It
    // says on channel 1 and not on channel 0, so the caller's ten answers stay
    // the only lines on the channel the run's order is read from, and the
    // target's own lines are a second sequence the run compares beside them.
    //
    // The two witnesses it carries (the review's FIX 4). The reset at the end of
    // the caller's entry restarts a running script, so the entry runs a second
    // time and says `up 1` again — the figure back at 1 is the cleared global,
    // and a re-entry that left `n` alone would say `up 2`. And the reset in the
    // middle of the caller's entry is of a script its own handler had just
    // stopped: the gate at 2851 declines it, the following start resumes the
    // script where it was, and no third `up` line appears between the two. Cut
    // the successful reset dispatch and the second line is gone; break the gate
    // and a third appears in its place.
    private const string ScriptStateByNameCallee = """
        // Q509a (P4.G12.12b). The script the caller names. `n` is a global, so
        // a reset clears it and the entry counts from 1 again, while a stop and
        // a start leave it: the figure below is what tells a restart from a
        // re-entry. It speaks on channel 1, away from the caller's answers.

        integer n;

        default
        {
            state_entry()
            {
                n = n + 1;
                llSay(1, "up " + (string)n);
            }
        }
        """;

    // The caller (Q509a). Every answer is one say on channel 0 as "label
    // figure", and the figures are the three calls' own answers and not
    // verdicts, because 0 and 1 are what both engines answer here. Each stage
    // is separated by an `llSleep` so the engine takes up what the stage queued
    // before the next stage reads it: the figures inside a stage are the pin's
    // pending ones and the figure after a sleep is the applied one, and the two
    // pairs are what the row's immediacy turns on.
    private const string ScriptStateByNameCaller = """
        // Q509a (P4.G12.12b). Every answer is one say on channel 0 as
        // "label figure". The figures are the three calls' own answers and not
        // verdicts, because 0 and 1 are what both engines answer.

        string CALLEE = "script1";
        string MISSING = "nosuch";

        default
        {
            state_entry()
            {
                // A second script that is running answers 1, and the caller's
                // own name answers 1 through the same scan (2934-2935).
                llSay(0, "ss_run " + (string)llGetScriptState(CALLEE));
                llSay(0, "ss_self " + (string)llGetScriptState("script2"));

                // The stop, and the read inside the same drive. The pending
                // entry answers the state asked for and not the applied one, so
                // this is 0 where the engine's own flag is still on.
                llSetScriptState(CALLEE, FALSE);
                llSay(0, "ss_pending_stop " + (string)llGetScriptState(CALLEE));

                // The reset of a script just stopped. The gate at 2851 reads
                // the same figure and returns, so nothing is queued and the
                // script is not restarted: the SL wiki's caveat the pin carries
                // in its own comment above the body.
                llResetOtherScript(CALLEE);
                llSay(0, "ss_gate " + (string)llGetScriptState(CALLEE));

                // The same figure after the engine has taken the request up.
                llSleep(0.5);
                llSay(0, "ss_applied_stop " + (string)llGetScriptState(CALLEE));

                // The start, its pending figure, and the applied one.
                llSetScriptState(CALLEE, TRUE);
                llSay(0, "ss_pending_start " + (string)llGetScriptState(CALLEE));
                llSleep(0.5);
                llSay(0, "ss_applied_start " + (string)llGetScriptState(CALLEE));

                // The three misses. The read answers 0 and shouts; the other
                // two shout and answer nothing. Each shout stands where its
                // call stood, on DEBUG_CHANNEL.
                llSay(0, "ss_miss_read " + (string)llGetScriptState(MISSING));
                llResetOtherScript(MISSING);
                llSetScriptState(MISSING, TRUE);
                llSay(0, "ss_miss_done");

                // The reset that is not gated. The target is running here, so
                // 2851 lets it through and the engine restarts it: the caller's
                // own figure is 1 after the sleep, and the target's entry has
                // run a second time on channel 1 with its global back at 1.
                // The gate above declined the same call on the same script once
                // it was stopped, so the pair is the gate and not the call.
                llResetOtherScript(CALLEE);
                llSleep(0.5);
                llSay(0, "ss_reset_running " + (string)llGetScriptState(CALLEE));
            }
        }
        """;

    private static string RunScriptStateByName(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                // The throttle off, so a miss's ChatSleep (258-261) is zero and
                // the script's two sleeps are the only pauses in the run.
                cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        // The callee first and waited for, so the caller's first drive reads a
        // script the engine holds a session for.
        UUID callee = h.RezScript(
            ScriptStateByNameCallee, ScriptStateByNameCalleeAsset, ScriptStateByNameCalleeItem);
        Require(
            h.PumpUntil(() => h.RunStateOf(callee) == "Waiting", Cap),
            "the callee never settled: " + h.Diagnose(callee));
        h.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(
            ScriptStateByNameInventoryName(h, callee) == ScriptStateByNameCalleeName,
            $"the callee is named {ScriptStateByNameInventoryName(h, callee)}, not " +
            ScriptStateByNameCalleeName);

        UUID caller = h.RezScript(
            ScriptStateByNameCaller, ScriptStateByNameCallerAsset, ScriptStateByNameCallerItem);
        Require(
            h.PumpUntil(
                () =>
                    h.SaidOn.Count(s => s.Channel == ScriptStateByNameAnswerChannel)
                        >= ScriptStateByNameLabels.Length
                    && h.RunStateOf(caller) == "Waiting",
                Cap),
            "the caller did not say every answer: " + h.Diagnose(caller));
        // A fixed window after it, so a line that comes later is recorded too.
        h.PumpFor(TimeSpan.FromMilliseconds(500));

        // The caller's name, witnessed and not assumed — the caller's half of the
        // witness the callee takes above. Its own-name case is a literal,
        // `llGetScriptState("script2")` in the script's own source, so a harness
        // whose sequence had put the caller on another name would turn that case
        // into a fourth miss while the run still printed the constant at
        // `caller-name` below and the recording read as the hit it was not.
        Require(
            ScriptStateByNameInventoryName(h, caller) == ScriptStateByNameCallerName,
            $"the caller is named {ScriptStateByNameInventoryName(h, caller)}, not " +
            ScriptStateByNameCallerName);

        Require(
            h.RunStateOf(callee) == "Waiting",
            "the callee ended at " + h.RunStateOf(callee) + ", not Waiting: " + h.Diagnose(callee));
        Require(
            h.RunStateOf(caller) == "Waiting",
            "the caller ended at " + h.RunStateOf(caller) + ", not Waiting: " + h.Diagnose(caller));

        var answers = h.SaidOn.Where(s => s.Channel == ScriptStateByNameAnswerChannel).ToArray();
        var target = h.SaidOn.Where(s => s.Channel == ScriptStateByNameTargetChannel).ToArray();
        var misses = h.SaidOn.Where(s => s.Channel == DebugChannel).ToArray();
        var other = h.SaidOn.Where(
                s =>
                    s.Channel != ScriptStateByNameAnswerChannel
                    && s.Channel != ScriptStateByNameTargetChannel
                    && s.Channel != DebugChannel)
            .ToArray();
        Require(other.Length == 0, "a line rode channel " + (other.Length > 0 ? other[0].Channel.ToString() : "?"));
        Require(
            answers.Length == ScriptStateByNameLabels.Length,
            $"the caller said {answers.Length} lines on channel 0, not {ScriptStateByNameLabels.Length}");
        for (var i = 0; i < ScriptStateByNameLabels.Length; i++)
        {
            Require(
                answers[i].Message.Split(' ')[0] == ScriptStateByNameLabels[i],
                $"answer {i} opens with {answers[i].Message.Split(' ')[0]}, not {ScriptStateByNameLabels[i]}");
        }
        // The target's own lines, whole and in order. The whole is the witness:
        // one line means the running reset never reached the engine and two mean
        // the gate let the mid-entry reset of the stopped target through as well.
        Require(
            target.Length == ScriptStateByNameTargetLines.Length,
            $"the target said {target.Length} lines on channel 1, not {ScriptStateByNameTargetLines.Length}");
        for (var i = 0; i < ScriptStateByNameTargetLines.Length; i++)
        {
            Require(
                target[i].Message == ScriptStateByNameTargetLines[i],
                $"target line {i} is \"{target[i].Message}\", not \"{ScriptStateByNameTargetLines[i]}\"");
        }
        // Three misses and not two: the read shouts and answers, and the other
        // two calls shout and answer nothing, so a fourth shout would mean one
        // of them was reached twice.
        Require(
            misses.Length == 3,
            $"the run shouted {misses.Length} misses, not 3");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "callee " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ScriptStateByNameCallee))));
        Line(sb, "callee-asset " + ScriptStateByNameCalleeAsset + " callee-item " + ScriptStateByNameCalleeItem);
        Line(sb, "caller " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ScriptStateByNameCaller))));
        Line(sb, "caller-asset " + ScriptStateByNameCallerAsset + " caller-item " + ScriptStateByNameCallerItem);
        Line(sb, "callee-name " + ScriptStateByNameCalleeName);
        Line(sb, "caller-name " + ScriptStateByNameCallerName);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        return sb.ToString();
    }

    /// <summary>
    /// The name the harness's prim gives one inventory item, read back off the
    /// item rather than taken from <c>m_scriptSeq</c>'s count. The three calls
    /// take a name and not an id, so the name is the recording's whole subject
    /// and the one figure the LSL carries as a literal.
    /// </summary>
    private static string ScriptStateByNameInventoryName(SchedulerHarness h, UUID item)
    {
        var found = h.Prim.Inventory.GetInventoryItem(item);
        Require(found is not null, "the harness prim holds no item " + item);
        return found!.Name ?? string.Empty;
    }
}