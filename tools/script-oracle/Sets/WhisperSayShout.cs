// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// whisper-say-shout.txt: P4.F3.1's recording (Q364). One Phlox engine, one
// scene, six sections, and every one of them reads the pin's own chat path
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
// The six sections and what each one tells apart:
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
//   cut                  the 1024-byte cap on the four texts that decide it:
//                        exactly 1024 bytes (kept whole), 1025 (cut to 1024),
//                        a two-byte character straddling the cut (dropped
//                        whole, not split) and the empty message (delivered).
//                        The speaker stands 200 m out so no seat is in range
//                        and the section carries no viewer line.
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
    }

    // ── The set's own ids, names and seats ───────────────────────────────────

    // The speaking prims, one per section. Five of the six stand at the same
    // point, so every section's distances are measured from one place.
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

    private static readonly Vector3 WssSpeakerAt = new(12.5f, 40f, 23f);

    // The cut section's speaker, far enough from every seat that not even the
    // shout's 100 m cap reaches one, so the section carries no viewer line.
    private static readonly Vector3 WssCutAt = new(200f, 200f, 23f);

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

    /// <summary>One chat line as the scene raised it, with the type the script spoke.</summary>
    private sealed record WssLine(
        string Kind, int Channel, Vector3 At, string From, UUID Sender, UUID Owner, string Message);

    /// <summary>The cut case's four texts, each with the label the file carries.</summary>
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
    };

    /// <summary>U+00E9, two bytes in UTF-8, the split character InstantMessage.cs uses too.</summary>
    private const char WssSplitChar = 'é';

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
                     .Append(WssDebugOwner).Append(WssDebugBystander))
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

        // ── The cut: four texts, and the digest of each side of every one ────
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