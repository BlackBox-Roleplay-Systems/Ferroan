// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// whisper-say-shout.txt: P4.F3.1's recording (Q364). One Phlox engine, one
// scene, eight sections, and every one of them reads the pin's own chat path
// rather than a stub: the script's llWhisper / llSay / llShout call
// HostSimChat (LSLSystemAPI.cs 1539-1561 at Pin10), which calls
// Scene.SimChat with the part's position, name and uuid and fromAgent false
// (670-683), and the scene's own EventManager raises OnChatFromWorld, which
// the chat module answers for the viewers (ChatModule.cs 189-195, 198-330,
// 418-459) and the script engine's listen manager answers for the scripts
// (PhloxListenManager.cs 485-560).
//
// How the file reads, one keyword per line:
//
//   pin <sha>            the revision this run was recorded at.
//   engine <name>        the engine the scripts ran on.
//   caps per-script <n> per-region <n> rate <n>
//                        the listen caps the engine enforces, read back from
//                        it, as listens.txt does.
//   ranges whisper <n> say <n> shout <n>
//                        the three chat ranges the engine enforces, read back
//                        from its own fields (m_WhisperDistance and its
//                        siblings) rather than taken from the ini.
//   debug <n>            DEBUG_CHANNEL, the constant ChatModule.cs 44 carries.
//   owner <uuid>         the speaking prims' owner, the uuid the pin's
//                        owner-only debug rule keeps (ChatModule.cs 289-291)
//                        and the seat named `own` below stands as.
//   seat <name> <uuid> at <x> <y> <z>
//                        a viewer presence seated for the whole run, in the
//                        order the sections reach them.
//   section <name>       one run below; the keywords that follow belong to it.
//   speaker <name> <uuid> at <x> <y> <z>
//                        the speaking prim this section rezzes and drives.
//   listener <name> <uuid> at <x> <y> <z>
//                        a prim whose script holds one llListen on the
//                        section's channel.
//   line <kind> <channel> at <x> <y> <z> name <hex> from <uuid> owner <uuid>
//                        message <hex>
//                        one chat line as Scene.SimChat raised it, recorded by
//                        a hook subscribed before the chat module's, so
//                        <kind> is the type the script SPOKE
//                        (whisper/say/shout) and not the DebugChannel the
//                        module rewrites it to (ChatModule.cs 212). <name> is
//                        the part's name, <from> its uuid, <owner> the owner
//                        its group carries, <message> the text after the pin's
//                        CapChatBytes cut (1570-1581).
//   viewer <seat> type <t> source <s> audible <a> from <uuid> owner <uuid> at
//                        <x> <y> <z> name <hex> message <hex>
//                        one SendChatMessage call the pin's ChatModule made to
//                        that seat, with the arguments as passed
//                        (ChatModule.cs 456-458). A seat with no line in a
//                        section got nothing there, which is the channel and
//                        the range evidence.
//   packet <seat> <hex>  the datagram the pin's LLClientView.SendChatMessage
//                        puts on the wire for that seat's call beside it, in
//                        the order the calls were made, read back off a
//                        loopback socket exactly as default.txt's are. Every
//                        viewer call has one, so a seat's packets are its whole
//                        delivery.
//   heard <listener> <channel> <hex name> <hex key> <hex message>
//                        one listen event the listener's script was posted,
//                        its arguments as the pin delivered them.
//   cut <label> in <bytes> <sha> out <bytes> <sha>
//                        the CapChatBytes case: the input's length and digest
//                        and the text the pin's cut left, by length and
//                        digest. The long inputs are not carried as text; the
//                        row's compare builds the same literal and proves it
//                        with the input digest.
//   queue <n>            the two listeners' pending-event counts at the end.
//
// The eight sections and what each one tells apart:
//
//   whisper, say, shout  one type per section, each with its three boundary
//                        seats nine, ten and eleven metres, nineteen, twenty
//                        and twenty-one, and ninety-nine, one hundred and one
//                        hundred and one out. A wrong range, a swapped type or
//                        a filter that let the seat exactly at the range
//                        through each shows up as a line this file does not
//                        carry: the seat at the range IS served, the pin's
//                        strict `<` in TrySendChatMessage (ChatModule.cs 449)
//                        leaving it in, and the seat one metre past it is not.
//   debug                all three types on DEBUG_CHANNEL, to the owner's seat
//                        and to a bystander's, both past a hundred metres out
//                        and so past even the shout's cap. The type the viewer
//                        is told is 6 for all three (the rewrite), the
//                        bystander is told nothing, and no range applies.
//   channel              all three types on channel 7, where no viewer packet
//                        exists at all (ChatModule.cs 192 returns before the
//                        delivery) and the two listener prims are the only
//                        audience. The nine-metre listener hears all three;
//                        the ten-metre one hears the say and the shout and not
//                        the whisper, the exact range being outside it for a
//                        script (PhloxListenManager.cs 557's `>=`).
//   units                what the pin's UTF-8 encoder writes for a string the
//                        engine does not hold the same way: U+1F600 spoken as a
//                        literal and sliced back out with the pin's own
//                        llGetSubString range rule. All three types, all on
//                        channel 0, from a speaker whose one seat stands five
//                        metres out — so the chat lines, the viewer calls and
//                        the datagrams all carry the same bytes, and a side
//                        that passed the engine's three-byte form of a unit
//                        through would send eighteen bytes for the pair where
//                        the pin sends four.
//   lone                 each unpaired half on its own, and one between two
//                        ASCII bytes, which the pin's encoder writes as
//                        U+FFFD's three bytes and the engine's three-byte form
//                        would expand to nine without the conversion. No seat
//                        hears them: the pin's own packet walk truncates a
//                        message at an unpaired unit, which `WssLoneAt`'s
//                        comment records, so this section's evidence is the chat
//                        line's bytes alone.
//   cut                  the 1024-byte cap on the six texts that decide it:
//                        exactly 1024 bytes (kept whole), 1025 (cut to 1024),
//                        a two-byte character straddling the cut (dropped
//                        whole, not split), the empty message (delivered), and
//                        the same two boundaries with a supplementary
//                        character — 256 emoji exactly at the cap and 1021
//                        bytes of ASCII plus one emoji past it. The last two
//                        are the unit conversion's: the cap counts the bytes the
//                        pin's encoder writes, so a side that cut the engine's
//                        form would drop a different number of characters.
//                        The speaker stands 200 m out so no seat is in range
//                        and the section carries no viewer line.
//
// Three of the set's scripts are persisted beside the recording —
// `whisper-say-shout-units.lsl`, `whisper-say-shout-lone.lsl` and
// `whisper-say-shout-cut.lsl`, the source the pin compiled for the units, lone
// and cut sections — so the replay in crates/ferroan-client/src/chat.rs runs
// that text through Ferroan's own binding and compares what the sink and the
// outbox answer against the lines and digests below. The hash set's inputs are
// the same shape (Q590).
//
// Every identifier in this file carries the set's own prefix: the oracle's
// sets are all one partial class, and docs/found/Q364.md records the CS0102
// two sets made by sharing an identifier name.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class WhisperSayShoutSet : RecordingSet
    {
        public override string Name => "whisper-say-shout";

        public override string Record(string revision, bool yengine) => RunWhisperSayShout(revision, yengine);

        // The three scripts the pin ran, persisted beside the recording so the
        // replay in crates/ferroan-client/src/chat.rs runs the very text the
        // engine compiled (the hash set's shape, Q590). The units and lone ones
        // are the paired and unpaired UTF-16 unit cases end to end through
        // Ferroan's own binding; the cut one carries the 1024-byte cases the far
        // speaker raises.
        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("whisper-say-shout-units.lsl", WssUnitsScript()),
                ("whisper-say-shout-lone.lsl", WssLoneScript()),
                ("whisper-say-shout-cut.lsl", WssCutScript()),
            };
    }

    // ── The set's own ids, names and seats ───────────────────────────────────

    // The speaking prims, one per section. Five of the eight stand at the same
    // point, so those sections' distances are measured from one place; the cut,
    // units and lone speakers each stand clear of every seat in the run.
    private static readonly UUID WssWhisperId = new("00000000-0000-0000-0000-00000000a101");
    private static readonly UUID WssSayId = new("00000000-0000-0000-0000-00000000a102");
    private static readonly UUID WssShoutId = new("00000000-0000-0000-0000-00000000a103");
    private static readonly UUID WssDebugId = new("00000000-0000-0000-0000-00000000a104");
    private static readonly UUID WssChannelId = new("00000000-0000-0000-0000-00000000a105");
    private static readonly UUID WssCutId = new("00000000-0000-0000-0000-00000000a106");

    private const string WssWhisperName = "WssWhisper";
    private const string WssSayName = "WssSay";
    private const string WssShoutName = "WssShout";
    private const string WssDebugName = "WssDebug";
    private const string WssChannelName = "WssChannel";
    private const string WssCutName = "WssCut";
    private const string WssUnitsName = "WssUnits";
    private const string WssLoneName = "WssLone";

    private static readonly Vector3 WssSpeakerAt = new(12.5f, 40f, 23f);

    // The cut section's speaker, far enough from every seat that not even the
    // shout's 100 m cap reaches one, so the section carries no viewer line.
    private static readonly Vector3 WssCutAt = new(200f, 200f, 23f);

    // The units section's speaker, and the one seat five metres from it. Both
    // stand away from every other seat in the run — the nearest is over a
    // hundred and eighty metres off, past even the shout's cap — so the
    // section's only audience is the seat named `u05`, and its four viewer
    // calls and packets are the whole delivery evidence for the pair cases.
    // The scene takes a prim's absolute position only inside the region, so
    // this stays well within it the way the cut section's 200, 200 does.
    private static readonly UUID WssUnitsId = new("00000000-0000-0000-0000-00000000a109");
    private static readonly Vector3 WssUnitsAt = new(200f, 20f, 23f);
    private static readonly Vector3 WssUnitSeatAt = new(205f, 20f, 23f);

    // The lone-half section's speaker, and the reason that section has no seat.
    // A message holding an unpaired UTF-16 unit reaches the pin's viewer packet
    // empty rather than converted: `LLClientView.SendChatMessage` writes
    // `Util.StringToBytes1024(message)` into the field and, when that walk
    // returns nothing, writes the field's two zero bytes and no payload
    // (LLClientView.cs 1137-1143). The datagram the pre-split run captured for a
    // lone high half is exactly that empty field, and `a` + the half + `b`
    // arrives as `a` and its terminator (length 2), where Ferroan's compare
    // reported the replacement character's three bytes and all five content
    // bytes. The walk behind it is libopenmetaverse's and not the pin's — the
    // source Ferroan's own `string_to_bytes_no_term` port cites
    // (UtilsConversions.cs at a3596616) — so the rule is not readable at the pin
    // and reproducing it is another row's work; docs/found/Q364.md records the
    // measurement and why Ferroan's lossy read cannot yield it at that point.
    // These four cases therefore stand where no seat can hear them and their
    // evidence is the chat line's bytes alone.
    private static readonly UUID WssLoneId = new("00000000-0000-0000-0000-00000000a10a");
    private static readonly Vector3 WssLoneAt = new(180f, 220f, 23f);

    // The listener prims: one inside the whisper range and one exactly at it.
    private static readonly UUID WssNearListenerId = new("00000000-0000-0000-0000-00000000a107");
    private static readonly UUID WssEdgeListenerId = new("00000000-0000-0000-0000-00000000a108");
    private const string WssNearListenerName = "WssNear";
    private const string WssEdgeListenerName = "WssEdge";
    private static readonly Vector3 WssNearAt = new(12.5f, 49f, 23f);
    private static readonly Vector3 WssEdgeAt = new(12.5f, 50f, 23f);

    // DEBUG_CHANNEL, ChatModule.cs 44's own copy of it.
    private const int WssDebugChannel = 2147483647;

    // The channel the listen section speaks on: not 0 and not DEBUG_CHANNEL,
    // so the chat module returns before it delivers to any viewer.
    private const int WssListenChannel = 7;

    /// <summary>One seat: the name the file carries, the presence's uuid and where it stands.</summary>
    private sealed record WssSeat(string Name, UUID Id, Vector3 At);

    // The three range sections' seats, three metres apart across their own
    // type's boundary.
    private static readonly WssSeat[] WssWhisperSeats =
    {
        new("w09", new("00000000-0000-0000-0000-00000000a201"), new(12.5f, 49f, 23f)),
        new("w10", new("00000000-0000-0000-0000-00000000a202"), new(12.5f, 50f, 23f)),
        new("w11", new("00000000-0000-0000-0000-00000000a203"), new(12.5f, 51f, 23f)),
    };

    private static readonly WssSeat[] WssSaySeats =
    {
        new("s19", new("00000000-0000-0000-0000-00000000a204"), new(12.5f, 59f, 23f)),
        new("s20", new("00000000-0000-0000-0000-00000000a205"), new(12.5f, 60f, 23f)),
        new("s21", new("00000000-0000-0000-0000-00000000a206"), new(12.5f, 61f, 23f)),
    };

    private static readonly WssSeat[] WssShoutSeats =
    {
        new("h099", new("00000000-0000-0000-0000-00000000a207"), new(12.5f, 139f, 23f)),
        new("h100", new("00000000-0000-0000-0000-00000000a208"), new(12.5f, 140f, 23f)),
        new("h101", new("00000000-0000-0000-0000-00000000a209"), new(12.5f, 141f, 23f)),
    };

    // The debug section's two seats, both past even the shout's cap, and one of
    // them the speaking prims' owner.
    private static readonly WssSeat WssDebugOwner = new("own", Owner, new(23.5f, 141f, 23f));

    private static readonly WssSeat WssDebugBystander =
        new("bye", new("00000000-0000-0000-0000-00000000a20a"), new(24.5f, 141f, 23f));

    // The units section's seat: five metres from its speaker, so inside the
    // whisper's ten, the say's twenty and the shout's hundred, and over a
    // hundred and eighty metres from every other speaker the run drives.
    private static readonly WssSeat WssUnitSeat =
        new("u05", new("00000000-0000-0000-0000-00000000a20b"), WssUnitSeatAt);

    /// <summary>One chat line as the scene raised it, with the type the script spoke.</summary>
    private sealed record WssLine(
        string Kind, int Channel, Vector3 At, string From, UUID Sender, UUID Owner, string Message);

    /// <summary>The cut cases' texts, each with the label the file carries.</summary>
    private static readonly (string Label, string Text)[] WssCuts =
    {
        // Exactly the cap: kept whole.
        ("exact", new string('a', 1024)),
        // One byte past it: cut to the cap.
        ("over", new string('b', 1025)),
        // A two-byte character the cut would split: dropped whole, not split.
        ("split", new string('c', 1023) + WssSplitChar),
        // The empty message: delivered, as Halcyon's and YEngine's WorldComm
        // deliver it (PhloxListenManager.cs 489-490).
        ("empty", string.Empty),
        // The same two boundaries with a supplementary character, which is the
        // case the UTF-16 unit conversion decides. 256 emoji are exactly the
        // cap's 1024 bytes and stay whole; 1021 bytes of ASCII plus one emoji
        // is 1025, so the pin drops the four-byte character whole rather than
        // split it. Both counts are the pin's own encoder's
        // (Encoding.UTF8.GetBytes, 1577): a side that cut the engine's
        // three-byte form of each unit instead would cut a different number of
        // characters, and the two digests below would not be the pin's.
        ("emoji-exact", WssRepeat(WssEmoji, 256)),
        ("emoji-split", new string('a', 1021) + WssEmoji),
    };

    /// <summary>U+00E9, two bytes in UTF-8, the split character InstantMessage.cs uses too.</summary>
    private const char WssSplitChar = 'é';

    /// <summary>
    /// U+1F600 and its two halves, written as the pair's escapes so this source
    /// file's own code page cannot change the text (the hash set's literals are
    /// written the same way, Q590). The pair is one .NET string and the pin's
    /// encoder writes its four UTF-8 bytes; each half on its own is what the
    /// engine hands over as its three-byte UTF-8-style encoding, and the pin's
    /// encoder writes each as U+FFFD's three bytes.
    /// </summary>
    private const string WssEmoji = "😀";
    private const string WssEmojiHigh = "\uD83D";
    private const string WssEmojiLow = "\uDE00";

    /// <summary>The pin's own `llGetSubString` range rule (15588-15601) over
    /// UTF-16 units: the high half, the low half, and the pair both halves
    /// make, which is the control that keeps a joined pair intact.</summary>
    private static readonly string WssHighExpr = "llGetSubString(\"" + WssEmoji + "\", 0, 0)";
    private static readonly string WssLowExpr = "llGetSubString(\"" + WssEmoji + "\", 1, 1)";
    private static readonly string WssPairExpr = "llGetSubString(\"" + WssEmoji + "\", 0, 1)";

    /// <summary>
    /// One unit case: the chat call the speaker makes, the type it must raise and
    /// the .NET text the pin's encoder must write for it. The expected text is
    /// what the engine's own chat line is checked against below, so the bytes
    /// the file carries are the pin's and not this tool's arithmetic.
    /// </summary>
    private readonly record struct WssUnit(string Call, string Kind, string Expected);

    /// <summary>
    /// The units section's four cases: a supplementary character and the pair its
    /// own literal slices back out, on all three types. These reach the one seat
    /// in range, so the section carries the viewer calls and the datagrams that
    /// prove the converted text on the wire as well as in the chat line.
    /// </summary>
    private static readonly WssUnit[] WssUnitsCases =
    {
        // A supplementary character as the literal itself: the pair is one .NET
        // string and the encoder writes its four bytes, on all three types.
        new("llWhisper(0, \"" + WssEmoji + "\");", "whisper", WssEmoji),
        new("llSay(0, \"" + WssEmoji + "\");", "say", WssEmoji),
        new("llShout(0, \"" + WssEmoji + "\");", "shout", WssEmoji),
        // The same pair sliced back out with the pin's own range rule: the
        // control that separates a lone-half divergence from a pipeline error.
        new("llWhisper(0, " + WssPairExpr + ");", "whisper", WssEmoji),
    };

    /// <summary>
    /// The lone-half section's four cases: each unpaired unit on its own and one
    /// between two ASCII bytes, which the pin's encoder writes as U+FFFD's three
    /// bytes and which the engine's three-byte form would expand to three
    /// U+FFFDs without the conversion. No seat hears them — see
    /// <see cref="WssLoneAt"/>'s comment for the packet truncation that keeps
    /// them there.
    /// </summary>
    private static readonly WssUnit[] WssLoneCases =
    {
        new("llWhisper(0, " + WssHighExpr + ");", "whisper", WssEmojiHigh),
        new("llSay(0, " + WssHighExpr + ");", "say", WssEmojiHigh),
        new("llShout(0, " + WssLowExpr + ");", "shout", WssEmojiLow),
        // A lone half mid-string, so the conversion is pinned beside ASCII on
        // both sides and not only at the ends.
        new("llWhisper(0, \"a\" + " + WssHighExpr + " + \"b\");", "whisper", "a" + WssEmojiHigh + "b"),
    };

    /// <summary>`times` copies of `text` joined, for the over-cap literals.</summary>
    private static string WssRepeat(string text, int times)
        => string.Concat(Enumerable.Repeat(text, times));

    private static string RunWhisperSayShout(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                ShippedListenCaps(cfg);
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);

        // Subscribed before the chat module, so the hook sees the type the
        // script spoke: ChatModule rewrites object chat on DEBUG_CHANNEL to
        // DebugChannel in place (212), and SetupSceneModules below subscribes
        // the module.
        var lines = new List<WssLine>();
        h.Scene.EventManager.OnChatFromWorld += (sender, chat) =>
        {
            lock (lines)
            {
                lines.Add(new WssLine(
                    WssKind(chat.Type), chat.Channel, chat.Position, chat.From ?? string.Empty,
                    chat.SenderUUID, WssSenderOwner(chat.SenderObject), chat.Message ?? string.Empty));
            }
        };
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var listen = h.Engine.ListenManager;
        RequireShippedCaps(listen);

        // Every seat, seated once for the whole run: a section with no viewer
        // line below it is a section the pin told nobody.
        var seats = new List<WssRig>();
        foreach (WssSeat seat in WssWhisperSeats.Concat(WssSaySeats).Concat(WssShoutSeats)
                     .Append(WssDebugOwner).Append(WssDebugBystander).Append(WssUnitSeat))
        {
            seats.Add(WssRig.Of(h, seat));
        }

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "caps per-script " + listen.MaxListensPerScript + " per-region " + listen.MaxListensPerRegion + " rate " + listen.MaxListenEventsPerSecond);
        Line(sb, "ranges whisper " + Distance(h.Engine, "m_WhisperDistance")
             + " say " + Distance(h.Engine, "m_SayDistance")
             + " shout " + Distance(h.Engine, "m_ShoutDistance"));
        Line(sb, "debug " + WssDebugChannel);
        Line(sb, "owner " + Owner);
        foreach (WssRig rig in seats)
            Line(sb, "seat " + rig.Seat.Name + " " + rig.Seat.Id + " at " + V(rig.Seat.At));

        // ── The three range sections, one type each ──────────────────────────
        WssRange(h, sb, lines, seats, "whisper", WssWhisperName, WssWhisperId, WssSpeakerAt,
            WssWhisperSeats, ChatTypeEnum.Whisper, "wss whisper line");
        WssRange(h, sb, lines, seats, "say", WssSayName, WssSayId, WssSpeakerAt,
            WssSaySeats, ChatTypeEnum.Say, "wss say line");
        WssRange(h, sb, lines, seats, "shout", WssShoutName, WssShoutId, WssSpeakerAt,
            WssShoutSeats, ChatTypeEnum.Shout, "wss shout line");

        // ── DEBUG_CHANNEL: the owner's alone, at type 6, with no range ───────
        Line(sb, "section debug");
        Line(sb, "speaker " + WssDebugName + " " + WssDebugId + " at " + V(WssSpeakerAt));
        int debugMark = WssCount(lines);
        int[] debugSeen = WssSeenMark(seats);
        int debugTotal = WssCountSeen(seats);
        UUID debugItem = WssSpeak(h, WssDebugName, WssDebugId, WssSpeakerAt, WssDebugScript());
        WssAppendLines(sb, lines, debugMark, WssDebugId, 3);
        WssAppendViewers(sb, seats, debugSeen);
        WssAppendPackets(sb, seats, debugSeen);
        Require(WssCountSeen(seats) - debugTotal == 3,
            "the debug section made " + (WssCountSeen(seats) - debugTotal) + " viewer calls, not the owner's three");

        // ── Channel 7: no viewer at all, and the two listeners ───────────────
        Line(sb, "section channel");
        Line(sb, "speaker " + WssChannelName + " " + WssChannelId + " at " + V(WssSpeakerAt));
        SceneObjectPart nearPart = AddPrim(h, WssNearListenerName, WssNearListenerId, WssNearAt);
        SceneObjectPart edgePart = AddPrim(h, WssEdgeListenerName, WssEdgeListenerId, WssEdgeAt);
        UUID nearItem = h.RezScriptInto(nearPart, WssListenScript());
        UUID edgeItem = h.RezScriptInto(edgePart, WssListenScript());
        var nearTap = new EventTap(h, nearItem);
        var edgeTap = new EventTap(h, edgeItem);
        Require(WssRegister(h, nearTap, nearItem), "the near listener did not register its listen");
        Require(WssRegister(h, edgeTap, edgeItem), "the edge listener did not register its listen");
        Require(listen.ListenCount == 2, "the scene holds " + listen.ListenCount + " listens, not 2");
        Line(sb, "listener " + WssNearListenerName + " " + WssNearListenerId + " at " + V(nearPart.AbsolutePosition));
        Line(sb, "listener " + WssEdgeListenerName + " " + WssEdgeListenerId + " at " + V(edgePart.AbsolutePosition));

        int channelMark = WssCount(lines);
        int channelTotal = WssCountSeen(seats);
        UUID channelItem = WssSpeak(h, WssChannelName, WssChannelId, WssSpeakerAt, WssChannelScript());
        Require(WssPumpListen(nearTap, 3), "the near listener heard " + WssSeen(nearTap) + " listens, not 3");
        Require(WssPumpListen(edgeTap, 2), "the edge listener heard " + WssSeen(edgeTap) + " listens, not 2");
        WssAppendLines(sb, lines, channelMark, WssChannelId, 3);
        Require(WssCountSeen(seats) == channelTotal,
            "channel " + WssListenChannel + " reached " + (WssCountSeen(seats) - channelTotal)
            + " viewers, and the pin's chat module returns before it delivers");
        WssAppendHeard(sb, WssNearListenerName, nearTap);
        WssAppendHeard(sb, WssEdgeListenerName, edgeTap);

        // ── The UTF-16 units: the pin's encoder, not the engine's ────────────
        // A supplementary character is what the engine hands over as two
        // three-byte UTF-8-style encodings side by side and the pin's encoder
        // writes as four bytes; a lone half is the three-byte encoding the pin
        // writes as U+FFFD's three. The pair cases reach the one seat five
        // metres out, so that section carries the viewer calls and the
        // datagrams as well as the chat lines; the lone-half cases stand where
        // no seat can hear them, for the packet truncation `WssLoneAt`'s
        // comment records.
        UUID unitsItem = WssUnitSection(
            h, sb, lines, seats, "units", WssUnitsName, WssUnitsId, WssUnitsAt,
            WssUnitsCases, true);
        UUID loneItem = WssUnitSection(
            h, sb, lines, seats, "lone", WssLoneName, WssLoneId, WssLoneAt,
            WssLoneCases, false);

        // ── The cut: six texts, and the digest of each side of every one ─────
        Line(sb, "section cut");
        Line(sb, "speaker " + WssCutName + " " + WssCutId + " at " + V(WssCutAt));
        int cutMark = WssCount(lines);
        int cutTotal = WssCountSeen(seats);
        UUID cutItem = WssSpeak(h, WssCutName, WssCutId, WssCutAt, WssCutScript());
        WssLine[] cutLines;
        lock (lines) cutLines = lines.Skip(cutMark).ToArray();
        Require(cutLines.Length == WssCuts.Length,
            "the cut section raised " + cutLines.Length + " chat lines, not " + WssCuts.Length);
        for (int i = 0; i < WssCuts.Length; i++)
        {
            (string Label, string Text) input = WssCuts[i];
            WssLine line = cutLines[i];
            Require(line.Kind == "whisper" && line.Channel == 0,
                "the " + input.Label + " cut line is a " + line.Kind + " on " + line.Channel);
            Require(line.Message == WssExpectedCut(input.Text),
                "the " + input.Label + " cut kept " + line.Message.Length
                + " characters, not the " + WssExpectedCut(input.Text).Length + " the pin's cut leaves");
            Line(sb, "cut " + input.Label
                 + " in " + Encoding.UTF8.GetByteCount(input.Text) + " " + WssSha(input.Text)
                 + " out " + Encoding.UTF8.GetByteCount(line.Message) + " " + WssSha(line.Message));
        }
        Require(WssCountSeen(seats) == cutTotal, "the cut section reached a viewer");

        Line(sb, "queue " + (nearTap.Queue().Count + edgeTap.Queue().Count));
        Require(WssWaiting(h, debugItem), "the debug speaker is " + h.RunStateOf(debugItem));
        Require(WssWaiting(h, channelItem), "the channel speaker is " + h.RunStateOf(channelItem));
        Require(WssWaiting(h, cutItem), "the cut speaker is " + h.RunStateOf(cutItem));
        Require(WssWaiting(h, unitsItem), "the units speaker is " + h.RunStateOf(unitsItem));
        Require(WssWaiting(h, loneItem), "the lone speaker is " + h.RunStateOf(loneItem));
        return sb.ToString();
    }

    /// <summary>One seated viewer and the SendChatMessage calls it took.</summary>
    private sealed class WssRig
    {
        public required WssSeat Seat { get; init; }
        public required List<ChatCall> Calls { get; init; }

        public static WssRig Of(SchedulerHarness h, WssSeat seat)
        {
            TestClient client = Viewer(h, seat.Id, seat.At);
            var calls = new List<ChatCall>();
            client.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) =>
            {
                lock (calls) calls.Add(new ChatCall(m, t, p, n, f, o, s, a));
            };
            return new WssRig { Seat = seat, Calls = calls };
        }
    }

    // ── The sections' bodies ─────────────────────────────────────────────────

    /// <summary>
    /// One type's range section: the speaker says its line on channel 0 and
    /// every seat's call and its datagram are recorded.
    /// </summary>
    private static void WssRange(
        SchedulerHarness h, StringBuilder sb, List<WssLine> lines, List<WssRig> seats,
        string sectionName, string primName, UUID primId, Vector3 at,
        WssSeat[] sectionSeats, ChatTypeEnum type, string message)
    {
        Line(sb, "section " + sectionName);
        Line(sb, "speaker " + primName + " " + primId + " at " + V(at));
        // Both marks are taken before the speaker runs: the chat the pin's
        // path raises is delivered inside the call, so everything this section
        // earns is already in the two lists when the script is Waiting.
        int mark = WssCount(lines);
        int[] seen = WssSeenMark(seats);
        UUID item = WssSpeak(h, primName, primId, at, WssRangeScript(type, message));
        WssAppendLines(sb, lines, mark, primId, 1);
        WssAppendViewers(sb, seats, seen);
        WssAppendPackets(sb, seats, seen);
    }

    /// <summary>The script one speaker runs: its section's calls and nothing else.</summary>
    private static string WssRangeScript(ChatTypeEnum type, string message)
    {
        string call = type switch
        {
            ChatTypeEnum.Whisper => "llWhisper",
            ChatTypeEnum.Say => "llSay",
            ChatTypeEnum.Shout => "llShout",
            _ => throw new InvalidOperationException("not a chat type this set speaks: " + type),
        };
        return WssLsl(call + "(0, \"" + message + "\");");
    }

    private static string WssDebugScript()
        => WssLsl(
            "llWhisper(" + WssDebugChannel + ", \"wss debug whisper\");\n"
            + "llSay(" + WssDebugChannel + ", \"wss debug say\");\n"
            + "llShout(" + WssDebugChannel + ", \"wss debug shout\");");

    private static string WssChannelScript()
        => WssLsl(
            "llWhisper(" + WssListenChannel + ", \"wss channel whisper\");\n"
            + "llSay(" + WssListenChannel + ", \"wss channel say\");\n"
            + "llShout(" + WssListenChannel + ", \"wss channel shout\");");

    private static string WssCutScript()
    {
        var sb = new StringBuilder();
        foreach ((string Label, string Text) cut in WssCuts)
        {
            // The literal is the text itself, so the source the pin compiled
            // carries exactly the bytes the digest below measures.
            sb.Append("llWhisper(0, \"").Append(WssEscapeLsl(cut.Text)).Append("\");\n");
        }
        return WssLsl(sb.ToString());
    }

    /// <summary>
    /// The units section's script: one call per case, in list order. The calls
    /// are written exactly as they are checked above, and the set persists this
    /// text as `whisper-say-shout-units.lsl`, so the replay in
    /// crates/ferroan-client/src/chat.rs runs the source the pin compiled and
    /// not a copy of it.
    /// </summary>
    private static string WssUnitsScript() => WssScriptOf(WssUnitsCases);

    private static string WssLoneScript() => WssScriptOf(WssLoneCases);

    /// <summary>One section's script: its cases' calls, in list order.</summary>
    private static string WssScriptOf(WssUnit[] cases)
    {
        var sb = new StringBuilder();
        foreach (WssUnit unit in cases)
        {
            sb.Append(unit.Call).Append('\n');
        }
        return WssLsl(sb.ToString());
    }

    /// <summary>
    /// One unit section: its speaker rez'd and driven, every chat line checked
    /// against the case the set declares, and the rows written. `audience` names
    /// the one seat the speaker stands next to: with it the section carries the
    /// viewer calls and their datagrams, and without it no seat may be reached —
    /// the lone-half cases' packets are truncated by the pin's own walk
    /// (`WssLoneAt`), so that section's evidence is the chat line alone.
    /// </summary>
    private static UUID WssUnitSection(
        SchedulerHarness h, StringBuilder sb, List<WssLine> lines, List<WssRig> seats,
        string sectionName, string primName, UUID primId, Vector3 at, WssUnit[] cases,
        bool audience)
    {
        Line(sb, "section " + sectionName);
        Line(sb, "speaker " + primName + " " + primId + " at " + V(at));
        // Both marks are taken before the speaker runs: the chat the pin's path
        // raises is delivered inside the call, so everything this section earns
        // is already in the two lists when the script is Waiting.
        int mark = WssCount(lines);
        int[] seen = WssSeenMark(seats);
        int total = WssCountSeen(seats);
        UUID item = WssSpeak(h, primName, primId, at, WssScriptOf(cases));
        WssLine[] sectionLines;
        lock (lines) sectionLines = lines.Skip(mark).Where(l => l.Sender == primId).ToArray();
        Require(sectionLines.Length == cases.Length,
            "the " + sectionName + " section raised " + sectionLines.Length
            + " chat lines, not " + cases.Length);
        for (int i = 0; i < cases.Length; i++)
        {
            WssUnit unit = cases[i];
            WssLine line = sectionLines[i];
            Require(line.Kind == unit.Kind && line.Channel == 0,
                sectionName + " case " + i + " (" + unit.Call + ") raised a " + line.Kind + " on "
                + line.Channel + ", not a " + unit.Kind + " on channel 0");
            Require(line.Message == unit.Expected,
                sectionName + " case " + i + " (" + unit.Call + ") kept "
                + Hex(Encoding.UTF8.GetBytes(line.Message)) + ", not the "
                + Hex(Encoding.UTF8.GetBytes(unit.Expected))
                + " the pin's encoder writes for it");
        }
        WssAppendLines(sb, lines, mark, primId, cases.Length);
        if (!audience)
        {
            Require(WssCountSeen(seats) == total,
                "the " + sectionName + " section reached a viewer, and an unpaired unit in its message is truncated by the pin's packet walk");
            return item;
        }
        WssAppendViewers(sb, seats, seen);
        WssAppendPackets(sb, seats, seen);
        Require(WssCountSeen(seats) - total == cases.Length,
            "the " + sectionName + " section made " + (WssCountSeen(seats) - total)
            + " viewer calls, not the one seat's " + cases.Length);
        return item;
    }

    private static string WssListenScript()
        => "default\n{\n"
           + "    state_entry()\n    {\n"
           + "        llListen(" + WssListenChannel + ", \"\", NULL_KEY, \"\");\n"
           + "    }\n"
           + "    listen(integer channel, string name, key id, string message)\n    {\n    }\n"
           + "}\n";

    private static string WssLsl(string body)
        => "// P4.F3.1's speaker: this section's calls, nothing else.\n"
           + "default\n{\n"
           + "    state_entry()\n    {\n"
           + "        " + body.Replace("\n", "\n        ").TrimEnd() + "\n"
           + "    }\n"
           + "}\n";

    /// <summary>LSL's own escapes, so a literal reaches the compiler as the text means it.</summary>
    private static string WssEscapeLsl(string text)
        => text.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\n", "\\n");

    // ── The recording's writers ──────────────────────────────────────────────

    private static void WssAppendLines(
        StringBuilder sb, List<WssLine> lines, int mark, UUID speaker, int expected)
    {
        WssLine[] section;
        lock (lines) section = lines.Skip(mark).Where(l => l.Sender == speaker).ToArray();
        Require(section.Length == expected,
            "the section raised " + section.Length + " chat lines from " + speaker + ", not " + expected);
        foreach (WssLine line in section)
        {
            Line(sb, "line " + line.Kind + " " + line.Channel
                 + " at " + V(line.At)
                 + " name " + Hex(Encoding.UTF8.GetBytes(line.From))
                 + " from " + line.Sender
                 + " owner " + line.Owner
                 + " message " + Hex(Encoding.UTF8.GetBytes(line.Message)));
        }
    }

    /// <summary>
    /// Every seat's own call count, taken before the section runs. The sum of
    /// the seats is not an index into any one of them, so a section that speaks
    /// after an earlier one would skip the wrong number of each seat's calls.
    /// </summary>
    private static int[] WssSeenMark(List<WssRig> seats)
    {
        var mark = new int[seats.Count];
        for (int i = 0; i < seats.Count; i++)
        {
            lock (seats[i].Calls) mark[i] = seats[i].Calls.Count;
        }
        return mark;
    }

    private static void WssAppendViewers(StringBuilder sb, List<WssRig> seats, int[] mark)
    {
        for (int i = 0; i < seats.Count; i++)
        {
            ChatCall[] section;
            lock (seats[i].Calls) section = seats[i].Calls.Skip(mark[i]).ToArray();
            foreach (ChatCall call in section)
                Line(sb, "viewer " + seats[i].Seat.Name + " " + call.Fields());
        }
    }

    /// <summary>
    /// Every call's datagram, so the row's compare can hold each seat's whole
    /// delivery against the pin's byte for byte rather than a chosen seat's.
    /// </summary>
    private static void WssAppendPackets(StringBuilder sb, List<WssRig> seats, int[] mark)
    {
        for (int i = 0; i < seats.Count; i++)
        {
            ChatCall[] section;
            lock (seats[i].Calls) section = seats[i].Calls.Skip(mark[i]).ToArray();
            foreach (ChatCall call in section)
                Line(sb, "packet " + seats[i].Seat.Name + " " + Hex(call.Datagram()));
        }
    }

    private static void WssAppendHeard(StringBuilder sb, string name, EventTap tap)
    {
        foreach (PostedEvent evt in tap.Seen())
        {
            if (evt.EventType != SupportedEventList.Events.LISTEN) continue;
            object[] args = evt.Args;
            if (args.Length != 4 || args[0] is not int channel || args[1] is not string speakerName
                || args[2] is not string speakerKey || args[3] is not string text)
                throw new InvalidOperationException("the listen event does not carry channel, name, key and message");
            Line(sb, "heard " + name + " " + channel
                 + " " + Hex(Encoding.UTF8.GetBytes(speakerName))
                 + " " + Hex(Encoding.UTF8.GetBytes(speakerKey))
                 + " " + Hex(Encoding.UTF8.GetBytes(text)));
        }
    }

    // ── The run's helpers ────────────────────────────────────────────────────

    /// <summary>Rez one speaker prim and drive it to Waiting, leaving its chat in the scene.</summary>
    private static UUID WssSpeak(SchedulerHarness h, string name, UUID id, Vector3 at, string script)
    {
        SceneObjectPart part = AddPrim(h, name, id, at);
        UUID item = h.RezScriptInto(part, script);
        if (!WssWaiting(h, item))
            throw new InvalidOperationException(name + " did not finish state_entry: " + h.Diagnose(item));
        return item;
    }

    private static bool WssWaiting(SchedulerHarness h, UUID item)
        => h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap);

    private static bool WssRegister(SchedulerHarness h, EventTap tap, UUID item)
        => tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                          && h.RunStateOf(item) == "Waiting", Cap);

    private static bool WssPumpListen(EventTap tap, int expected)
    {
        if (!tap.PumpUntil(() => WssSeen(tap) >= expected, Cap)) return false;
        // A fixed window, as Speak uses: a listen the filters refuse must stay refused.
        tap.PumpFor(TimeSpan.FromMilliseconds(250));
        return WssSeen(tap) == expected;
    }

    private static int WssSeen(EventTap tap)
        => tap.Seen().Count(e => e.EventType == SupportedEventList.Events.LISTEN);

    private static int WssCount(List<WssLine> lines)
    {
        lock (lines) return lines.Count;
    }

    private static int WssCountSeen(List<WssRig> seats)
    {
        int total = 0;
        foreach (WssRig rig in seats)
        {
            lock (rig.Calls) total += rig.Calls.Count;
        }
        return total;
    }

    /// <summary>The owner the part behind a chat line carries, or the zero uuid.</summary>
    private static UUID WssSenderOwner(object senderObject)
        => senderObject is SceneObjectPart part ? part.OwnerID : UUID.Zero;

    /// <summary>The pin's own name for a chat type, as the file's <c>line</c> carries it.</summary>
    private static string WssKind(ChatTypeEnum type) => type switch
    {
        ChatTypeEnum.Whisper => "whisper",
        ChatTypeEnum.Say => "say",
        ChatTypeEnum.Shout => "shout",
        _ => throw new InvalidOperationException("the scene raised a chat of type " + type),
    };

    /// <summary>
    /// The pin's <c>CapChatBytes</c> (LSLSystemAPI.cs 1570-1581): 1024 bytes of
    /// UTF-8, and a character the cut would split dropped whole. The run checks
    /// what the engine's own call left against it, so the digests the file
    /// carries are the pin's and not this tool's arithmetic alone.
    /// </summary>
    private static string WssExpectedCut(string text)
    {
        text ??= string.Empty;
        if (text.Length <= 1024 / 4) return text;
        byte[] utf8 = Encoding.UTF8.GetBytes(text);
        if (utf8.Length <= 1024) return text;
        int cut = 1024;
        while (cut > 0 && (utf8[cut] & 0xC0) == 0x80) cut--;
        return Encoding.UTF8.GetString(utf8, 0, cut);
    }

    private static string WssSha(string text)
        => Hex(SHA256.HashData(Encoding.UTF8.GetBytes(text)));
}