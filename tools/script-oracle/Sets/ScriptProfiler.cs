// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// script-profiler.txt: P4.G12.12c's profiler recording (Q509b): one prim
// carrying one script, run on the pin's engine with a fixed asset and item
// key. The script works the two calls the row ports, llScriptProfiler and
// llGetSPMaxMemory, through the order their pin's bodies describe
// (LSLSystemAPI.cs 3151-3162 and 16974-16980 at Pin10 7dbaf74dd6), and says
// one verdict per question instead of a figure. The figure cannot be shared:
// the pin's peak is a high-water mark of its own MemoryInfo.MemoryUsed, which
// charges the script's base size at load and a call frame per level, while
// Ferroan reads the SLua engine's Script::getUsedMemory(), the bytecode plus
// the Luau collector's counter. What both sides do answer is recorded — that
// the peak is zero before a script asks for profiling, that it rises with a
// call that grows memory, that turning profiling off freezes it without
// resetting it, that a flag which is neither 0 nor 1 is read by its low bit
// alone, and that nothing folds between the two handlers of one start: the
// script stores a large global in state_entry, does not read the peak, and
// reads it in changed — the second handler of the same start — after dropping
// it, and the peak answers the dropped usage. script-profiler.lsl is the
// script.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ScriptProfilerSet : RecordingSet
    {
        public override string Name => "script-profiler";

        public override string Record(string revision, bool yengine)
        {
            // The pin's compiler's verdict first, as the sort and agent-info sets
            // take it. A script it refuses never reaches an interpreter and the
            // loader drops the load to the engine's log, which the run cannot see,
            // so the run's own failure would say only that nothing was said.
            var compiled = PhloxCompiler.Compile(ScriptProfilerScript);
            if (compiled.HasErrors())
            {
                throw new InvalidOperationException(
                    "script-profiler.lsl does not compile: " + compiled.Report);
            }
            return RunScriptProfiler(revision, yengine);
        }

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("script-profiler.lsl", ScriptProfilerScript) };
    }

    // The keys the run rez's with (Q509b). Nothing the recording reads comes
    // off the prim itself, but both are pinned so the run reproduces: the
    // loader's bytecode cache keys on the asset id.
    private static readonly UUID ScriptProfilerAsset = new("00000000-0000-0000-0000-00000000509b");
    private static readonly UUID ScriptProfilerItem = new("00000000-0000-0000-0000-00000000509c");

    // The nine verdict lines the script says, in the order it says them. The
    // run refuses to record anything else.
    private const int ScriptProfilerVerdicts = 9;

    // The script (Q509b). DEEP is the stimulus: a call that grows memory, read
    // from inside its own deepest frame, which is the only place the pin's
    // figure reflects the frames the call put on the stack. It returns the
    // innermost reading and nothing else, so every comparison below is between
    // two peaks and not between a peak and the sum of the frames' locals. The
    // recursive call is not in tail position and each frame keeps a local of
    // its own, so both engines charge a frame per level.
    //
    // The flags are written as literals and not as constant names: Ferroan has
    // no PROFILE_NONE or PROFILE_SCRIPT_MEMORY symbol to compile against, and
    // a literal compiles on both engines whatever each one's constant table
    // holds. PROFILE_SCRIPT_MEMORY is 1 (SlConst.cs 305), so 1 and 3 turn
    // profiling on and 0 and 2 turn it off.
    private const string ScriptProfilerScript = """
        // Q509b (P4.G12.12c). Every result is one say on channel 0 as
        // "label verdict". The verdicts and not the figures: the two engines
        // count a script's memory differently, so only the shape of the peak
        // is the same on both.

        string VERD(integer x)
        {
            if (x > 0) return "vpositive";
            if (x < 0) return "vnegative";
            return "vzero";
        }

        string CMP(integer a, integer b)
        {
            if (a == b) return "vequal";
            if (a > b) return "vrose";
            return "vfell";
        }

        integer DEEP(integer n)
        {
            integer a = n;
            if (n == 0)
            {
                return llGetSPMaxMemory();
            }
            integer r = DEEP(n - 1);
            if (a < 0)
            {
                return r - 1;
            }
            return r;
        }

        // The bulk the boundary witness stores: a string of some 40000 bytes,
        // far above a call frame, so the two placements cannot be told apart
        // by a frame's 56 bytes either way. The counter is declared beside the
        // other locals and not in the walk's initializer: the pin's grammar
        // takes an expression there and not a declaration: Q348's compile probe
        // recorded the refusal and Q505 the fact Q476's set carries.
        string BULK(integer n)
        {
            string s = "";
            integer i = 0;
            for (i = 0; i < n; i += 1)
            {
                s += "0123456789";
            }
            return s;
        }

        // The boundary witness's two globals. KEEP is stored in state_entry and
        // dropped in changed; BASE is the peak with nothing stored.
        string KEEP;
        integer BASE;

        default
        {
            state_entry()
            {
                // Before a script asks for profiling the peak is zero, and it
                // stays zero through a call that grows memory.
                llSay(0, "sp_before " + VERD(llGetSPMaxMemory()));

                // Profiling on: the peak becomes positive and rises with a
                // deeper call. Starting it resets the peak to the usage at
                // that moment, which is why sp_on is positive rather than the
                // sum of everything the script has allocated.
                llScriptProfiler(1);
                integer p1 = DEEP(8);
                llSay(0, "sp_on " + VERD(p1));
                integer p2 = DEEP(24);
                llSay(0, "sp_rise " + CMP(p2, p1));

                // Profiling off with 0: the peak is not reset, so a shallow
                // read still answers the high-water mark, and a deeper call
                // folds nothing into it. A flag cleared before the sample
                // would lose everything allocated since the last event
                // boundary, which is the order the pin's own comment names.
                llScriptProfiler(0);
                integer p3 = llGetSPMaxMemory();
                llSay(0, "sp_noreset " + CMP(p3, p2));
                integer p4 = DEEP(48);
                llSay(0, "sp_frozen " + CMP(p4, p2));

                // 3 is neither 0 nor 1. Only the low bit is read, so 3 turns
                // profiling on and the peak rises again from the reset.
                llScriptProfiler(3);
                integer p5 = DEEP(64);
                llSay(0, "sp_flag3 " + CMP(p5, p4));

                // 2 has the low bit clear, so it turns profiling off and the
                // peak freezes at what the deeper call above left it.
                llScriptProfiler(2);
                integer p6 = DEEP(80);
                llSay(0, "sp_flag2 " + CMP(p6, p5));

                // The event-boundary pair, first half. Profiling back on from
                // off resets the peak to the usage at this call, and the read
                // takes that usage as the peak, so BASE is the peak with
                // nothing stored. A large global is then stored and not read.
                llScriptProfiler(1);
                BASE = llGetSPMaxMemory();
                llSay(0, "sp_reset " + VERD(BASE));
                KEEP = BULK(4000);
            }

            // The second handler of the same start, and the witness's second
            // half. The load posts state_entry and then the arrival changed,
            // both pending before the first pass (PhloxExecutionScheduler.cs
            // 536-583 at Pin10, the start sequence's own order), so this
            // handler starts in the same drive as the one above. Measured at
            // the pin, it folds nothing before running: the peak at this read
            // is the peak with nothing stored, and the usage the read's own
            // fold sees is already the dropped one. The pin's one sampling
            // site is StartEvent (3138-3144, the call commented `// Event
            // boundary` at 3143), reached only when the event queue is popped
            // for a script whose run state is Waiting (1847-1858); an event
            // popped otherwise is queued (1866) and delivered by
            // TransitionToWait's drain (1545), which calls DoEvent and samples
            // nothing. This handler reaches the drain, so the two handlers of
            // one start carry no sample between them on either side.
            changed(integer change)
            {
                KEEP = "";
                integer after = llGetSPMaxMemory();
                llSay(0, "sp_drop " + CMP(after, BASE));
            }
        }
        """;

    private static string RunScriptProfiler(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        string source = ScriptProfilerScript;
        UUID item = h.RezScript(source, ScriptProfilerAsset, ScriptProfilerItem);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count >= ScriptProfilerVerdicts && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException(
                "the profiler script did not say every verdict: " + h.Diagnose(item));
        }
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the profiler script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != ScriptProfilerVerdicts)
            throw new InvalidOperationException(
                $"the profiler script said {h.SaidOn.Count} lines, not {ScriptProfilerVerdicts}");
        foreach (var (channel, _) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the profiler script said on channel " + channel);
        }

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "asset " + ScriptProfilerAsset + " item " + ScriptProfilerItem);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }
}