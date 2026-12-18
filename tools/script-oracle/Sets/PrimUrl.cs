// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// primurl.txt: Q492's prim URL and particle burst recording (P4.G10.6), one
// run on the pin's Phlox engine. The script calls each of the row's six
// functions once and says what it observed, so every line is a
// `said <channel> <hex>` of the chat the engine produced, in order:
//
//   the four deprecated particle bursts  each `Command deprecated` shout
//     (LSLSystemAPI.cs 10123-10126, through Deprecated 279 and ShoutError
//     658-662) is the DEBUG_CHANNEL line immediately before the say that
//     follows its own call — the order proving each call went on, and each
//     text its own, so a swapped or missing shout fails the compare. The
//     pin's own test names the four texts (HalcyonChecksTests.cs 208-211).
//   llSetPrimURL  the pin's body is empty (LSLSystemAPI.cs 17497): the say
//     after it arrives with no line of its own, proving the call is silent
//     and did not stop the script.
//   llRefreshPrimURL  its `llRefreshPrimURL - not yet supported` shout
//     (LSLSystemAPI.cs 17499, the text StringListRowTests.cs 217-220 names)
//     sits immediately before the say that follows its own call.
//
// The `particles before` and `particles after` lines hold the harness part's
// ParticleSystem byte count (SceneObjectPart.cs 826) around the run: the four
// bursts are the deprecated no-ops above and write no particle system, so the
// count stays at the part's initial empty bytes (SceneObjectPart.cs 391). The
// row's "the particle system the bursts write" clause is this: none.
//
// The file's lines, in order: `pin`, `engine`, `script` (the SHA-256 of
// primurl.lsl), `asset` (the fixed asset the script is rezzed with),
// `particles before`, one `said` line per chat line, `particles after`, then
// `run-state`. primurl.sha256 is the SHA-256 of primurl.txt alone (Q432).
// primurl.lsl is the script. The Rust compare in
// crates/ferroan-scripting/tests/prim_url.rs replays the run through the
// region start and compares every line.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PrimUrlSet : RecordingSet
    {
        public override string Name => "primurl";

        public override string Record(string revision, bool yengine) => RunPrimUrl(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("primurl.lsl", PrimUrlScript) };
    }

    // The asset this set rez's with (Q492), pinned to a value no other set
    // uses: the harness's asset service is shared by every run of one process.
    private static readonly UUID PrimUrlAsset = new("00000000-0000-0000-0000-000000004992");

    // The one script. Each of the six calls is followed by the say that proves
    // the script went on; the four bursts' and llRefreshPrimURL's shouts are
    // the DEBUG_CHANNEL lines immediately before those says, and
    // llSetPrimURL's silence is the absence of one.
    private const string PrimUrlScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before explosion\");\n"
        + "        llMakeExplosion(1, 1.0, 1.0, 1.0, 1.0, \"t\", <1.0, 2.0, 3.0>);\n"
        + "        llSay(0, \"after explosion\");\n"
        + "        llSay(0, \"before fountain\");\n"
        + "        llMakeFountain(1, 1.0, 1.0, 1.0, 1.0, 0, \"t\", <1.0, 2.0, 3.0>, 0.5);\n"
        + "        llSay(0, \"after fountain\");\n"
        + "        llSay(0, \"before smoke\");\n"
        + "        llMakeSmoke(1, 1.0, 1.0, 1.0, 1.0, \"t\", <1.0, 2.0, 3.0>);\n"
        + "        llSay(0, \"after smoke\");\n"
        + "        llSay(0, \"before fire\");\n"
        + "        llMakeFire(1, 1.0, 1.0, 1.0, 1.0, \"t\", <1.0, 2.0, 3.0>);\n"
        + "        llSay(0, \"after fire\");\n"
        + "        llSay(0, \"before primurl\");\n"
        + "        llSetPrimURL(\"http://example.invalid/\");\n"
        + "        llSay(0, \"after primurl\");\n"
        + "        llSay(0, \"before refreshprimurl\");\n"
        + "        llRefreshPrimURL();\n"
        + "        llSay(0, \"after refreshprimurl\");\n"
        + "    }\n}\n";

    // The chat lines the run produces: twelve on channel 0 — the six "before"
    // and "after" pairs — and the five shouts on DEBUG_CHANNEL (SlConst.cs
    // 77): the four deprecated bursts and llRefreshPrimURL.
    private const int PrimUrlSayCount = 17;
    private const int PrimUrlShoutCount = 5;

    private static string RunPrimUrl(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        using (var h = new SchedulerHarness(withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            Line(sb, "engine " + h.Engine.Name);
            // The part's particle system before the run: the initial empty
            // bytes (SceneObjectPart.cs 391). The deprecated bursts write no
            // particle system, so the count after the run is the same.
            int particlesBefore = h.Prim.ParticleSystem.Length;
            UUID item = h.RezScript(PrimUrlScript, PrimUrlAsset);
            var tap = new EventTap(h, item);
            if (!tap.PumpUntil(
                    () => h.SaidOn.Count >= PrimUrlSayCount && h.RunStateOf(item) == "Waiting",
                    Cap))
            {
                throw new InvalidOperationException("the prim-url script did not finish: " + h.Diagnose(item));
            }
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.RunStateOf(item);
            if (status != "Waiting")
                throw new InvalidOperationException("the prim-url script is " + status);
            if (h.SaidOn.Count != PrimUrlSayCount)
                throw new InvalidOperationException(
                    $"the prim-url run said {h.SaidOn.Count} lines, not {PrimUrlSayCount}");
            int shouts = h.SaidOn.Count(s => s.Channel == global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL);
            if (shouts != PrimUrlShoutCount)
                throw new InvalidOperationException(
                    $"the prim-url run said {shouts} DEBUG_CHANNEL lines, not {PrimUrlShoutCount}");
            int particlesAfter = h.Prim.ParticleSystem.Length;
            if (particlesAfter != particlesBefore)
                throw new InvalidOperationException(
                    $"the prim-url run wrote a particle system: {particlesBefore} bytes became {particlesAfter}");

            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(PrimUrlScript))));
            Line(sb, "asset " + PrimUrlAsset);
            Line(sb, "particles before " + particlesBefore);
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "particles after " + particlesAfter);
            Line(sb, "run-state " + status);
        }

        return sb.ToString();
    }
}