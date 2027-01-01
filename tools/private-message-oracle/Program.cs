// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q943 private message oracle. `generate` writes
// `fixtures/private-message/receipts.json`; `verify` rebuilds the same
// document and compares it byte for byte, so a pin move moves the fixture
// instead of passing quietly. The closing evidence for the row compares
// against this compiled pinned C#, never a Ferroan round trip.
//
// This file drives the pin and re-implements none of its branches, so it
// carries no port header (docs/PORTING.md): the C# below is a rig around the
// pinned code, not a translation of it. Every recorded value is produced by
// the pinned code named here, at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a:
//
//   receive   LLClientView.HandlerImprovedInstantMessage (LLClientView.cs
//             9126-9149), the pin's own private static receive-side handler,
//             invoked reflectively with a real ImprovedInstantMessagePacket.
//             It reads FromAgentName through Util.FieldToString (Util.cs
//             1659-1740, which drops the array's last byte before decoding)
//             and Message through OpenMetaverse.Utils.BytesToString, builds
//             the GridInstantMessage with the twelve-argument constructor
//             (GridInstantMessage.cs 74-103, which reads ParentEstateID and
//             RegionID off the scene at 95-99 and stamps `timestamp` from
//             Util.UnixTimeSinceEpoch at 101-102) and raises c.OnInstantMessage
//             at 9148. Note what it does *not* read: MessageBlock.Timestamp.
//             A viewer's own timestamp never reaches the module.
//   module    InstantMessageModule.OnInstantMessage (InstantMessageModule.cs
//             141-190), run for real: the dialog switch at 146-156, the
//             offline clear at 158-159, the zero-timestamp stamp at 162-163
//             and the failure callback at 166-189. The module was reached
//             through its own lifecycle — Initialise (54-65), AddRegion
//             (67-74) and RegionLoaded (76-97) ran over a bare FixtureScene,
//             so the pin itself set m_TransferModule from the scene's
//             IMessageTransferModule registration — and its subscription was
//             made by the pin's own OnClientConnect (110-113), reached through
//             the pin's own EventManager.TriggerOnNewClient (1317-1358), not
//             by this file.
//   routing   MessageTransferModule.SendInstantMessage (MessageTransferModule.cs
//             140-184), run for real over the same scene: the nil-recipient
//             guard at 142-144, the mute check at 146-151, the root-then-child
//             presence loop at 155-180 and the grid fallback at 183. Both ends
//             of the fallback are the pin's too — SendGridInstantMessageViaXMLRPC
//             (455-464) and DoSendIMviaXMLRPC (466-478) on the module's own
//             ObjectJobEngine, SendGridInstantMessageViaXMLRPCAsync (489-602)
//             against a presence service that answers no agents, and
//             HandleUndeliverableMessage (186-205).
//   wire      LLClientView.SendInstantMessage (LLClientView.cs 1167-1256),
//             which hand-builds ImprovedInstantMessageHeader (1160-1165) and
//             the UDPPacketBuffer and hands them to LLUDPServer.SendUDPPacket
//             (LLUDPServer.cs 912-922) → LLUDPClient.EnqueueOutgoing
//             (513-528) → LLUDPServer.SendPacketFinal (1077-1152), which
//             assigns the sequence number and writes the datagram to the
//             socket. The datagram is read back off a loopback socket and
//             decoded with the pin's own Packet.BuildPacket — the call
//             LLUDPServer makes for every packet it reads (LLUDPServer.cs
//             1223) — so every field below is read out of bytes the pin wrote,
//             never out of the in-memory object they were written from.
//
// The rig's one intervention is the timestamp, and it is the intervention the
// row asks for. GridInstantMessage stamps `timestamp` from
// Util.UnixTimeSinceEpoch (Util.cs 1143-1147), which takes no seam, so the
// value the pin's handler writes is the wall clock and cannot go into a
// fixture that has to verify byte for byte. Every case therefore runs in two
// stages. Stage one invokes the pin's handler against a view only this file's
// capture is subscribed to, and records the GridInstantMessage the pin built.
// Stage two writes one field — `timestamp`, to the fixed value the row names,
// or to zero for the timestamp-zero case — and only then raises the view's
// OnInstantMessage event, which the pin's own OnClientConnect subscribed to
// the module. Nothing else is touched between the two stages, and both
// modules are the pin's, unmodified.
//
// Two packets cannot be recorded as bytes at all, and the row's
// reproducibility rule is what keeps them out rather than this file's
// discretion. InstantMessageModule.cs 162-163 replaces a zero timestamp with
// one from the clock, and the BusyAutoResponse reply the module builds at
// 181-187 goes through the eight-argument GridInstantMessage constructor
// (105-112), which also passes addTimestamp true. Both values are wall clock,
// so for the timestamp-zero case and for recipient-not-here's sender_reply the
// fixture carries the datagram's length, its header, its other thirteen fields
// and a timestamp_nonzero verdict, and sets hex, sha256 and fields.timestamp
// to null with a reason. See fixtures/private-message/README.md.
//
// Ordinary `cargo xtask check` does not run this; `cargo xtask
// private-message verify` does. See README.md.

using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.InstantMessage;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
// Both namespaces name a RegionInfo, and OpenMetaverse also names a Utils;
// the pin's are the ones the module, the scene and the handler read (the
// money oracle's alias for the first collision, the dwell oracle's for the
// second).
using OMUtils = OpenMetaverse.Utils;
using PresenceInfo = OpenSim.Services.Interfaces.PresenceInfo;
using RegionInfo = OpenSim.Framework.RegionInfo;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.PrivateMessageOracle;

public static class Program
{
    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    const string Fixture = "receipts.json";
    const string Command = "cargo xtask private-message generate";

    // ------------------------------------------------------------- fixed rig
    //
    // Every id, size and value the recording carries is fixed here. None is
    // minted per run, so two generations agree byte for byte. The sender and
    // recipient ids are chosen so that from ^ to — the session id the pin
    // writes at LLClientView.cs 1196-1200 whenever MessageBlock.ID is zero —
    // is 33333333-…, which no other field in this document carries and so
    // cannot be mistaken for one.

    static readonly UUID SenderAgent = UUID.Parse("11111111-1111-1111-1111-111111111111");
    static readonly UUID RecipientAgent = UUID.Parse("22222222-2222-2222-2222-222222222222");
    static readonly UUID RegionUuid = UUID.Parse("44444444-4444-4444-4444-444444444444");
    static readonly UUID SenderSession = UUID.Parse("55555555-5555-5555-5555-555555555555");
    static readonly UUID RecipientSession = UUID.Parse("66666666-6666-6666-6666-666666666666");

    // MessageBlock.ID. Zero on every case, so the session-id slot on the wire
    // witnesses the from ^ to rule at LLClientView.cs 1196-1200 rather than a
    // value the rig chose.
    static readonly UUID WireMessageId = UUID.Zero;

    // ParentEstateID is 7 and not the EstateSettings default of 1
    // (EstateSettings.cs 80), so the fixture witnesses the read at
    // GridInstantMessage.cs 97 instead of a default that would be there either
    // way.
    static readonly uint ParentEstateId = 7;

    // The timestamp every recorded packet carries, and the one the input packet
    // carries to show that the pin discards it. Neither is a clock reading:
    // 1700000000 is the fixed value the row names, and 987654321 is chosen so
    // that no run's wall clock can collide with it.
    static readonly uint FixedTimestamp = 1700000000;
    static readonly uint WireTimestamp = 987654321;

    static readonly Vector3 Position = new(96.5f, 128.25f, 20f);
    static readonly byte[] BinaryBucket = [0xDE, 0xAD, 0xBE, 0xEF];

    const string SenderName = "Test Sender";
    const string CaseMessage = "hello there";

    // The socket drains. A delivery that happens synchronously is already on
    // the socket when the drain starts; the grid path's happens on the module's
    // own worker thread after the presence gate is released, and the only
    // in-process work between the gate and that send is the callback, so
    // 300 ms of silence is orders of magnitude more than the path needs and
    // 15 s is a hard cap no case reaches.
    const int QuietMilliseconds = 300;
    const int BudgetMilliseconds = 15000;
    const int GateSeconds = 30;

    // What the run did, for the fixture's own header. The README carries the
    // why.
    const string Rig =
        "in-process: the pin's InstantMessageModule and MessageTransferModule over one bare "
        + "FixtureScene per case, both driven through their real Initialise, AddRegion and "
        + "RegionLoaded, so the pin itself set InstantMessageModule.m_TransferModule from the "
        + "scene's IMessageTransferModule registration and itself subscribed OnClientConnect "
        + "(110-113) to the sender's LLClientView through EventManager.TriggerOnNewClient; "
        + "the datagram is the pin's own LLClientView.SendInstantMessage (1167-1256) over a "
        + "real LLUDPServer, LLUDPClient and loopback socket, read back and decoded with the "
        + "pin's own Packet.BuildPacket; the message the pin's HandlerImprovedInstantMessage "
        + "(9126-9149) built is captured from the view's OnInstantMessage event before the "
        + "module is subscribed to it, and the rig then writes one field, `timestamp`, onto it "
        + "before raising that event; the grid path's presence service is a recording proxy "
        + "that answers GetAgents with no agents and holds the worker until the oracle has "
        + "drained the sockets, so a case that expects silence is measured after the pin has "
        + "decided rather than before it; nothing in this file re-implements a branch of the "
        + "pin";

    // ----------------------------------------------------------- pin members

    // The pin's receive-side handler. Private static, reached from the packet
    // table at LLClientView.cs 8546; a pin move that renames or inlines it
    // fails the run here rather than recording nothing.
    static readonly MethodInfo HandlerImprovedInstantMessage =
        typeof(LLClientView).GetMethod("HandlerImprovedInstantMessage", BindingFlags.Static | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("LLClientView has no private static HandlerImprovedInstantMessage");

    // The scene graph's presence map, the one dictionary Scene.GetScenePresence
    // (5725-5728) reads and MessageTransferModule's loop at 155-173 reaches
    // through it. The rig seats a presence by putting one in it, because the
    // map's only writer is protected internal and needs a physics scene behind
    // it (the group-chat oracle's Seat).
    static readonly FieldInfo PresenceMapField =
        typeof(SceneGraph).GetField("m_scenePresenceMap", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SceneGraph has no m_scenePresenceMap");

    // InstantMessageModule.m_TransferModule (52), the field RegionLoaded (76-97)
    // fills from the scene. Read back after RegionLoaded so a pin move that
    // stops asking the scene for it fails the run instead of silently taking
    // the null path at 143-144.
    static readonly FieldInfo TransferModuleField =
        typeof(InstantMessageModule).GetField("m_TransferModule", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("InstantMessageModule has no m_TransferModule");

    // A fresh packet of the type the pin decodes, read once at startup for the
    // fixture's packet_shape block: what OpenMetaverse's own class defaults say
    // about the header, and the template's EstateBlock, which 1.2.9's packet
    // class does not model at all even though message_template.msg 5648-5673
    // declares one and LLClientView.cs 1248-1251 writes four zero bytes for it
    // with a comment saying the block is not in use.
    static readonly ImprovedInstantMessagePacket Probe = new();

    // LLClientView's hand-built ImprovedInstantMessageHeader (1160-1165), read
    // out of the pin rather than transcribed. SendPacketFinal (LLUDPServer.cs
    // 1077-1152) rewrites only the four sequence bytes at offset 1, so every
    // other byte of the first ten of a recorded datagram is this array's, and
    // the two flags the decoded header reports are the pin's and not this
    // file's. The class defaults above and this array disagree on the zerocoded
    // flag — 1161's own comment says the pin is not doing spec zeroencoding
    // while the template declares the packet Zerocoded — and packet_shape
    // carries both sides of that.
    static readonly byte[] WrittenHeader =
        (typeof(LLClientView)
            .GetField("ImprovedInstantMessageHeader", BindingFlags.Static | BindingFlags.NonPublic)
            ?.GetValue(null) as byte[])
        ?? throw new InvalidOperationException("LLClientView has no ImprovedInstantMessageHeader");

    // -------------------------------------------------------------- the cases

    enum Seat
    {
        Root,
        Child,
        Absent,
    }

    enum Outcome
    {
        Recipient,
        Sender,
        None,
    }

    sealed record CaseSpec(
        string Name,
        byte Dialog,
        string FromAgentName,
        string Message,
        UUID ToAgent,
        Seat Where,
        Outcome Expect,
        string Note,
        UUID? SeatedAgent = null,
        bool ZeroTimestamp = false,
        byte Offline = 0,
        bool GridLookup = false)
    {
        /// The agent whose presence the rig seats, which is the recipient's
        /// except where the case is about a recipient id that is not one.
        public UUID SeatAgent => SeatedAgent ?? ToAgent;
    }

    static readonly CaseSpec[] Cases =
    [
        new(
            "message-from-agent",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "The ordinary private message. MessageTransferModule.SendInstantMessage (140-184) "
            + "finds the recipient's root presence at 155-173, delivers to its ControllingClient "
            + "and reports success, so InstantMessageModule's callback returns at 168-169 and the "
            + "sender gets nothing back."),
        new(
            "message-from-agent-child",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Child,
            Outcome.Recipient,
            "The same message with the recipient logged in only as a child agent: the loop at "
            + "155-173 leaves achildsp set and finds no root, so the delivery happens at the child "
            + "branch at 174-180 instead. The bytes are the same shape, which is the point — the "
            + "wire carries no root-or-child flag."),
        new(
            "start-typing",
            (byte)InstantMessageDialog.StartTyping,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "Dialog 41. The pin's switch breaks on StartTyping (InstantMessageModule.cs 149) and "
            + "the message is delivered like any other; it is the recipient's viewer that reads it "
            + "as a typing indicator rather than text."),
        new(
            "stop-typing",
            (byte)InstantMessageDialog.StopTyping,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "Dialog 42, the same route: InstantMessageModule.cs 150 breaks on StopTyping and the "
            + "recipient's presence delivers it."),
        new(
            "busy-auto-response",
            (byte)InstantMessageDialog.BusyAutoResponse,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "Dialog 20, delivered like MessageFromAgent because InstantMessageModule.cs 151 breaks "
            + "on it. This is also the dialog the pin's own failure reply at 181-187 carries, so "
            + "the case fixes that reply's shape from the receiving side: a BusyAutoResponse is an "
            + "ordinary deliverable message, not a control one."),
        new(
            "message-from-object",
            (byte)InstantMessageDialog.MessageFromObject,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "Dialog 19, delivered because InstantMessageModule.cs 152 breaks on it. It is the one "
            + "dialog besides MessageFromAgent that InstantMessageMuteCheck.IsMutedByRecipient "
            + "looks at, and with no IMuteListService registered on the fixture scene that check "
            + "answers false — a region with no mute list service mutes nothing — so the message "
            + "reaches the recipient."),
        new(
            "to-oneself",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            SenderAgent,
            Seat.Root,
            Outcome.Recipient,
            "The recipient is the sender: the presence lookup at 155-173 finds the sender's own "
            + "presence and SendInstantMessage puts the message back on the sender's socket, so "
            + "there is one wire rather than two and the fixture reads one datagram off it. "
            + "imSessionID is from ^ to at LLClientView.cs 1196-1200, which for equal ids is "
            + "UUID.Zero whether or not that branch is taken."),
        new(
            "recipient-not-here",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Absent,
            Outcome.Sender,
            "No presence for the recipient, so the loop at 155-180 finds nothing and "
            + "SendGridInstantMessageViaXMLRPC (455-464) takes the message to the grid path, where "
            + "the presence rig answers no agents; HandleUndeliverableMessage (186-205) finds no "
            + "OnUndeliveredMessage handler and calls result(false), and InstantMessageModule's "
            + "callback (166-189) answers with the BusyAutoResponse at 181-187. The reply is "
            + "addressed by im.fromAgentID and im.toAgentID unchanged, so it claims to run from the "
            + "sender to the recipient who was not there and it is the sender's own client that "
            + "carries it; its agent_id and to_agent_id record both halves. Its four timestamp "
            + "bytes are stamped from the wall clock by the eight-argument GridInstantMessage "
            + "constructor (105-112), so its hex and digest are not recorded.",
            GridLookup: true),
        new(
            "recipient-not-here-typing",
            (byte)InstantMessageDialog.StartTyping,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Absent,
            Outcome.None,
            "The same undeliverable grid path with dialog 41, which reaches the same result(false) "
            + "— and then InstantMessageModule.cs 171-179 returns for StartTyping before it builds "
            + "anything, so the pin answers nothing at all and the sender's socket stays quiet. "
            + "grid_lookup_calls is 1 here: the silence is the dialog's doing, not the path's.",
            GridLookup: true),
        new(
            "dialog-not-handled",
            4,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.None,
            "Dialog 4 is outside the five InstantMessageModule.cs 146-156 breaks on, so the "
            + "switch's default returns at 154-155 before the message ever reaches MessageTransferModule: "
            + "no delivery, no grid lookup and no reply. The pin names no constant for 4 in this "
            + "row, so the case carries the number and the fixture records it as one."),
        new(
            "nil-recipient",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            UUID.Zero,
            Seat.Root,
            Outcome.None,
            "ToAgentID is UUID.Zero while the real recipient is seated and logged in, so the drop "
            + "is the nil id's doing and not the absence's: MessageTransferModule's SendInstantMessage "
            + "returns at 142-144 on the IsZero guard before the presence loop, with no callback at "
            + "all, so InstantMessageModule's reply branch at 166-189 never runs and neither socket "
            + "carries anything.",
            SeatedAgent: RecipientAgent),
        new(
            "offline-byte-set",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "The viewer set MessageBlock.Offline to 2, a non-zero byte in the wire's U8 slot that "
            + "the pin's own offline storage never writes — GroupsModule.cs 1195 stores (byte)1 and "
            + "GroupsMessagingModule.cs 499 compares against 1 — sent here so the case witnesses the "
            + "normalisation at GridInstantMessage.cs 88-91 mapping any non-zero byte to 1 rather "
            + "than copying one: handler_message.offline is 1 from an input of 2. "
            + "InstantMessageModule.cs 158-159 then clears it to 0 because the message came from a "
            + "client rather than from the grid, so the wire carries 0 and the recipient is told "
            + "nothing about the sender's offline flag.",
            Offline: 2),
        new(
            "timestamp-zero",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "The module stamps a zero timestamp at InstantMessageModule.cs 162-163. The pin's "
            + "handler cannot produce one — it always passes addTimestamp true at LLClientView.cs "
            + "9146, GridInstantMessage.cs 101-102 stamps from Util.UnixTimeSinceEpoch and the "
            + "viewer's own MessageBlock.Timestamp is never read — so the rig zeroes the field the "
            + "handler stamped, which is the only way onto this branch. The stamped value is wall "
            + "clock, so the delivered datagram's hex and digest are not recorded.",
            ZeroTimestamp: true),
        new(
            "name-length-limit",
            (byte)InstantMessageDialog.MessageFromAgent,
            new string('N', 300),
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "A 300-character FromAgentName. LLClientView.cs 1206 cuts it with "
            + "Util.osUTF8Getbytes at 255 bytes including the NUL (Util.cs 2974+), so 254 characters "
            + "reach the wire under a length byte of 255 and the recipient reads back 254 of the 300. "
            + "The input is not a packet the wire could have carried — MessageBlock.FromAgentName is "
            + "a Variable 1 field, so a viewer's own name is capped at 254 characters and this cut "
            + "would never fire on one — and the case hands the handler the long array directly, "
            + "which is the only way onto this branch."),
        new(
            "message-length-limit",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            new string('M', 1200),
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "A 1200-character message, which the wire can carry because MessageBlock.Message is a "
            + "Variable 2 field. LLClientView.cs 1211 cuts it at 1024 bytes including the NUL, so "
            + "1023 characters reach the wire, and the two length bytes at 1219-1220 carry 1024 "
            + "little-endian, which is 00 04."),
        new(
            "empty-name",
            (byte)InstantMessageDialog.MessageFromAgent,
            string.Empty,
            CaseMessage,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "An empty FromAgentName reaches the wire as a zero-length Variable 1 field: "
            + "osUTF8Getbytes returns 0, so LLClientView.cs 1207-1209 writes a single 0 length byte "
            + "and skips the field, and Util.FieldToString answers String.Empty for a zero-length "
            + "array at Util.cs 1683."),
        new(
            "empty-message",
            (byte)InstantMessageDialog.MessageFromAgent,
            SenderName,
            string.Empty,
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "An empty message takes the len == 0 branch at LLClientView.cs 1212-1216, which writes "
            + "two zero bytes where a length would go, so the recipient's viewer reads an empty "
            + "message rather than a truncated one."),
        new(
            "claimed-name-is-sent",
            (byte)InstantMessageDialog.MessageFromAgent,
            "Impersonator Claimed",
            "the name above is not the sender's",
            RecipientAgent,
            Seat.Root,
            Outcome.Recipient,
            "A FromAgentName that is neither viewer's real name. InstantMessageModule's "
            + "OnViewerInstantMessage, which would overwrite im.fromAgentName with the client's first "
            + "and last name, is commented out at 134-140, so the name the sender claimed on the wire "
            + "is the name the recipient receives. viewer_name_override_present in the document header "
            + "records whether that comment is still there, and this case's assertion is what fails "
            + "if it is not."),
    ];

    // ------------------------------------------------------------------- main

    public static int Main(string[] args)
    {
        // The recording is defined at the invariant culture, as
        // tools/dynamic-texture-oracle forces: every recorded string here is
        // ASCII, and the forcing keeps a host locale out of the fixture. The
        // pin's own worker thread resets the culture on every job (Util.cs
        // 3406), so this keeps the module's thread honest too.
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: PrivateMessageOracle generate|verify <fixtures-dir> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("private-message: " + mismatch);
            return 2;
        }

        // The argument is resolved once, before the working directory moves, as
        // tools/dynamic-texture-blend-oracle notes.
        string directory = Path.GetFullPath(args[1]);
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        Directory.CreateDirectory(directory);

        JsonObject document;
        try
        {
            document = Build(args[3]);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("private-message: " + error);
            return 1;
        }

        string text = document.ToJsonString(Json).ReplaceLineEndings("\n") + "\n";
        int count = document["cases"]?.AsArray().Count ?? 0;
        string path = Path.Combine(directory, Fixture);

        if (args[0] == "generate")
        {
            File.WriteAllText(path, text);
            Console.WriteLine($"private-message: {count} cases, {text.Length} bytes");
            return 0;
        }

        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"private-message: missing fixture {path}");
            return 1;
        }
        if (File.ReadAllText(path).ReplaceLineEndings("\n") != text)
        {
            Console.Error.WriteLine("private-message: fixture differs from the pinned observation");
            return 1;
        }
        Console.WriteLine($"private-message: {count} cases match at {args[3]}");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is. The three bindings —
    /// the assembly's FerroanRef metadata, the pin docs/REFERENCES.md records
    /// through tools/oracle-pins, and that checkout's own HEAD — are the
    /// tools/dynamic-texture-blend-oracle pattern: a manual run cannot write a
    /// fixture under a pin it was not built at.
    /// </summary>
    static string ReferenceMismatch(string revision)
    {
        string root = typeof(Program).Assembly
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        if (string.IsNullOrEmpty(root))
        {
            return "the assembly carries no FerroanRef metadata; build it from the project, not a copied output";
        }
        if (!Path.IsPathFullyQualified(root))
        {
            return $"the reference root {root} is not an absolute path";
        }
        string pin;
        try
        {
            pin = ReferencePins.Revision("OpenSim-Tranquillity");
        }
        catch (Exception error)
        {
            return error.Message;
        }
        if (revision != pin)
        {
            return $"--revision {revision} is not the pin docs/REFERENCES.md records for OpenSim-Tranquillity, {pin}";
        }
        string checkout = Path.Combine(root, "OpenSim-Tranquillity");
        if (!Directory.Exists(checkout))
        {
            return $"the reference root names no OpenSim-Tranquillity checkout at {checkout}";
        }
        string head = Git(checkout, "rev-parse", "HEAD");
        if (head == null)
        {
            return $"could not read the revision of {checkout}";
        }
        return head == pin
            ? null
            : $"{checkout} is at {head}, so the sources compiled are not the pin {pin} this fixture would be labelled with";
    }

    static string Git(string directory, params string[] arguments)
    {
        try
        {
            var start = new ProcessStartInfo("git", arguments)
            {
                WorkingDirectory = directory,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            using var process = Process.Start(start);
            if (process == null)
            {
                return null;
            }
            string output = process.StandardOutput.ReadToEnd();
            process.WaitForExit();
            return process.ExitCode == 0 ? output.Trim() : null;
        }
        catch (Exception)
        {
            return null;
        }
    }

    // ------------------------------------------------------------- the record

    static JsonObject Build(string revision)
    {
        var document = new JsonObject
        {
            ["pin"] = revision,
            ["generated_by"] = Command,
            ["rig"] = Rig,
            ["packet_shape"] = PacketShape(),
            ["viewer_name_override_present"] = ViewerNameOverridePresent(),
        };

        var rows = new JsonArray();
        foreach (CaseSpec spec in Cases)
        {
            rows.Add(RunCase(spec));
        }
        document["cases"] = rows;
        return document;
    }

    /// <summary>
    /// What the packet's own class says about its header, beside what the pin's
    /// writer says, both read at run time rather than written down here. The
    /// template declares ImprovedInstantMessage as Low 254 NotTrusted Zerocoded
    /// (message_template.msg 5648-5673) and carries an EstateBlock; the pin's
    /// hand-built header (LLClientView.cs 1160-1165) sets only MSG_RELIABLE,
    /// with a comment saying it is not doing spec zeroencoding, and writes the
    /// EstateBlock's four bytes at 1248-1251 with a comment saying the block is
    /// not in use. OpenMetaverse 1.2.9's packet class has no EstateBlock member
    /// at all, and its class defaults claim the packet is zerocoded, which no
    /// datagram in this fixture is. Carrying both sides keeps the disagreement
    /// in the record instead of in a comment.
    /// </summary>
    static JsonObject PacketShape()
    {
        bool estateBlock =
            typeof(ImprovedInstantMessagePacket).GetProperties(BindingFlags.Public | BindingFlags.Instance)
                .Any(property => property.Name == "EstateBlock")
            || typeof(ImprovedInstantMessagePacket).GetFields(BindingFlags.Public | BindingFlags.Instance)
                .Any(field => field.Name == "EstateBlock");

        return new JsonObject
        {
            ["id"] = Probe.Header.ID,
            ["need_validate_ids"] = Probe.NeedValidateIDs,
            ["class_reliable"] = Probe.Header.Reliable,
            ["class_zerocoded"] = Probe.Header.Zerocoded,
            ["written_header_hex"] = Hex(WrittenHeader),
            ["estate_block_member"] = estateBlock,
        };
    }

    /// <summary>
    /// Whether InstantMessageModule still carries OnViewerInstantMessage, the
    /// handler commented out at 134-140 that would overwrite a sender's claimed
    /// name with the client's first and last name. The claimed-name-is-sent
    /// case asserts the outcome; this records the reason the outcome is what it
    /// is, so a pin move that un-comments the method shows up here too.
    /// </summary>
    static bool ViewerNameOverridePresent()
    {
        MethodInfo method = typeof(InstantMessageModule).GetMethod(
            "OnViewerInstantMessage", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        return method != null;
    }

    // -------------------------------------------------------------- one case

    static JsonObject RunCase(CaseSpec spec)
    {
        using var rig = new CaseRig(spec);

        // Stage one: the pin's own handler, against a view only the capture
        // below is subscribed to. The module is not subscribed yet, so nothing
        // the module does can run before the timestamp is written.
        ImprovedInstantMessagePacket packet = InputPacket(spec);
        GridInstantMessage built = CaptureHandlerMessage(rig, packet, out JsonObject handlerMessage);

        // The pin's own subscription, made by the pin's own event manager.
        rig.SubscribeSender();
        rig.SubscribeRecipient();

        // The rig's one intervention. The value is held in its own local and
        // recorded from there, because the module mutates the message in place:
        // InstantMessageModule.cs 162-163 stamps a zero timestamp from the wall
        // clock, so reading `built.timestamp` back after stage two would put a
        // clock reading into a document that verifies byte for byte.
        uint injected = spec.ZeroTimestamp ? 0u : FixedTimestamp;
        built.timestamp = injected;

        // Stage two: raise the event the pin's OnClientConnect subscribed to.
        RaiseOnInstantMessage(rig.SenderView, built);

        if (spec.GridLookup)
        {
            if (!rig.Presence.Entered.Wait(TimeSpan.FromSeconds(GateSeconds)))
            {
                throw new InvalidOperationException(
                    $"case {spec.Name}: MessageTransferModule never reached the grid path, so "
                    + "IPresenceService.GetAgents was not called and the case does not record the "
                    + "absence it names");
            }
            rig.Presence.Release.Set();
        }

        // The recipient's wire exists only when a recipient is logged in. An
        // agent who is not in the region has no client and so no socket, and
        // reading the sender's socket in the delivery slot would put the
        // failure reply where the delivery belongs; on to-oneself the two are
        // the same wire, which is read once, as the delivery.
        byte[][] delivery = rig.RecipientSocket == null
            ? []
            : rig.RecipientSocket.Exchange(QuietMilliseconds, BudgetMilliseconds);
        byte[][] reply = rig.RecipientSocket != null && ReferenceEquals(rig.RecipientSocket, rig.Sender)
            ? []
            : rig.Sender.Exchange(QuietMilliseconds, BudgetMilliseconds);

        Require(delivery.Length <= 1, $"case {spec.Name}: the recipient's socket carried {delivery.Length} datagrams");
        Require(reply.Length <= 1, $"case {spec.Name}: the sender's socket carried {reply.Length} datagrams");

        Outcome observed = delivery.Length > 0 ? Outcome.Recipient : reply.Length > 0 ? Outcome.Sender : Outcome.None;
        Require(observed == spec.Expect, $"case {spec.Name}: the pin answered {observed}, the case expects {spec.Expect}");

        // The two packets whose timestamp the pin stamps from the clock, and so
        // whose bytes cannot go into a document that verifies byte for byte.
        // timestamp-zero's delivery is stamped at InstantMessageModule.cs
        // 162-163, and the failure reply at 181-187 goes through the
        // eight-argument GridInstantMessage constructor (105-112), which passes
        // addTimestamp true exactly as the twelve-argument one does. Both are
        // recorded as their length, header and thirteen other fields.
        bool deliveryHasBytes = !spec.ZeroTimestamp;
        bool replyHasBytes = observed != Outcome.Sender;

        JsonObject row = new()
        {
            ["name"] = spec.Name,
            ["dialog"] = (int)spec.Dialog,
            ["delivered_to"] = observed.ToString().ToLowerInvariant(),
            ["note"] = spec.Note,
            ["input"] = InputRecord(spec),
            ["seated"] = new JsonObject
            {
                ["sender"] = true,
                ["recipient"] = spec.Where == Seat.Absent ? "absent" : spec.Where == Seat.Child ? "child" : "root",
                ["recipient_agent"] = spec.SeatAgent.ToString(),
                ["recipient_is_sender"] = spec.ToAgent.Equals(SenderAgent),
            },
            ["handler_message"] = handlerMessage,
            ["timestamp_injected"] = (long)injected,
            ["grid_lookup_calls"] = rig.Presence.Calls,
            ["recipient_packet"] = Receipt(delivery.Length > 0 ? delivery[0] : null, deliveryHasBytes),
            ["sender_reply"] = Receipt(reply.Length > 0 ? reply[0] : null, replyHasBytes),
        };

        if (spec.Name == "claimed-name-is-sent")
        {
            // The case's whole premise: the name the recipient received is the
            // name the sender claimed, not either viewer's real one.
            string received = row["recipient_packet"]?["fields"]?["from_agent_name"]?.GetValue<string>();
            Require(received == spec.FromAgentName,
                $"case {spec.Name}: the recipient received {received ?? "<null>"}, not the claimed "
                + $"{spec.FromAgentName}, which is not what the pin sends when "
                + "InstantMessageModule.OnViewerInstantMessage — commented out at 134-140 at Pin10 — "
                + "has been uncommented: it overwrites im.fromAgentName with the client's own first "
                + "and last name at 137");
        }
        if (spec.ZeroTimestamp)
        {
            // The case's whole point: the rig injected 0 in stage two and
            // InstantMessageModule.cs 162-163 — `if(im.timestamp == 0)
            // im.timestamp = (uint)Util.UnixTimeSinceEpoch();` — overwrote it
            // with a fresh wall-clock stamp. The stamp itself is wall clock and
            // is measured rather than recorded, so the only verdict this row can
            // carry is that the zero was replaced and not carried to the wire.
            Require(row["recipient_packet"]?["timestamp_nonzero"]?.GetValue<bool>() == true,
                $"case {spec.Name}: the delivered packet's timestamp is zero, so the rig's "
                + "injected 0 reached the wire instead of the fresh wall-clock stamp "
                + "InstantMessageModule.cs 162-163 puts in its place");
        }
        if (spec.Name is "busy-auto-response" or "recipient-not-here")
        {
            // The reply this row's failure path produces, read off the case that
            // sees it sent and the case that sees the same dialog delivered.
            JsonNode source = spec.Name == "recipient-not-here" ? row["sender_reply"] : row["recipient_packet"];
            Require(source is JsonObject,
                $"case {spec.Name}: the packet the BusyAutoResponse check reads is not in the row");
            JsonObject receipt = source.AsObject();
            JsonObject fields = receipt["fields"].AsObject();
            Require(fields["dialog"]?.GetValue<int>() == (int)InstantMessageDialog.BusyAutoResponse,
                $"case {spec.Name}: the BusyAutoResponse dialog moved");
            if (spec.Name == "recipient-not-here")
            {
                Require(fields["from_agent_name"]?.GetValue<string>() == "System",
                    "the reply's sender name moved off System");
                Require(fields["message"]?.GetValue<string>() == "Unable to send instant message. User is not logged in.",
                    "the reply's text moved off the string InstantMessageModule.cs 185 passes");
                // The reply is addressed by im.fromAgentID and im.toAgentID
                // unchanged (182-183), so it claims to run from the sender to
                // the recipient who was not there, and it is the sender's own
                // client that carries it. Both halves are the pin's and both are
                // recorded; neither is smoothed into the shape a reader might
                // expect.
                Require(fields["agent_id"]?.GetValue<string>() == SenderAgent.ToString(),
                    "the reply did not name the sender as its from");
                Require(fields["to_agent_id"]?.GetValue<string>() == RecipientAgent.ToString(),
                    "the reply's to moved off the message's own recipient");
            }
        }
        return row;
    }

    // ------------------------------------------------------- stage one: input

    /// <summary>
    /// The packet a viewer's client puts on the wire for this case. Built here
    /// and handed to the pin's handler; the pin reads it, and nothing else.
    /// </summary>
    static ImprovedInstantMessagePacket InputPacket(CaseSpec spec)
    {
        var packet = new ImprovedInstantMessagePacket();
        packet.AgentData.AgentID = SenderAgent;
        packet.AgentData.SessionID = SenderSession;
        packet.MessageBlock.FromGroup = false;
        packet.MessageBlock.ToAgentID = spec.ToAgent;
        packet.MessageBlock.ParentEstateID = ParentEstateId;
        packet.MessageBlock.RegionID = RegionUuid;
        packet.MessageBlock.Position = Position;
        packet.MessageBlock.Offline = spec.Offline;
        packet.MessageBlock.Dialog = spec.Dialog;
        packet.MessageBlock.ID = WireMessageId;
        // The pin never reads this field (LLClientView.cs 9126-9149 passes
        // addTimestamp true and no timestamp), so it carries a value no run's
        // clock can produce, which is what makes the discard visible in the
        // fixture: input.timestamp_on_the_wire is this, and the recorded
        // packet's timestamp is FixedTimestamp.
        packet.MessageBlock.Timestamp = WireTimestamp;
        packet.MessageBlock.FromAgentName = WireField(spec.FromAgentName);
        packet.MessageBlock.Message = WireField(spec.Message);
        packet.MessageBlock.BinaryBucket = BinaryBucket;
        return packet;
    }

    /// <summary>
    /// One variable-length field as a viewer's client writes it: the UTF-8 text
    /// and a single NUL. Both readers the pin uses drop one trailing byte before
    /// decoding — Util.FieldToString at Util.cs 1707 and
    /// OpenMetaverse.Utils.BytesToString — so text plus a NUL is what
    /// round-trips. An empty text becomes a zero-length array, which is what a
    /// zero-length Variable field decodes to and what Util.cs 1683 answers
    /// String.Empty for. No cut is applied here: the cuts at LLClientView.cs
    /// 1206 and 1211 belong to the send side, and applying one to the input
    /// would hide the one this row is measuring.
    /// </summary>
    static byte[] WireField(string text)
    {
        if (text.Length == 0)
        {
            return [];
        }
        byte[] utf8 = Encoding.UTF8.GetBytes(text);
        byte[] field = new byte[utf8.Length + 1];
        Array.Copy(utf8, field, utf8.Length);
        field[utf8.Length] = 0;
        return field;
    }

    static JsonObject InputRecord(CaseSpec spec)
    {
        byte[] name = WireField(spec.FromAgentName);
        byte[] message = WireField(spec.Message);
        return new JsonObject
        {
            ["agent_id"] = SenderAgent.ToString(),
            ["session_id"] = SenderSession.ToString(),
            ["from_group"] = false,
            ["to_agent_id"] = spec.ToAgent.ToString(),
            ["parent_estate_id"] = (long)ParentEstateId,
            ["region_id"] = RegionUuid.ToString(),
            ["position"] = PositionJson(Position),
            ["offline"] = (int)spec.Offline,
            ["dialog"] = (int)spec.Dialog,
            ["id"] = WireMessageId.ToString(),
            ["timestamp_on_the_wire"] = (long)WireTimestamp,
            ["from_agent_name"] = spec.FromAgentName,
            ["message"] = spec.Message,
            ["binary_bucket"] = Hex(BinaryBucket),
            // The array lengths this file handed the handler, so a reader can
            // see the cut the pin made against what it was given.
            ["from_agent_name_bytes"] = name.Length,
            ["message_bytes"] = message.Length,
        };
    }

    // ---------------------------------------------------- stage one: capture

    /// <summary>
    /// Invoke the pin's receive-side handler and record the GridInstantMessage
    /// it built. The capture is the only subscriber on the view, so the module
    /// cannot run first; the handler's own guard at LLClientView.cs 9128-9129
    /// means it would answer nothing at all with no subscriber, which is why the
    /// capture is added rather than read.
    /// </summary>
    static GridInstantMessage CaptureHandlerMessage(
        CaseRig rig, ImprovedInstantMessagePacket packet, out JsonObject record)
    {
        GridInstantMessage captured = null;
        ImprovedInstantMessage handler = (client, message) => captured = message;
        rig.SenderView.OnInstantMessage += handler;
        try
        {
            HandlerImprovedInstantMessage.Invoke(null, [rig.SenderView, packet]);
        }
        catch (TargetInvocationException failure) when (failure.InnerException != null)
        {
            throw failure.InnerException;
        }
        finally
        {
            rig.SenderView.OnInstantMessage -= handler;
        }

        Require(captured != null, "LLClientView.HandlerImprovedInstantMessage raised no OnInstantMessage");
        Require(captured.dialog == packet.MessageBlock.Dialog, "the handler did not carry the packet's dialog");
        Require(captured.toAgentID == packet.MessageBlock.ToAgentID.Guid,
            "the handler did not carry the packet's recipient");
        Require(captured.offline == (packet.MessageBlock.Offline != 0 ? (byte)1 : (byte)0),
            $"the handler mapped Offline {packet.MessageBlock.Offline} to {captured.offline}, which is "
            + "not the 0-or-1 normalisation GridInstantMessage.cs 88-91 does");
        Require(captured.fromGroup == packet.MessageBlock.FromGroup,
            "the handler did not carry the packet's group flag");
        Require(captured.Position.X == Position.X && captured.Position.Y == Position.Y && captured.Position.Z == Position.Z,
            "the handler did not carry the packet's position");
        Require(captured.binaryBucket != null && captured.binaryBucket.AsSpan().SequenceEqual(BinaryBucket),
            "the handler did not carry the packet's binary bucket");
        Require(captured.ParentEstateID == ParentEstateId,
            $"the handler read ParentEstateID {captured.ParentEstateID} off the scene, not the {ParentEstateId} the rig set");
        Require(captured.RegionID == RegionUuid.Guid,
            $"the handler read RegionID {captured.RegionID} off the scene, not the {RegionUuid} the rig set");
        Require(captured.timestamp != 0, "the handler stamped a zero timestamp");
        Require(captured.timestamp != WireTimestamp,
            "the handler carried the packet's own Timestamp through, which LLClientView.cs 9126-9149 does not do");

        record = new JsonObject
        {
            ["agent_id"] = captured.fromAgentID.ToString(),
            ["from_agent_name"] = captured.fromAgentName,
            ["to_agent_id"] = captured.toAgentID.ToString(),
            ["dialog"] = (int)captured.dialog,
            ["from_group"] = captured.fromGroup,
            ["message"] = captured.message,
            ["im_session_id"] = captured.imSessionID.ToString(),
            ["offline"] = (int)captured.offline,
            ["position"] = PositionJson(captured.Position),
            ["binary_bucket"] = Hex(captured.binaryBucket),
            ["parent_estate_id"] = (long)captured.ParentEstateID,
            ["region_id"] = captured.RegionID.ToString(),
            // The two facts about the stamp that are stable across runs. The
            // value itself is the wall clock and is measured, not recorded:
            // GridInstantMessage.cs 101-102 stamps it from
            // Util.UnixTimeSinceEpoch (Util.cs 1143-1147), which takes no seam.
            ["timestamp_nonzero"] = true,
            ["timestamp_carried_from_input"] = false,
            ["timestamp_source"] = "Util.UnixTimeSinceEpoch",
        };
        return captured;
    }

    // ----------------------------------------------------------- stage two

    /// <summary>
    /// Raise the view's OnInstantMessage event with the message the rig has
    /// stamped. This is the call LLClientView.cs 9148 makes, and the call the
    /// module's OnClientConnect subscription at 110-113 is reached through, so
    /// the module is entered the way the pin enters it. A C# event can only be
    /// invoked from its declaring type, so the subscription list is reached
    /// through the compiler-generated backing field, as tools/dwell-oracle reads
    /// OnParcelDwellRequest.
    /// </summary>
    static void RaiseOnInstantMessage(LLClientView view, GridInstantMessage message)
    {
        Delegate handlers = (GetMember(view, "OnInstantMessage") as Delegate)
            ?? throw new InvalidOperationException("the sender view carries no OnInstantMessage subscription");
        MethodInfo invoke = handlers.GetType().GetMethod("Invoke")
            ?? throw new InvalidOperationException("the OnInstantMessage subscription has no Invoke");
        try
        {
            invoke.Invoke(handlers, [view, message]);
        }
        catch (TargetInvocationException failure) when (failure.InnerException != null)
        {
            throw failure.InnerException;
        }
    }

    // ------------------------------------------------------------- the receipt

    /// <summary>
    /// One datagram off a socket: its bytes, its digest, its length, the header
    /// it decoded to and the fourteen fields the template's Data block carries,
    /// read out of the decoded packet with the pin's own readers. <c>null</c> for
    /// a socket that stayed quiet. With <paramref name="recordTimestamp"/> false
    /// the datagram's four timestamp bytes are wall clock, so hex, sha256 and
    /// fields.timestamp are null and the reason is recorded beside them.
    /// </summary>
    static JsonNode Receipt(byte[] raw, bool recordTimestamp)
    {
        if (raw == null)
        {
            return (JsonNode)null;
        }

        Packet decoded = Decode(raw);
        Require(decoded is ImprovedInstantMessagePacket,
            $"the datagram decoded to {decoded.GetType().Name}, not to ImprovedInstantMessagePacket");
        ImprovedInstantMessagePacket packet = (ImprovedInstantMessagePacket)decoded;

        Require(packet.Header.ID == Probe.Header.ID, $"the datagram's id is {packet.Header.ID}, not {Probe.Header.ID}");
        Require(packet.NeedValidateIDs == Probe.NeedValidateIDs, "the datagram's id validation moved");
        Require(packet.Header.Sequence == 1,
            $"the datagram is sequence {packet.Header.Sequence}, not the first on its circuit");
        // The header the pin hand-builds, read out of LLClientView rather than
        // transcribed here. SendPacketFinal (LLUDPServer.cs 1077-1152) rewrites
        // only the four sequence bytes at offset 1 — and appends no ACKs,
        // because SendUDPPacket (912-922) always gives a reliable packet an
        // UnackedMethod and 1097's append is gated on it being null — so every
        // other byte of the first ten is the pin's own. The two flags the
        // decoded header reports are then the pin's, and packet_shape carries
        // both sides of the zerocoded disagreement between them and OpenMetaverse's
        // class defaults.
        Require(raw.Length >= WrittenHeader.Length,
            $"the datagram is {raw.Length} bytes, shorter than the pin's own header");
        Require(raw[0] == WrittenHeader[0] && raw[5] == WrittenHeader[5],
            $"the datagram's flag bytes are not LLClientView's ImprovedInstantMessageHeader, which starts {WrittenHeader[0]:X2}");
        Require(raw.AsSpan(6, 4).SequenceEqual(WrittenHeader.AsSpan(6, 4)),
            "the datagram's id bytes are not LLClientView's ImprovedInstantMessageHeader");

        var fields = new JsonObject
        {
            ["agent_id"] = packet.AgentData.AgentID.ToString(),
            ["session_id"] = packet.AgentData.SessionID.ToString(),
            ["from_group"] = packet.MessageBlock.FromGroup,
            ["to_agent_id"] = packet.MessageBlock.ToAgentID.ToString(),
            ["parent_estate_id"] = (long)packet.MessageBlock.ParentEstateID,
            ["region_id"] = packet.MessageBlock.RegionID.ToString(),
            ["position"] = PositionJson(packet.MessageBlock.Position),
            ["offline"] = (int)packet.MessageBlock.Offline,
            ["dialog"] = (int)packet.MessageBlock.Dialog,
            ["id"] = packet.MessageBlock.ID.ToString(),
            ["timestamp"] = recordTimestamp ? (JsonNode)(long)packet.MessageBlock.Timestamp : (JsonNode)null,
            ["from_agent_name"] = NameField(packet.MessageBlock.FromAgentName),
            ["message"] = MessageField(packet.MessageBlock.Message),
            ["binary_bucket"] = Hex(packet.MessageBlock.BinaryBucket),
        };

        var receipt = new JsonObject
        {
            ["hex"] = recordTimestamp ? (JsonNode)Hex(raw) : (JsonNode)null,
            ["sha256"] = recordTimestamp ? (JsonNode)Digest(raw) : (JsonNode)null,
            ["length"] = raw.Length,
            ["header"] = new JsonObject
            {
                ["sequence"] = (int)packet.Header.Sequence,
                ["id"] = (int)packet.Header.ID,
                ["reliable"] = packet.Header.Reliable,
                ["zerocoded"] = packet.Header.Zerocoded,
            },
            ["fields"] = fields,
            ["bytes_omitted"] = recordTimestamp
                ? (JsonNode)null
                : (JsonNode)(
                    "the four timestamp bytes are stamped from Util.UnixTimeSinceEpoch by the pin "
                    + "(GridInstantMessage.cs 101-102 for the handler's message, 105-112 for the "
                    + "reply, InstantMessageModule.cs 162-163 for a zero one), so they differ on "
                    + "every run; the length, the header and the other thirteen fields are recorded "
                    + "and the hex and digest are not"),
        };
        if (!recordTimestamp)
        {
            receipt["timestamp_nonzero"] = packet.MessageBlock.Timestamp != 0;
        }
        return receipt;
    }

    /// <summary>
    /// The pin's own reader for a variable-length name field, so the recorded
    /// string is the one the pin's handler would produce from the same bytes
    /// (LLClientView.cs 9132). A zero-length field answers String.Empty at
    /// Util.cs 1683.
    /// </summary>
    static JsonNode NameField(byte[] value)
    {
        if (value == null)
        {
            return (JsonNode)null;
        }
        return (JsonNode)OpenSim.Framework.Util.FieldToString(value);
    }

    /// <summary>
    /// The pin's own reader for the message field, the same call
    /// LLClientView.cs 9133 makes.
    /// </summary>
    static JsonNode MessageField(byte[] value)
    {
        if (value == null)
        {
            return (JsonNode)null;
        }
        return (JsonNode)OMUtils.BytesToString(value);
    }

    static JsonObject PositionJson(Vector3 position) => new()
    {
        ["x"] = (double)position.X,
        ["y"] = (double)position.Y,
        ["z"] = (double)position.Z,
    };

    static string Hex(byte[] value) => Convert.ToHexString(value ?? []).ToLowerInvariant();

    static string Digest(byte[] value)
    {
        using var hasher = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        hasher.AppendData(value);
        return Convert.ToHexString(hasher.GetHashAndReset()).ToLowerInvariant();
    }

    /// <summary>
    /// The datagram through the pin's own receive-side decoder,
    /// `Packet.BuildPacket`, the call LLUDPServer makes for every packet it
    /// reads (LLUDPServer.cs 1223). The zero decode expands zero-run escapes, so
    /// it can outgrow the datagram; twice plus slack covers every run shape (the
    /// dwell oracle's Decode).
    /// </summary>
    static Packet Decode(byte[] got)
    {
        if (got.Length < 10)
        {
            throw new InvalidOperationException("datagram shorter than the header");
        }
        int length = got.Length;
        byte[] zeroBuffer = new byte[got.Length * 2 + 16];
        Packet packet = Packet.BuildPacket(got, ref length, zeroBuffer);
        if (packet == null)
        {
            throw new InvalidOperationException("the datagram did not decode to a known packet");
        }
        return packet;
    }

    // ------------------------------------------------------------ the rig

    /// <summary>
    /// Everything one case runs on: its own FixtureScene, its own pair of
    /// modules, its own sender and recipient wires and its own presence rig. A
    /// case that inherited the last case's state would record a routing the pin
    /// did not perform, so every case builds its own — the group-chat oracle's
    /// per-row rig, for the same reason.
    /// </summary>
    sealed class CaseRig : IDisposable
    {
        public CaseRig(CaseSpec spec)
        {
            Spec = spec;

            // Qualified because System.Globalization also names a RegionInfo,
            // and the culture forcing in Main imports that namespace.
            var info = new RegionInfo
            {
                RegionName = "Fixture",
                RegionID = RegionUuid,
            };
            // The two settings GridInstantMessage.cs 95-99 reads. RegionSettings
            // and EstateSettings are created on demand by RegionInfo (213-235),
            // so both exist before the scene is built and the scene's own
            // RegionInfo is the one the module reads.
            info.RegionSettings.RegionUUID = RegionUuid;
            info.EstateSettings.ParentEstateID = ParentEstateId;

            Scene = new FixtureScene(info, new IniConfigSource());
            var config = new IniConfigSource();

            // The transfer module first: InstantMessageModule.RegionLoaded
            // (76-97) asks the scene for it and disables itself when it is
            // missing, and AddRegion (90-100) is what registers it.
            Transfer = new MessageTransferModule();
            Transfer.Initialise(config);
            Transfer.AddRegion(Scene);
            Require(Transfer.Name == "MessageTransferModule", "MessageTransferModule.Name moved");

            Presence = new PresenceGate();
            Scene.RegisterModuleInterface<IPresenceService>(Presence.Proxy());

            Module = new InstantMessageModule();
            Module.Initialise(config);
            Module.AddRegion(Scene);
            Module.RegionLoaded(Scene);
            Require(Module.Name == "InstantMessageModule", "InstantMessageModule.Name moved");
            Require(ReferenceEquals(TransferModuleField.GetValue(Module), Transfer),
                "InstantMessageModule.m_TransferModule is not the MessageTransferModule the scene carries");

            Sender = new WireHarness(SenderAgent, SenderSession, Scene);
            if (spec.ToAgent.Equals(SenderAgent))
            {
                // to-oneself: the recipient is the sender, so the delivery lands
                // on the sender's own socket and there is one wire, not two.
                Recipient = Sender;
            }
            else if (spec.Where != Seat.Absent)
            {
                Recipient = new WireHarness(RecipientAgent, RecipientSession, Scene);
            }

            if (spec.Where != Seat.Absent)
            {
                SeatPresence(Scene, spec.SeatAgent, Recipient.View, spec.Where == Seat.Child);
            }
        }

        public CaseSpec Spec { get; }
        public FixtureScene Scene { get; }
        public MessageTransferModule Transfer { get; }
        public InstantMessageModule Module { get; }
        public PresenceGate Presence { get; }
        public WireHarness Sender { get; }
        readonly WireHarness Recipient;

        /// <summary>
        /// The wire the recipient's presence delivers to, or null when no
        /// recipient is logged in — an agent who is not in the region has no
        /// client and so no socket. On to-oneself this is the sender's own.
        /// </summary>
        public WireHarness RecipientSocket => Recipient;

        public LLClientView SenderView => Sender.View;

        /// <summary>
        /// The pin's own login path for the sender: EventManager.TriggerOnNewClient
        /// (1317-1358) is what a region calls when a client connects, and
        /// InstantMessageModule.OnClientConnect (110-113) is what it reaches. The
        /// trigger logs and continues past a handler that throws, so the
        /// subscription is read back rather than trusted.
        /// </summary>
        public void SubscribeSender()
        {
            Scene.EventManager.TriggerOnNewClient(Sender.View);
            Require(Sender.Subscribed, "InstantMessageModule.OnClientConnect did not subscribe to the sender's view");
        }

        /// <summary>
        /// The same path for the recipient, which is a distinct view except on
        /// to-oneself — subscribing the sender twice would put the module on the
        /// view's event list twice and deliver every message twice.
        /// </summary>
        public void SubscribeRecipient()
        {
            if (Recipient == null || ReferenceEquals(Recipient, Sender))
            {
                return;
            }
            Scene.EventManager.TriggerOnNewClient(Recipient.View);
            Require(Recipient.Subscribed, "InstantMessageModule.OnClientConnect did not subscribe to the recipient's view");
        }

        public void Dispose()
        {
            Sender.Dispose();
            if (Recipient != null && !ReferenceEquals(Recipient, Sender))
            {
                Recipient.Dispose();
            }
        }
    }

    /// <summary>
    /// The presence service the grid path asks for. MessageTransferModule's
    /// PresenceService getter (61-67) takes it from the scene, and
    /// SendGridInstantMessageViaXMLRPCAsync (519) calls GetAgents on it; without
    /// a registration the getter answers null and DoSendIMviaXMLRPC's catch
    /// (475-478) swallows the failure, so `result` is never called and a case
    /// would record silence the pin never chose. The proxy answers no agents —
    /// which is what makes the recipient unreachable from the grid — and holds
    /// the worker until the oracle has drained the sockets, so the silence a case
    /// records is measured after the pin has decided rather than before. Any
    /// other member throws by name.
    /// </summary>
    sealed class PresenceGate
    {
        public ManualResetEventSlim Entered { get; } = new(false);
        public ManualResetEventSlim Release { get; } = new(false);
        int calls;

        public int Calls => Volatile.Read(ref calls);

        public IPresenceService Proxy() => InputProxy.For<IPresenceService>((method, _) =>
        {
            if (method != nameof(IPresenceService.GetAgents))
            {
                throw new InvalidOperationException($"unexpected IPresenceService.{method}");
            }
            Interlocked.Increment(ref calls);
            Entered.Set();
            if (!Release.Wait(TimeSpan.FromSeconds(GateSeconds)))
            {
                throw new InvalidOperationException("IPresenceService.GetAgents was never released by the oracle");
            }
            return Array.Empty<PresenceInfo>();
        });
    }

    /// <summary>
    /// One case's socket, server shell, client at sequence 1 and view shell: an
    /// uninitialized LLUDPServer over a bound socket, a real LLUDPClient with the
    /// stock throttle rates, and an uninitialized LLClientView carrying the two,
    /// the ids and the scene — the dwell oracle's harness, with the scene added
    /// because LLClientView.SendInstantMessage reads m_scene.Permissions at 1172
    /// and HandlerImprovedInstantMessage reads c.Scene at 9136. Every member is
    /// read back after it is set, through the same type walk SetMember writes
    /// through, so a name that resolves somewhere the write did not land cannot
    /// put a zero into the recording; one that resolves nowhere throws at the
    /// set.
    /// </summary>
    sealed class WireHarness : IDisposable
    {
        public LLClientView View { get; }
        readonly UdpClient Listener;
        readonly Socket ServerSocket;
        readonly LLUDPServer Server;
        readonly LLUDPClient Client;

        public WireHarness(UUID agent, UUID session, Scene scene)
        {
            Listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            IPEndPoint remote = (IPEndPoint)Listener.Client.LocalEndPoint;
            ServerSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            ServerSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            Server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(Server, "m_udpSocket", ServerSocket);
            var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            TokenBucket parent = new(null, rates.Total, rates.Total);
            Client = new LLUDPClient(Server, rates, parent, 1, agent, remote, 0, 0);
            if (!Client.IsConnected)
            {
                throw new InvalidOperationException("client is not connected");
            }
            View = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(View, "m_udpServer", Server);
            SetMember(View, "m_udpClient", Client);
            SetMember(View, "m_agentId", agent);
            SetMember(View, "m_sessionId", session);
            SetMember(View, "m_scene", scene);
            if (!ReferenceEquals(GetMember(Server, "m_udpSocket"), ServerSocket))
            {
                throw new InvalidOperationException("m_udpSocket was not set");
            }
            if (!ReferenceEquals(GetMember(View, "m_udpServer"), Server))
            {
                throw new InvalidOperationException("m_udpServer was not set");
            }
            if (!ReferenceEquals(GetMember(View, "m_udpClient"), Client))
            {
                throw new InvalidOperationException("m_udpClient was not set");
            }
            if (!ReferenceEquals(GetMember(View, "m_scene"), scene))
            {
                throw new InvalidOperationException("m_scene was not set");
            }
            if (!agent.Equals(GetMember(View, "m_agentId")))
            {
                throw new InvalidOperationException("m_agentId was not set");
            }
            if (!session.Equals(GetMember(View, "m_sessionId")))
            {
                throw new InvalidOperationException("m_sessionId was not set");
            }
        }

        /// Whether OnClientConnect subscribed the module: the event's
        /// compiler-generated backing field, since LLClientView.cs 77 declares a
        /// plain event, so the field carries the subscription list.
        public bool Subscribed => GetMember(View, "OnInstantMessage") != null;

        /// <summary>
        /// The client's outbox drain, in category order, through the server's own
        /// final send. `DequeueOutgoing` gates on throttle tokens a fresh bucket
        /// has none of, and the outboxes hold the packet regardless;
        /// ThrottleOutPacketType.Unknown is the category SendInstantMessage names
        /// at LLClientView.cs 1255, and SendPacketFinal is internal, so both are
        /// reached by reflection (the dwell oracle's Drain).
        /// </summary>
        public void Drain()
        {
            MethodInfo send = typeof(LLUDPServer).GetMethod(
                "SendPacketFinal", BindingFlags.Instance | BindingFlags.NonPublic);
            if (send is null)
            {
                throw new InvalidOperationException("SendPacketFinal was not found");
            }

            Array outboxes = (Array)GetMember(Client, "m_packetOutboxes");
            for (int category = 0; category < outboxes.Length; ++category)
            {
                if (outboxes.GetValue(category) is not object box)
                {
                    continue;
                }
                MethodInfo dequeue = box
                    .GetType()
                    .GetMethods(BindingFlags.Instance | BindingFlags.Public)
                    .FirstOrDefault(method => method.Name == "Dequeue" && method.GetParameters().Length == 1);
                if (dequeue is null)
                {
                    continue;
                }
                for (int attempt = 0; attempt < 256; ++attempt)
                {
                    object[] arguments = [null];
                    if (!(bool)dequeue.Invoke(box, arguments))
                    {
                        break;
                    }
                    send.Invoke(Server, arguments);
                }
            }
        }

        /// <summary>
        /// Drain the outboxes and collect the datagrams that arrive, stopping
        /// after `quietMilliseconds` of silence or at `budgetMilliseconds`. The
        /// first drain is what puts a synchronous delivery on the socket; a
        /// delivery the module's worker thread makes later arrives during the
        /// same loop, because the caller releases the presence gate first.
        /// </summary>
        public byte[][] Exchange(int quietMilliseconds, int budgetMilliseconds)
        {
            Drain();
            var received = new List<byte[]>();
            var watch = Stopwatch.StartNew();
            long last = 0;
            Listener.Client.ReceiveTimeout = 25;
            IPEndPoint from = new(IPAddress.Any, 0);
            while (watch.ElapsedMilliseconds < budgetMilliseconds)
            {
                try
                {
                    received.Add(Listener.Receive(ref from));
                    last = watch.ElapsedMilliseconds;
                }
                catch (SocketException)
                {
                    // A timeout, or the socket closing under the read. Either
                    // ends the wait once the quiet period has passed.
                }
                if (received.Count == 0)
                {
                    if (watch.ElapsedMilliseconds >= quietMilliseconds)
                    {
                        break;
                    }
                }
                else if (watch.ElapsedMilliseconds - last >= quietMilliseconds)
                {
                    break;
                }
            }
            return received.ToArray();
        }

        public void Dispose()
        {
            Listener.Dispose();
            ServerSocket.Dispose();
        }
    }

    /// <summary>
    /// Seat one agent in the fixture scene, the way a login would: a
    /// ScenePresence whose IsChildAgent is what the case names (1001) and whose
    /// ControllingClient is the view the message must reach (769), in the map
    /// Scene.GetScenePresence (5725-5728) reads. Both are public settable
    /// properties and MessageTransferModule's loop at 155-173 reads nothing else
    /// off the presence, so the object is allocated without running
    /// ScenePresence's constructor — which would need a local id, a
    /// LegacySitOffsets table, an AvatarAppearance and a user account service the
    /// bare FixtureScene does not have (the group-chat oracle's Seat).
    /// </summary>
    static void SeatPresence(FixtureScene scene, UUID agent, IClientAPI client, bool child)
    {
        ScenePresence presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        presence.IsChildAgent = child;
        presence.ControllingClient = client;
        Dictionary<UUID, ScenePresence> map =
            (Dictionary<UUID, ScenePresence>)PresenceMapField.GetValue(scene.SceneGraph);
        map[agent] = presence;
    }

    /// <summary>
    /// A bare Scene over a bare RegionInfo with its config handed in, as
    /// tools/dwell-oracle and tools/group-chat-oracle build one: Scene's
    /// constructor asks for the config through GetConfig, and nothing here reads
    /// a setting the rig has not set.
    /// </summary>
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// <summary>
    /// The DispatchProxy helper tools/dwell-oracle uses: every member arrives
    /// under its name, and the closure answers or throws by name, so a case that
    /// reaches a member the rig does not answer fails the run instead of
    /// answering something the pin would not.
    /// </summary>
    public class InputProxy : DispatchProxy
    {
        Func<string, object[], object> read;

        public static T For<T>(Func<string, object[], object> read)
            where T : class
        {
            T proxy = Create<T, InputProxy>();
            ((InputProxy)(object)proxy).read = read;
            return proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
    }

    // -------------------------------------------------------------- plumbing

    static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null && property.CanWrite)
            {
                property.SetValue(target, value);
                return;
            }
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    static object GetMember(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                return field.GetValue(target);
            }
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null)
            {
                return property.GetValue(target);
            }
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    static void Require(bool condition, string reason)
    {
        if (!condition)
        {
            throw new InvalidOperationException(reason);
        }
    }
}