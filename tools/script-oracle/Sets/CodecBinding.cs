// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// codec-binding.txt: P4.F1.14's iwStringCodec through the engine (Q349). Where
// stringcodec.txt calls the pin's LSLSystemAPI.iwStringCodec directly on a
// loaded script's API object, this set runs a real LSL script that calls the
// name the way a script calls it — the pin's own grammar declares it at
// Source/InWorldz.Phlox/grammar/funcs.txt 485 — so the host effects only a bound
// call can show are the ones recorded: the say the script makes with the answer,
// the ShoutError line the codec's LSLError puts on DEBUG_CHANNEL immediately
// before that say, the script's death when an exception leaves the call, and the
// length sleep a long input parks the script under.
//
// It is also the only recording that reaches GetLSLStringItem's other branches.
// stringcodec.txt's extraParams items are a string (cases 28-30) and an integer
// (case 32), because those are the two the input-codec cases needed; here the
// item is the *value* of an `input codec` pair, so the codec lowers it, finds
// HasCodec false and shouts it back, and the shout is the rendered text:
// "Invalid input codec: " plus whatever GetLSLStringItem made of that item. A
// string, an integer, a float, a key, a vector and a rotation each get a case,
// so a port that converted only string and integer — the gap the review's FIX
// named — answers a different text for the last four and does not match. The
// string and integer cases are repeats of stringcodec.txt's 30 and 32 on purpose:
// the same input on the other route is what makes the two recordings compare.
//
// The five result cases are the pin's own golden inputs and answer what
// stringcodec.txt already records for them — base16 of "Hello, World!", base64
// decode of that string's UTF-16 form, the uuid that validates (case 16), the
// base4k that does not (case 13, whose ValidateBase4k has no rule and returns
// -1, so the validate arm answers its third text), and base64 of the five bytes
// `48656c6c6f` decodes to (case 28, "SGVsbG8="). They are here because the
// engine route is the one a script takes, and because a case whose pin answer is
// already known from the other recording makes a divergence in this one a
// difference of route and not of input.
//
// How the lines read: `pin` and `engine` name the revision and the engine;
// `script` is SHA-256 of codec-binding.lsl, the source the tool generated and
// the Rust replay runs; then the fifteen `case N <name> <kind>` lines as one
// list, the kind being `result` for one that answers a value, `shout` for one
// whose call shouts and answers the empty string, and `kill` for the one whose
// exception stops the script; then the drive's chat in order as
// `said <channel> <hex>` of the message's UTF-8 bytes — a shouted case carries
// its DEBUG_CHANNEL line immediately before its channel-0 say, and a shout's
// text names no case, so the case order is what ties a shout to its case and
// the bytes are what the replay compares; then `status`, `on-run-queue` and
// `queue` for the dead script. The sleep is a second drive under a frozen clock,
// because a script that really sleeps 50 ms cannot be measured by a drive that
// pumps to the end: `sleepscript` is SHA-256 of codec-binding-sleep.lsl and
// `sleepcase N <name> <ms> <state>` records what the frozen clock read,
// `NextWakeup` minus the value the clock was frozen at.
//
// The kill case is last in the source for that reason: the pin stops the script
// at the exception, so nothing after it runs and nothing after it is said.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class CodecBindingSet : RecordingSet
    {
        public override string Name => "codec-binding";

        public override string Record(string revision, bool yengine) =>
            RunCodecBinding(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("codec-binding.lsl", CodecBindingScript()),
                ("codec-binding-sleep.lsl", CodecBindingSleepScript()),
            };
    }

    // ── The P4.F1.14 engine cases ────────────────────────────────────────────

    /// <summary>
    /// One case: the name the say carries, the LSL expression the script calls,
    /// and the kind. <c>Kind.Shout</c> is a call whose <c>LSLError</c> speaks on
    /// DEBUG_CHANNEL before the say and whose answer is the empty string;
    /// <c>Kind.Kill</c> is the call whose exception stops the script, so it is
    /// the source's last statement and says nothing.
    /// </summary>
    private enum CodecCaseKind
    {
        Result,
        Shout,
        Kill,
    }

    private readonly record struct CodecBindingCase(string Name, string Expr, CodecCaseKind Kind);

    /// <summary>
    /// The fifteen cases the review's FIX names, the six list item types only this
    /// recording can reach, and the repeated-key case the item's own self-review
    /// deferred. The inputs are the pin's own golden vectors and recorded cases
    /// where one matches: <c>Hello, World!</c> through base16 and base64, the
    /// fixed-width uuid the golden file validates, the base4k that does not
    /// validate, <c>48656c6c6f</c> through an <c>input codec</c> pair, and <c>0z</c>
    /// through a base16 decode — the pair <c>stringcodec.txt</c>'s case 42
    /// records — as the case that stops the script. The six <c>param-*</c> cases
    /// put each item type in the value slot of an <c>input codec</c> pair, so the
    /// codec lowers it and shouts it back, and the shout carries the text
    /// <c>GetLSLStringItem</c> made of it (<c>LSLList.cs</c> 437-464 at Pin10):
    /// the string as itself, the integer as its decimal, the float through
    /// <c>FloatToStringWith6FractionalDigits</c>, the key through its own
    /// <c>ToString</c> and then lowered, and the vector and the rotation through
    /// their two wrappers.
    /// </summary>
    private static readonly CodecBindingCase[] CodecBindingCases =
    {
        new("b16-encode", "iwStringCodec(\"Hello, World!\", \"base16\", 1, [])", CodecCaseKind.Result),
        new("b64-decode", "iwStringCodec(\"SABlAGwAbABvACwAIABXAG8AcgBsAGQAIQA=\", \"base64\", 0, [])", CodecCaseKind.Result),
        new("uuid-validate-pass", "iwStringCodec(\"0F8B4C9A-1234-5678-9ABC-DEF012345678\", \"uuid\", 2, [])", CodecCaseKind.Result),
        // `ValidateBase4k` has no rule and returns -1 for every input
        // (HalcyonStringCodec.cs 707-710), so the validate arm answers its third
        // text and not PASS or FAIL. The name says so, because a reader who took
        // it for a passing validation would be reading the wrong fact.
        new("b4k-validate-invalid", "iwStringCodec(\"Hello\", \"base4k\", 2, [])", CodecCaseKind.Result),
        new("inp-codec-string", "iwStringCodec(\"48656c6c6f\", \"base64\", 1, [\"input codec\", \"base16\"])", CodecCaseKind.Result),
        new("param-string", "iwStringCodec(\"x\", \"base16\", 1, [\"input codec\", \"rot13\"])", CodecCaseKind.Shout),
        new("param-int", "iwStringCodec(\"x\", \"base16\", 1, [\"input codec\", 7])", CodecCaseKind.Shout),
        new("param-float", "iwStringCodec(\"x\", \"base16\", 1, [\"input codec\", 1.5])", CodecCaseKind.Shout),
        new("param-key", "iwStringCodec(\"x\", \"base16\", 1, [\"input codec\", (key)\"0F8B4C9A-1234-5678-9ABC-DEF012345678\"])", CodecCaseKind.Shout),
        new("param-vector", "iwStringCodec(\"x\", \"base16\", 1, [\"input codec\", <1.5, 2, -3>])", CodecCaseKind.Shout),
        new("param-rotation", "iwStringCodec(\"x\", \"base16\", 1, [\"input codec\", <0, 0, 0, 1>])", CodecCaseKind.Shout),
        new("unknown-codec", "iwStringCodec(\"x\", \"rot13\", 1, [])", CodecCaseKind.Shout),
        new("empty-codec", "iwStringCodec(\"x\", \"\", 0, [])", CodecCaseKind.Shout),
        // The scan keeps the pair that came last, and this is the case that says
        // so. The pin walks every pair and does not stop at the first one it can
        // use (HalcyonStringCodec.cs 103-122): the first pair decodes the input
        // and the second, whose codec `HasCodec` does not know, shouts and returns
        // empty. An implementation that kept the first pair would answer
        // "SGVsbG8=" here and say nothing, so the recording tells the two orders
        // apart. `stringcodec.txt` has no repeated key across its 184 lines
        // (`docs/found/Q349.md`, the 2026-12-09 self-review), which is why the
        // ordering had no capture behind it until this case.
        new("two-pair-last-wins", "iwStringCodec(\"48656c6c6f\", \"base64\", 1, [\"input codec\", \"base16\", \"input codec\", \"rot13\"])", CodecCaseKind.Shout),
        new("codec-throw-kills", "iwStringCodec(\"0z\", \"base16\", 0, [])", CodecCaseKind.Kill),
    };

    /// <summary>
    /// The length-sleep case, in its own drive under a frozen clock. The script
    /// builds a 1,000-unit input by concatenating the ten-digit run a hundred
    /// times — the pin's own generator builds its long inputs the same way, and
    /// the sleep reads only the length — so the recording costs no fixture bytes
    /// and the input a script can build is the input a script can build.
    /// <c>(1000 / 100) * 5</c> is 50 ms, the least of the three arms
    /// (<c>HalcyonStringCodec.cs</c> 99-101 at Pin10).
    ///
    /// The script says nothing after the call, and that is deliberate rather than
    /// brevity: a pin's <c>ScriptSleep</c> replaces an earlier wake instead of
    /// adding to it, so any second sleep the drive made — the chat pause a say
    /// takes when the throttle is on, as the shout cases here take it — would
    /// overwrite the codec's 50 and this drive would read the wrong number from a
    /// script that did sleep. The state is the whole assertion: a port that wrote
    /// no wake leaves the script in Waiting and the pump below never sees Sleeping.
    /// </summary>
    private const string CodecBindingSleepSource =
        "default\n{\n    state_entry()\n    {\n        integer i;\n        string s;\n"
        + "        for (i = 0; i < 100; i++) s += \"0123456789\";\n"
        + "        iwStringCodec(s, \"base16\", 1, []);\n    }\n}\n";

    private const int CodecBindingSleepMs = 50;

    /// <summary>
    /// The prefix every <c>LSLError</c> line carries on DEBUG_CHANNEL. The codec
    /// calls <c>host.LSLError</c>, whose adapter is <c>ScriptShoutError("LSL
    /// Runtime Error: " + msg)</c> (LSLSystemAPI.cs 15780 and 276); that calls
    /// <c>ShoutError</c>, which writes <c>CapChatBytes("Script error: " + text)</c>
    /// on DEBUG_CHANNEL and then <c>ChatSleep()</c>'s 15 ms (LSLSystemAPI.cs
    /// 269-273 and 658-662). <c>stringcodec.txt</c>'s cases 23, 24, 27 and 30
    /// record the same prefix for three of the texts this drive shouts, so it is
    /// read off the pin's own recording and not guessed here.
    /// </summary>
    private const string CodecShoutPrefix = "Script error: LSL Runtime Error: ";

    /// <summary>
    /// The script's asset id. <c>RezScript</c> takes it and the pin's kill shout
    /// speaks it (<c>PhloxExecutionScheduler.cs</c> 3475), so a fixed key is what
    /// makes the recorded shout reproduce; IntKill.cs's <c>KillAsset</c> is the
    /// same choice for the same reason.
    /// </summary>
    private static readonly UUID CodecBindingAsset = new("00000000-0000-0000-0000-000000003491");

    private static string CodecBindingScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (CodecBindingCase c in CodecBindingCases)
        {
            if (c.Kind == CodecCaseKind.Kill)
            {
                // Last, and with no say after it: the pin stops the script here.
                sb.Append("        ").Append(c.Expr).Append(";\n");
                continue;
            }
            sb.Append("        llSay(0, \"").Append(c.Name).Append(" \" + (string)(")
                .Append(c.Expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private static string CodecBindingSleepScript() => CodecBindingSleepSource;

    private static string RunCodecBinding(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        Require(h.Engine.Name == "InWorldz.Phlox", "the codec binding run engine is " + h.Engine.Name);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        string source = CodecBindingScript();
        UUID item = h.RezScript(source, CodecBindingAsset);
        var tap = new EventTap(h, item);

        // The drive's chat, in order: a shouted case carries its DEBUG_CHANNEL
        // line immediately before its channel-0 say, and the say of a shouted
        // case is the empty value the codec returned after the shout. The kill
        // case says nothing and stops the script.
        int expected = 0;
        foreach (CodecBindingCase c in CodecBindingCases)
        {
            if (c.Kind == CodecCaseKind.Kill)
            {
                continue;
            }
            expected += c.Kind == CodecCaseKind.Shout ? 2 : 1;
        }
        expected++; // the kill shout
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed" && h.SaidOn.Count >= expected, Cap))
            throw new InvalidOperationException("the codec binding script did not run every case: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.SaidOn.Count != expected)
            throw new InvalidOperationException($"the codec binding script said {h.SaidOn.Count} lines, not {expected}");

        int at = 0;
        foreach (CodecBindingCase c in CodecBindingCases)
        {
            if (c.Kind == CodecCaseKind.Kill)
            {
                continue;
            }
            if (c.Kind == CodecCaseKind.Shout)
            {
                // A shout names no case: its text is the pin's own, so the case
                // order is what ties this line to this case and the bytes below
                // are what the replay compares. The prefix is the one every
                // LSLError takes — the codec's host adapter is
                // ScriptShoutError("LSL Runtime Error: " + msg) (LSLSystemAPI.cs
                // 15780 and 276) and ShoutError writes "Script error: " + text on
                // DEBUG_CHANNEL (658-662) — and stringcodec.txt's cases 23, 24, 27
                // and 30 already carry all three of the texts compared whole below.
                RequireChat(h.SaidOn, at, global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL, CodecShoutPrefix, "shout");
                string shout = h.SaidOn[at].Item2;
                // The six `param-*` cases exist to find out what the pin renders,
                // so those take the prefix and the recording carries the text; the
                // other three are the pin's own and are compared whole. The switch
                // has no arm that lets an unrecognised name through: a case added
                // without one fails here rather than asserting nothing.
                if (c.Name.StartsWith("param-"))
                {
                    Require(shout.StartsWith(CodecShoutPrefix + "Invalid input codec: "),
                        c.Name + " shout is not an invalid-input-codec one: " + shout);
                }
                else
                {
                    string wantShout = c.Name switch
                    {
                        "unknown-codec" => CodecShoutPrefix + "Error: \"rot13\" is not a valid codec for iwStringCodec!",
                        "empty-codec" => CodecShoutPrefix + "Error: No codec specified for iwStringCodec!",
                        "two-pair-last-wins" => CodecShoutPrefix + "Invalid input codec: rot13",
                        _ => throw new InvalidOperationException("no expected shout for case " + c.Name),
                    };
                    Require(shout == wantShout, c.Name + " shout is " + shout + ", not " + wantShout);
                }
                at++;
            }
            RequireChat(h.SaidOn, at, 0, c.Name + " ", "say");
            at++;
        }

        // The stop the pin records for the dead script: RunState Killed, the
        // GeneralEnable flag off, the script off the run queue, and the
        // termination reason the engine's message (TerminateWithError,
        // PhloxExecutionScheduler.cs 3452-3476). The codec's exception is
        // FrameworkText.WithFrameworkMessage's, so the reason is the
        // Convert.ToByte text the golden vectors carry for "0z".
        string status = h.StatusOf(item);
        string terminated = "Additional non-parsable characters are at the end of the string.";
        if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False") ||
            !status.Contains("terminated=" + terminated))
        {
            throw new InvalidOperationException("the killed script's status is " + status);
        }
        if (h.IsOnRunQueue(item))
        {
            throw new InvalidOperationException("the killed script is still on the run queue");
        }
        RequireChat(h.SaidOn, at, global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL, "", "kill shout");
        string kill = h.SaidOn[at].Item2;
        string expectedKill =
            "Script error: Script " + CodecBindingAsset +
            " encountered a problem and was stopped: " + terminated;
        if (kill != expectedKill)
        {
            throw new InvalidOperationException("the kill shout is " + kill);
        }
        at++;
        if (at != h.SaidOn.Count)
        {
            throw new InvalidOperationException($"{h.SaidOn.Count - at} chat lines came outside the case order");
        }

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        for (int n = 0; n < CodecBindingCases.Length; n++)
        {
            CodecBindingCase c = CodecBindingCases[n];
            string kind = c.Kind switch
            {
                CodecCaseKind.Result => "result",
                CodecCaseKind.Shout => "shout",
                _ => "kill",
            };
            Line(sb, "case " + (n + 1) + " " + c.Name + " " + kind);
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);

        // The sleep, in its own drive under a frozen clock. The clock is frozen
        // before the script loads, as stringcodec.txt's drive freezes it, so the
        // sleep the codec writes is the only wake the script can have and
        // `NextWakeup` minus the frozen value is that sleep exactly. The script
        // says nothing after the call, which is why this is its own drive and
        // not a case of the other: a pin's `ScriptSleep` replaces an earlier
        // wake (`LSLSystemAPI.cs` 241-250), so any second sleep the drive made
        // — the chat pause a say takes with the throttle on — would overwrite
        // the codec's and this drive would read the wrong number from a script
        // that did sleep. A port that wrote no sleep never reaches Sleeping, so
        // the `PumpUntil` below fails on the state and not on a number read
        // from a script that never slept.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            string sleepSource = CodecBindingSleepSource;
            UUID sleepItem = h.RezScript(sleepSource);
            var sleepTap = new EventTap(h, sleepItem);
            if (!sleepTap.PumpUntil(() => h.RunStateOf(sleepItem) == "Sleeping", Cap))
            {
                throw new InvalidOperationException(
                    "the sleep script did not park: " + h.RunStateOf(sleepItem) + " " + h.Diagnose(sleepItem));
            }
            var state = (RuntimeState)h.StateOf(sleepItem);
            int sleep = (int)((long)state.NextWakeup - (long)now);
            Require(
                sleep == CodecBindingSleepMs,
                $"the sleep script parked for {sleep} ms, not {CodecBindingSleepMs}");
            Line(sb, "sleepscript " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(sleepSource))));
            Line(sb, "sleepcase 1 length-1000 " + sleep + " " + h.RunStateOf(sleepItem));
        }
        finally
        {
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
        return sb.ToString();
    }

    /// <summary>
    /// The chat line at <c>at</c> must be on <paramref name="channel"/> and start
    /// with <paramref name="prefix"/>, so a line out of place or a stray one fails
    /// here rather than in the compare.
    ///
    /// An empty <paramref name="prefix"/> checks the channel and the position
    /// only, and the caller then asserts the text itself: that is the kill shout,
    /// whose wording names the script's asset and the engine's message and is
    /// compared whole a few lines below rather than by prefix.
    /// </summary>
    private static void RequireChat(
        IReadOnlyList<(int Channel, string Message)> said,
        int at,
        int channel,
        string prefix,
        string what)
    {
        if (at >= said.Count)
        {
            throw new InvalidOperationException($"the {what} is missing");
        }
        var (lineChannel, lineMessage) = said[at];
        if (lineChannel != channel)
        {
            throw new InvalidOperationException($"the {what} is on channel {lineChannel}");
        }
        if (prefix.Length > 0 && !lineMessage.StartsWith(prefix))
        {
            throw new InvalidOperationException($"the {what} is {lineMessage}");
        }
    }
}