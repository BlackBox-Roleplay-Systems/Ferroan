// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// instant-message.txt: llInstantMessage (Q369, P4.F3.5) on the pin's Phlox
// engine, recorded with a transfer module installed on the scene so the grid
// send itself is on the record.
//
// The body under recording is LSLSystemAPI.cs 1678-1723 at Pin10
// (7dbaf74dd6d4c520d31875b7e37a31fade29323a). ScriptSleep(2000) is the call's
// first statement — before the key parse and before the module lookup — so the
// wake is 2000 ms on every path the body survives. A key UUID.TryParse refuses,
// and the zero key, return with no shout (1681-1682). A missing
// IMessageTransferModule returns the same way (1684-1685). The message is cut by
// CapInstantMessage to 1023 UTF-8 bytes (MaxInstantMessageBytes 1713,
// CapInstantMessage 1723, CapUtf8Bytes 1573-1582), a multibyte character
// the cut would split dropped whole, and an empty message stays empty and is
// still sent. The grid message is the body's GridInstantMessage literal
// (1688-1708): dialog (byte)InstantMessageDialog.MessageFromObject, offline 1,
// fromGroup false, imSessionID the part's UUID, fromAgentID the part's owner,
// fromAgentName the part's name, Position the part's absolute position,
// ParentEstateID the region's EstateSettings.ParentEstateID, RegionID the
// region's, timestamp (uint)Util.UnixTimeSinceEpoch(), and the binary bucket
// Util.StringToBytes256 of "RegionName/int X/int Y/int Z" (Util.cs 2880-2883).
// The send is tr.SendInstantMessage(msg, success => {}) (1710), whose callback
// the body leaves empty.
//
// Every id the body reads is distinct from every other one it could have read —
// the part's UUID, its owner, the recipient, the prim's name and its position —
// so a body that read a different field puts a different value on the record,
// and the run Requires each field against the scene's own value rather than
// trusting the literal. The scene-derived values (the region id, the region
// name, the estate's parent id, the prim's position) are read from the run's own
// scene and recorded, never assumed. The timestamp is the one run-varying field:
// the recording carries whether it is set, and the run Requires it to be the
// capture's own unix seconds within five, the discipline
// fixtures/give/cases.json's timestampSet carries.
//
// The eight sections are the plan's list (PHASE4-FUNCTIONS-COMMS.md, P4.F3.5):
// a normal send, an empty message, a message of 1023 UTF-8 bytes and one byte
// more than it, a multibyte character the cut would split, a bad key, a zero key
// and no transfer module, the split-character case beside the plan's three
// because it is the cut's own edge and not a length. The three cut sections are
// three of the five cases the pin's own Tests/InWorldz.Phlox.Tests/
// InstantMessageCapTests.cs 47-90 records; that test is read for its cases and
// its code is not copied, and the two it holds beside them — multibyte
// characters that fit the cap, and 600 of them far over it — are the Rust port's
// unit test's (crates/ferroan-scene/src/instant_message.rs,
// the_message_cut_is_the_pins).
//
// The recording is of the Phlox body and carries no YEngine section: the
// harness's engine is Phlox whatever --yengine asked for, and YEngine's five
// divergences — the empty-message and missing-module return with no sleep
// (LSL_Api.cs 4320-4321), the bad key's shout and its 2000 ms (4323-4327),
// offline 0 (4340), ParentEstateID from EstateSettings.EstateID (4341) and the
// 1024-character cut (4344), with the sleep after the send (4349) — are recorded
// in NOTICE.md and docs/found/Q369.md, which is what the plan's "recorded and
// are not a pass failure" asks of them (PHASE4-FUNCTIONS-COMMS.md, P4.F3.5).
//
// The seven scripts are the inputs, one per section that sends or refuses; the
// no-module section reuses instant-message-send.lsl on a scene with no module,
// as the plan's "No transfer module" case is. The Rust compare in
// crates/ferroan-scene/src/frame/tests/instant_message_replay.rs replays every
// section on the Ferroan frame through the region-start path with a spy door.

using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class InstantMessageSet : RecordingSet
    {
        public override string Name => "instant-message";

        public override string Record(string revision, bool yengine) => RunInstantMessage(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("instant-message-send.lsl", ImSendScript),
                ("instant-message-empty.lsl", ImEmptyScript),
                ("instant-message-cut-1023.lsl", ImCut1023Script),
                ("instant-message-cut-1024.lsl", ImCut1024Script),
                ("instant-message-cut-split.lsl", ImCutSplitScript),
                ("instant-message-bad-key.lsl", ImBadKeyScript),
                ("instant-message-zero-key.lsl", ImZeroKeyScript),
            };
    }

    // ── The ids and the scene of the recording (Q369) ────────────────────────

    // The part every section rezzes into, its owner and the recipient. Each is
    // distinct from the others and from every id the body could have read, so a
    // field read from the wrong one reads differently here.
    private static readonly UUID ImPrim = new("00000000-0000-0000-0000-000003690001");
    private static readonly UUID ImOwner = new("00000000-0000-0000-0000-000003690002");
    private static readonly UUID ImRecipient = new("00000000-0000-0000-0000-000003690003");
    private const string ImZeroKey = "00000000-0000-0000-0000-000000000000";
    private const string ImBadKey = "not-a-key";
    private const string ImPrimName = "ImPrim";

    // The scene's own three values, each one set to something its Ferroan
    // counterpart is not. A test scene installs none of them: `RegionInfo.cs` 64
    // leaves `RegionID` at `UUID.Zero`, 351-357 leaves `RegionName` empty and
    // `EstateSettings.cs` 80 leaves `ParentEstateID` at 1, which are the very
    // values the frame holds until the region installs a region id and loads an
    // estate row. A recording that carried them would not say whether the body
    // read `World.RegionInfo` or the defaults beside it, and those three fields
    // are the whole of what the scene gives the message.
    private static readonly UUID ImRegion = new("00000000-0000-0000-0000-000003690004");
    private const string ImRegionName = "ImRegion";
    private const uint ImEstateParent = 3690;

    // A position whose three coordinates are not whole, so the body's (int)
    // casts of the bucket text (1706-1707) are pinned to truncation and not to
    // rounding: 12, 40 and 23, where a rounded text would read 13, 41 and 24.
    // Every coordinate is a binary fraction, so the read-back Require compares
    // exactly. A negative cannot be carried here and not in a region either:
    // `Scene.PositionIsInCurrentRegion` (`Scene.cs` 3074-3085) refuses a negative
    // X or Y, and the group's setter starts a crossing instead of moving the
    // part when it refuses (931-953), so a settled part's coordinates are inside
    // the region. The Rust port's own unit test holds the negative case, where
    // truncation and flooring part company.
    private static readonly Vector3 ImAt = new(12.75f, 40.5f, 23.5f);

    // A non-empty message at or under this many UTF-8 bytes is recorded whole in
    // hex; a longer one, and the empty one, is recorded as its byte count and its
    // SHA-256, so the recording stays small where the text is a kilobyte of 'a'
    // and no short line carries no text.
    private const int ImMessageHexLimit = 64;

    // ── The messages and the scripts ─────────────────────────────────────────

    // The pin's `MaxInstantMessageBytes` (1713), which `CapInstantMessage` (1723)
    // hands to `CapUtf8Bytes` (1573-1582). Every section's text is built from
    // these values and every section Requires the text the body handed the module
    // to be the one beside it, so a script cannot embed a message its section
    // does not require back — which is also what says the engine read the source's
    // non-ASCII character as the character and not as the bytes beside it.
    private const int ImMessageBytes = 1023;

    // U+00E9, two bytes in UTF-8, so the cut-split text is 1024 bytes in 1023
    // characters and the cut at 1023 lands inside it. Spelled as the escape here
    // and carried into the script as the character itself, which is what the
    // committed .lsl holds and what the Rust replay reads.
    private const char ImSplitChar = '\u00E9';

    private const string ImSendText = "hello from the script";
    private const string ImEmptyText = "";
    private const string ImBadKeyText = "nobody in particular";
    private const string ImZeroKeyText = "the zero key";

    /// Exactly the cap, so the boundary is recorded as a send whole and not a cut.
    private static string ImCut1023Text => new string('a', ImMessageBytes);

    /// One byte more than the cap. What the body hands the module is the cap's
    /// worth, and the section Requires that and not the text the script carries.
    private static string ImCut1024Text => new string('a', ImMessageBytes + 1);
    private static string ImCut1024SentText => new string('a', ImMessageBytes);

    /// 1022 one-byte characters and one two-byte character: the cut would split
    /// the last one, which `CapUtf8Bytes` backs off past (1580), so what the body
    /// hands the module is the 1022 characters before it and the character is
    /// dropped whole rather than replaced.
    private static string ImCutSplitText => new string('a', ImMessageBytes - 1) + ImSplitChar;
    private static string ImCutSplitSentText => new string('a', ImMessageBytes - 1);

    private static string ImScript(string recipient, string message)
        => "default {\n"
           + "    state_entry() {\n"
           + "        llInstantMessage(\"" + recipient + "\", \"" + message + "\");\n"
           + "    }\n"
           + "}\n";

    private static string ImSendScript => ImScript(ImRecipient.ToString(), ImSendText);
    private static string ImEmptyScript => ImScript(ImRecipient.ToString(), ImEmptyText);
    private static string ImBadKeyScript => ImScript(ImBadKey, ImBadKeyText);
    private static string ImZeroKeyScript => ImScript(ImZeroKey, ImZeroKeyText);
    private static string ImCut1023Script => ImScript(ImRecipient.ToString(), ImCut1023Text);
    private static string ImCut1024Script => ImScript(ImRecipient.ToString(), ImCut1024Text);
    private static string ImCutSplitScript => ImScript(ImRecipient.ToString(), ImCutSplitText);

    // ── The transfer-module recorder ─────────────────────────────────────────

    /// <summary>
    /// The scene's IMessageTransferModule for the recording: it takes every send
    /// the body makes and answers the body's empty callback, and delivers
    /// nothing. The pin's own harness test stand-in
    /// (Tests/InWorldz.Phlox.Tests/EstateAccessTests.cs 34-51) is a DispatchProxy
    /// over the interface; this implements the interface directly, because the
    /// three members are the whole of it and a concrete class cannot be sealed
    /// against a proxy's base.
    /// </summary>
    private sealed class RecordingTransfer : IMessageTransferModule
    {
        private readonly List<GridInstantMessage> m_sent = [];

        /// <summary>Every message the body handed the module, in call order.</summary>
        public IReadOnlyList<GridInstantMessage> Sent
        {
            get { lock (m_sent) return m_sent.ToArray(); }
        }

        /// <summary>Whether the body's result callback was invoked.</summary>
        public int ResultCalls { get; private set; }

        public event UndeliveredMessage OnUndeliveredMessage
        {
            add { }
            remove { }
        }

        public void SendInstantMessage(GridInstantMessage im, MessageResultNotification result, bool ToRootOnly = false)
        {
            lock (m_sent) m_sent.Add(im);
            RootOnly = ToRootOnly;
            result?.Invoke(true);
            ResultCalls++;
        }

        /// <summary>The ToRootOnly the last send carried; the body passes none.</summary>
        public bool RootOnly { get; private set; }

        public void HandleUndeliverableMessage(GridInstantMessage im, MessageResultNotification result)
        {
            throw new InvalidOperationException("the body reached HandleUndeliverableMessage");
        }
    }

    // ── The rig ──────────────────────────────────────────────────────────────

    /// <summary>One section's harness, its part and its recorder.</summary>
    private sealed class ImRig : IDisposable
    {
        private readonly SchedulerHarness m_harness;

        public ImRig(SchedulerHarness harness, RecordingTransfer? transfer, SceneObjectPart part)
        {
            m_harness = harness;
            Harness = harness;
            Transfer = transfer;
            Part = part;
        }

        public SchedulerHarness Harness { get; }
        public RecordingTransfer? Transfer { get; }
        public SceneObjectPart Part { get; }

        public void Dispose() => m_harness.Dispose();
    }

    /// <summary>
    /// A harness for one section: the ChatModule that would record a shout, the
    /// transfer module when the section installs one and a Requires that none is
    /// installed when it does not, and the one part every section rezzes into.
    /// Each section builds its own, because SceneBase.RegisterModuleInterface
    /// (SceneBase.cs 407-419) keeps the first registration and replaces none.
    /// </summary>
    private static ImRig ImRigCreate(bool yengine, bool withModule)
    {
        var harness = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(harness, yengine);
        SceneHelpers.SetupSceneModules(harness.Scene, harness.Config, new ChatModule());
        Require(harness.Engine.Name == "InWorldz.Phlox", "the engine is " + harness.Engine.Name);

        // The body reads all three off `World.RegionInfo` (1703, 1705 and the
        // bucket's 1706-1707), so the rig installs them before any section runs
        // and requires them back: a section that ran on a default would record
        // a field Ferroan's own placeholder agrees with.
        harness.Scene.RegionInfo.RegionID = ImRegion;
        harness.Scene.RegionInfo.RegionName = ImRegionName;
        harness.Scene.RegionInfo.EstateSettings.ParentEstateID = ImEstateParent;
        Require(
            harness.Scene.RegionInfo.RegionID == ImRegion
                && harness.Scene.RegionInfo.RegionName == ImRegionName
                && harness.Scene.RegionInfo.EstateSettings.ParentEstateID == ImEstateParent,
            "the scene did not take the recording's region id, name or estate parent");

        Require(
            harness.Scene.RequestModuleInterface<IMessageTransferModule>() is null,
            "the scene already carries a transfer module, so the section cannot say which side of the lookup it ran on");
        RecordingTransfer? transfer = null;
        if (withModule)
        {
            transfer = new RecordingTransfer();
            harness.Scene.RegisterModuleInterface<IMessageTransferModule>(transfer);
            Require(
                harness.Scene.RequestModuleInterface<IMessageTransferModule>() is not null,
                "the transfer module did not register, so the section would record the no-module path");
        }

        var part = new SceneObjectPart(ImOwner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = ImPrimName,
            UUID = ImPrim,
        };
        var group = new SceneObjectGroup(part);
        harness.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = ImAt;
        Require(
            SamePosition(part.AbsolutePosition, ImAt),
            "the part is not at the recorded position: " + part.AbsolutePosition);
        return new ImRig(harness, transfer, part);
    }

    private static bool SamePosition(Vector3 a, Vector3 b) => a.X == b.X && a.Y == b.Y && a.Z == b.Z;

    // ── The recording ────────────────────────────────────────────────────────

    private static string RunInstantMessage(string revision, bool yengine)
    {
        // The frozen clock the wake is read against, as the sleeps recording
        // runs it: NextWakeup minus the clock is the wake, never a raw value.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        var sb = new StringBuilder();
        try
        {
            Line(sb, "pin " + revision);

            using (var rig = ImRigCreate(yengine, withModule: true))
            {
                ImSection(sb, rig, "send", ImSendScript, ImSendText, ImRecipient, 1);
                ImSection(sb, rig, "empty", ImEmptyScript, ImEmptyText, ImRecipient, 1);
                ImSection(sb, rig, "cut-1023", ImCut1023Script, ImCut1023Text, ImRecipient, 1);
                ImSection(sb, rig, "cut-1024", ImCut1024Script, ImCut1024SentText, ImRecipient, 1);
                ImSection(sb, rig, "cut-split", ImCutSplitScript, ImCutSplitSentText, ImRecipient, 1);
                ImSection(sb, rig, "bad-key", ImBadKeyScript, null, null, 0);
                ImSection(sb, rig, "zero-key", ImZeroKeyScript, null, null, 0);
            }

            using (var rig = ImRigCreate(yengine, withModule: false))
            {
                ImSection(sb, rig, "no-module", ImSendScript, null, ImRecipient, 0);
            }
        }
        finally
        {
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }

        return sb.ToString();
    }

    /// <summary>
    /// One section: the scene's own values, the rez into the section's part, the
    /// pump to the sleep the call's first statement leaves, a fixed window after
    /// it so a send that lands late is still counted, the wake and the run state,
    /// the says (the body shouts on no path), and every field of the one message
    /// the section is expected to send. The run fails loudly unless the section
    /// is what the plan says it is, so a send where a refusal belongs — or the
    /// reverse — stops the recording.
    /// </summary>
    /// <param name="recipient">The key the script names, or null when it names none.</param>
    /// <param name="expectedSent">
    /// The text the body must hand the module: the script's own for a plain send,
    /// the cut's output for the three cut sections, and null on a section that
    /// sends nothing.
    /// </param>
    /// <param name="expectedSends">The sends the section must make: 1 or 0.</param>
    private static void ImSection(
        StringBuilder sb,
        ImRig rig,
        string name,
        string script,
        string? expectedSent,
        UUID? recipient,
        int expectedSends)
    {
        // The rig's one module carries every section's sends, so the section
        // counts its own: the index it starts at and the delta it ends at. The
        // first run of this set recorded the running total and failed on the
        // second section with two messages where one belongs.
        int sentBefore = rig.Transfer?.Sent.Count ?? 0;
        int resultsBefore = rig.Transfer?.ResultCalls ?? 0;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        // The handler ends in the IM's ScriptSleep, so it is suspended and its
        // Completed never fires: the pump waits on the run state.
        Require(
            tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap),
            "llInstantMessage never slept in the " + name + " section: " + h.Diagnose(item));
        // A fixed window after it, so a send that the engine's async lane lands
        // late is still counted.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = ImSleepRead(h, item);
        Require(state == "Sleeping", "the " + name + " section left the script " + state + ", not Sleeping");
        Require(wake == "2000", "the " + name + " section left wake " + wake + ", not 2000");
        Require(h.SaidOn.Count == 0, "the " + name + " section said " + h.SaidOn.Count + " lines, and the body shouts on none");

        int sentAfter = rig.Transfer?.Sent.Count ?? 0;
        int sends = sentAfter - sentBefore;
        Require(
            sends == expectedSends,
            $"the {name} section sent {sends} messages, not {expectedSends}");
        if (rig.Transfer is not null)
        {
            int results = rig.Transfer.ResultCalls - resultsBefore;
            Require(
                results == expectedSends,
                $"the {name} section's callback ran {results} times, not {expectedSends}");
            Require(!rig.Transfer.RootOnly, "the " + name + " section passed ToRootOnly");
        }

        Line(sb, "section " + name);
        Line(sb, ImSceneLine(rig));
        Line(sb, "transfer-module " + (rig.Transfer is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sends " + sends.ToString(CultureInfo.InvariantCulture));
        if (sends == 1)
        {
            Require(recipient is not null, $"the {name} section sent without naming a recipient");
            Require(expectedSent is not null, $"the {name} section sends and names no expected text");
            // The text the body handed the module, which on the three cut sections
            // is the cut's output and not the script's own text. Requiring it here
            // is what says the engine read the source's characters as characters:
            // a source read as the bytes beside them would cut to a different text
            // and stop the recording.
            string sent = rig.Transfer!.Sent[sentBefore].message ?? string.Empty;
            Require(
                sent == expectedSent,
                $"the {name} section's message is {sent.Length} characters, {Encoding.UTF8.GetByteCount(sent)} bytes, "
                    + $"and not the {expectedSent!.Length} characters, {Encoding.UTF8.GetByteCount(expectedSent)} bytes the cut leaves");
            ImMessageLines(sb, rig, name, recipient!.Value, sentBefore);
        }
        else
        {
            Require(
                expectedSent is null,
                $"the {name} section sends nothing and names a message text");
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// The scene's own values one section ran against, read from the run rather
    /// than written down: the part, its owner, the region, the region's name,
    /// the estate's parent id and the part's position. The region id and the
    /// estate id are what the body copies into the message, so a recording that
    /// carried a constant would not say whether the body read the scene.
    /// </summary>
    private static string ImSceneLine(ImRig rig)
    {
        Scene scene = rig.Harness.Scene;
        return "scene prim " + ImPrim
             + " owner " + ImOwner
             + " region " + scene.RegionInfo.RegionID
             + " region-name " + Hex(Encoding.UTF8.GetBytes(scene.RegionInfo.RegionName ?? string.Empty))
             + " estate " + scene.RegionInfo.EstateSettings.ParentEstateID.ToString(CultureInfo.InvariantCulture)
             + " position " + V(rig.Part.AbsolutePosition);
    }

    /// <summary>
    /// One sent message, every field the body sets, each Required against the
    /// scene's own value before it is recorded.
    /// </summary>
    /// <param name="index">
    /// The section's own send in the rig's module, which carries every section's:
    /// the count the section started at.
    /// </param>
    private static void ImMessageLines(
        StringBuilder sb,
        ImRig rig,
        string name,
        UUID recipient,
        int index)
    {
        GridInstantMessage im = rig.Transfer!.Sent[index];
        Scene scene = rig.Harness.Scene;
        Vector3 at = rig.Part.AbsolutePosition;

        Require(im.dialog == (byte)InstantMessageDialog.MessageFromObject,
            $"the {name} section's dialog is {im.dialog}, not MessageFromObject");
        Require(im.offline == 1, $"the {name} section's offline is {im.offline}, not 1");
        Require(!im.fromGroup, $"the {name} section's fromGroup is set");
        // The wire's fields are `Guid`s and the rig's ids are OpenMetaverse
        // `UUID`s; the pin converts one to the other the same way
        // (`MessageTransferModule.cs` 143, `new UUID(im.toAgentID)`).
        Require(new UUID(im.fromAgentID) == ImOwner, $"the {name} section's fromAgentID is {im.fromAgentID}, not the owner");
        Require(im.fromAgentName == ImPrimName, $"the {name} section's fromAgentName is {im.fromAgentName}");
        Require(new UUID(im.imSessionID) == ImPrim, $"the {name} section's imSessionID is {im.imSessionID}, not the prim");
        Require(new UUID(im.toAgentID) == recipient, $"the {name} section's toAgentID is {im.toAgentID}");
        Require(SamePosition(im.Position, at), $"the {name} section's Position is {im.Position}, not the prim's");
        Require(im.ParentEstateID == scene.RegionInfo.EstateSettings.ParentEstateID,
            $"the {name} section's ParentEstateID is {im.ParentEstateID}, not the estate's");
        Require(new UUID(im.RegionID) == scene.RegionInfo.RegionID,
            $"the {name} section's RegionID is {im.RegionID}, not the region's");
        long unixNow = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        Require(im.timestamp != 0 && Math.Abs((long)im.timestamp - unixNow) <= 5,
            $"the {name} section's timestamp is {im.timestamp}, not the capture's unix seconds ({unixNow})");
        // The bucket is the body's own string, through the pin's conversion:
        // requiring it against Util.StringToBytes256 of the same text is what
        // says the body built that text and not another.
        string bucketText = scene.RegionInfo.RegionName
            + "/" + ((int)at.X).ToString(CultureInfo.InvariantCulture)
            + "/" + ((int)at.Y).ToString(CultureInfo.InvariantCulture)
            + "/" + ((int)at.Z).ToString(CultureInfo.InvariantCulture);
        Require(im.binaryBucket is not null && im.binaryBucket.SequenceEqual(Util.StringToBytes256(bucketText)),
            $"the {name} section's bucket is not StringToBytes256 of \"{bucketText}\"");

        Line(sb, "im from-agent " + im.fromAgentID);
        Line(sb, "im from-name " + Hex(Encoding.UTF8.GetBytes(im.fromAgentName ?? string.Empty)));
        Line(sb, "im to-agent " + im.toAgentID);
        Line(sb, "im session " + im.imSessionID);
        Line(sb, "im dialog " + im.dialog.ToString(CultureInfo.InvariantCulture));
        Line(sb, "im from-group " + (im.fromGroup ? "true" : "false"));
        Line(sb, "im offline " + im.offline.ToString(CultureInfo.InvariantCulture));
        ImMessageText(sb, im.message ?? string.Empty);
        Line(sb, "im position " + V(im.Position));
        Line(sb, "im bucket " + Hex(im.binaryBucket ?? Array.Empty<byte>()));
        Line(sb, "im parent-estate " + im.ParentEstateID.ToString(CultureInfo.InvariantCulture));
        Line(sb, "im region " + im.RegionID);
        Line(sb, "im timestamp-set " + (im.timestamp != 0 ? "true" : "false"));
    }

    /// <summary>
    /// The message's text: whole in hex under the limit, and as a byte count and
    /// a SHA-256 above it, so a kilobyte of 'a' does not become a kilobyte of hex
    /// on the record while the comparison stays exact. The empty message takes
    /// the count form as well — a hex line would carry no text to read — so every
    /// short line in the recording is a text and every long one a count.
    /// </summary>
    private static void ImMessageText(StringBuilder sb, string message)
    {
        byte[] bytes = Encoding.UTF8.GetBytes(message);
        if (bytes.Length > 0 && bytes.Length <= ImMessageHexLimit)
        {
            Line(sb, "im message " + Hex(bytes));
            return;
        }
        Line(sb, "im message-bytes " + bytes.Length.ToString(CultureInfo.InvariantCulture));
        Line(sb, "im message-sha " + Hex(SHA256.HashData(bytes)));
    }

    /// <summary>
    /// The script's wake and run state, as the sleeps recording reads them: the
    /// wake is NextWakeup over the frozen clock, never a raw value, and "none"
    /// is the state that is not Sleeping.
    /// </summary>
    private static (string Wake, string State) ImSleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item)!;
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture), state);
    }
}