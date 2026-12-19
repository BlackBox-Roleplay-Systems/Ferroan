// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// camera.txt: Q480's camera recording (P4.G9.6), one run on the pin's Phlox
// engine. Of the row's twelve functions this set records the four the row can
// bind at the bridge Q432d left: the two deprecated take-and-release calls and
// the two constant getters. The other eight are the row's blocked half, and
// docs/found/Q480.md names what each of them still needs.
//
// The script calls each of the four once, and every line is a
// `said <channel> <hex>` of the chat the engine produced, in order:
//
//   llTakeCamera  the `Script error: Command deprecated: llTakeCamera` shout
//     (LSLSystemAPI.cs 3623, `Deprecated` 279 through `ScriptShoutError`
//     269-273 and `ShoutError` 658-662) is the DEBUG_CHANNEL line between the
//     `before take` and `after take` says — the order proving the call went on
//     and spoke, and the pin's own test names the text
//     (HalcyonChecksTests.cs 212). The argument is a fixed key text the body
//     never reads (`Deprecated` takes the command's name alone), and the
//     release's argument is a different one, so a body that echoed its
//     argument into the shout diverges here.
//   llReleaseCamera  the same shape with its own text
//     (LSLSystemAPI.cs 3625, HalcyonChecksTests.cs 213).
//   llGetCameraAspect  the script's own `F` float formatter (the ground set's,
//     sign, 24-bit significand, power of two) says the constant `1.7778f`
//     (LSLSystemAPI.cs 2187-2192: "Return standard widescreen 16:9 default")
//     as exact bits, so an answer one ulp off, or the FOV's value, fails the
//     compare.
//   llGetCameraFOV  the same for `1.0472f` (LSLSystemAPI.cs 2193-2198, the
//     Firestorm-default comment).
//
// The `F` formatter is lossless for both constants: each is a finite positive
// float, so the line is `+<significand>p<exponent>` and no formatting rule
// outside the script's own arithmetic touches it.
//
// The file's lines, in order: `pin`, `engine`, `script` (the SHA-256 of
// camera.lsl), `asset` (the fixed asset the script is rezzed with), one
// `said` line per chat line, then `run-state`. camera.sha256 is the SHA-256 of
// camera.txt alone (Q432). camera.lsl is the script. The Rust compare in
// crates/ferroan-scene/src/frame/tests/camera_replay.rs replays the run
// through the region start and compares every line.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class CameraSet : RecordingSet
    {
        public override string Name => "camera";

        public override string Record(string revision, bool yengine) => RunCamera(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("camera.lsl", CameraScript) };
    }

    // The asset this set rez's with (Q480), pinned to a value no other set
    // uses: the harness's asset service is shared by every run of one process,
    // and the loader's bytecode cache keys on the asset id alone.
    private static readonly UUID CameraAsset = new("00000000-0000-0000-0000-000000004800");

    // The one script: the ground set's `F` float formatter over the two
    // constants, and the before/after say pairs around the two deprecated
    // calls, whose shouts are the DEBUG_CHANNEL lines between each pair.
    private const string CameraScript =
        "string F(float f)\n"
        + "{\n"
        + "    if (f != f) return \"nan\";\n"
        + "    string s = \"+\";\n"
        + "    if (f < 0.0)\n"
        + "    {\n"
        + "        s = \"-\";\n"
        + "        f = -f;\n"
        + "    }\n"
        + "    else if (f == 0.0)\n"
        + "    {\n"
        + "        if (llAtan2(0.0, f) > 1.0) s = \"-\";\n"
        + "        return s + \"0\";\n"
        + "    }\n"
        + "    if (f - f != 0.0) return s + \"inf\";\n"
        + "    integer e = 0;\n"
        + "    while (f >= 2.0)\n"
        + "    {\n"
        + "        f = f / 2.0;\n"
        + "        e = e + 1;\n"
        + "    }\n"
        + "    while (f < 1.0)\n"
        + "    {\n"
        + "        f = f * 2.0;\n"
        + "        e = e - 1;\n"
        + "    }\n"
        + "    return s + (string)((integer)(f * 8388608.0)) + \"p\" + (string)(e - 23);\n"
        + "}\n"
        + "\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"before take\");\n"
        + "        llTakeCamera(\"01234567-89ab-cdef-0123-456789abcdef\");\n"
        + "        llSay(0, \"after take\");\n"
        + "        llSay(0, \"before release\");\n"
        + "        llReleaseCamera(\"fedcba98-7654-3210-fedc-ba9876543210\");\n"
        + "        llSay(0, \"after release\");\n"
        + "        llSay(0, \"aspect \" + F(llGetCameraAspect()));\n"
        + "        llSay(0, \"fov \" + F(llGetCameraFOV()));\n"
        + "    }\n"
        + "}\n";

    // The chat lines the run produces: eight in all — the six channel-0 says
    // (the two before/after pairs and the two constant lines) and the two
    // deprecated shouts on DEBUG_CHANNEL (SlConst.cs 77).
    private const int CameraSaidCount = 8;
    private const int CameraShoutCount = 2;

    private static string RunCamera(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        using (var h = new SchedulerHarness(withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            Line(sb, "engine " + h.Engine.Name);
            UUID item = h.RezScript(CameraScript, CameraAsset);
            var tap = new EventTap(h, item);
            if (!tap.PumpUntil(
                    () => h.SaidOn.Count >= CameraSaidCount && h.RunStateOf(item) == "Waiting",
                    Cap))
            {
                throw new InvalidOperationException("the camera script did not finish: " + h.Diagnose(item));
            }
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.RunStateOf(item);
            if (status != "Waiting")
                throw new InvalidOperationException("the camera script is " + status);
            if (h.SaidOn.Count != CameraSaidCount)
                throw new InvalidOperationException(
                    $"the camera run said {h.SaidOn.Count} lines, not {CameraSaidCount}");
            int shouts = h.SaidOn.Count(s => s.Channel == global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL);
            if (shouts != CameraShoutCount)
                throw new InvalidOperationException(
                    $"the camera run said {shouts} DEBUG_CHANNEL lines, not {CameraShoutCount}");

            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(CameraScript))));
            Line(sb, "asset " + CameraAsset);
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "run-state " + status);
        }

        return sb.ToString();
    }
}