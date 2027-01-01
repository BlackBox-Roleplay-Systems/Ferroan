// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q767 group notice oracle, extended by Q760 for group invitations.
// `generate` writes `fixtures/group-notices/group-notices.txt`; `verify`
// rebuilds the same text and compares it byte for byte, so a pin move moves the
// fixture instead of passing quietly. The closing evidence for the row compares
// against this compiled pinned C#, never a Ferroan round trip.
//
// What is recorded, and why each half is the pin's:
//
//   gate    GroupsModule.Initialise (61-92) over three shapes of the [Groups]
//           section's NoticesEnabled key, reading back the private field it
//           leaves (m_groupNoticesEnabled, declared at 55 with a default of
//           true, read at 87). The key is read after the Enabled and Module
//           gates at 72-83, so the module is fully enabled for all three rows
//           and the only difference between them is the key.
//   alerts  The four SendAgentAlertMessage literals of the GroupNotice branch
//           (427-533): 436 no membership, 442 no SendNotices, 482 an item from
//           another inventory, 491 an item without Copy and Transfer. Each is
//           driven through the real private OnInstantMessage (342) on the real
//           module over the real scene, and each one's alert is put on the wire
//           by the real LLClientView.SendAgentAlertMessage (3232-3243) -- which
//           prepends "/" to a non-modal alert that is not already prefixed
//           (3237-3238) -- and read back out of the received datagram by
//           Packet.BuildPacket, the decoder LLUDPServer itself uses. The
//           fixture therefore carries both the literal the module chose and the
//           bytes a viewer would have received.
//   silence Cases 2 and 3, and the four alert cases, record what did NOT
//           happen: no AddGroupNotice, no GetGroupMembers, no delivered instant
//           message, no datagram. The away list is GroupNoticeSender's, and its
//           workers are background tasks (GroupNoticeSender.cs 69), so the
//           recording IMessageTransferModule they would have been handed
//           (GroupsModule.cs 90 and 530-531) is polled rather than read once:
//           a message queued at 531 shows up there and nowhere else.
//   split   Case 4 records the Subject and Message the pin stored separately,
//           from the AddGroupNotice arguments (503-508), for a body with two
//           pipes: the split is at the first (446-451) and the second stays in
//           the message. Case 4 also records the rejoined message
//           CreateGroupNoticeIM later builds at 1175.
//   fanout  Case 5 records, per member in the order GetGroupMembers answered,
//           delivered or skipped and why, against the filter at 518. The sender
//           is listed as a member: the pin does not exclude the sender from its
//           own notice. MemberVisible is not part of the filter, and the row
//           that carries MemberVisible but not ReceiveNotices is skipped while
//           the row that carries neither is delivered, so the filter's shape is
//           witnessed rather than asserted.
//   im      Case 6 records every field of the GridInstantMessage the pin
//           delivered, as built by CreateGroupNoticeIM (1153-1207) and
//           retargeted at 522-523, and the datagram its real
//           LLClientView.SendInstantMessage (1167-1256) put on the wire.
//   bucket  Case 7 calls CreateGroupNoticeIM directly for both branches, so the
//           notice id is the rig's and every byte is literal, and measures
//           UUID.ToBytes(byte[], int) (1193) against the UUID's own textual
//           order and against System.Guid.ToByteArray(), which are three
//           different byte orders.
//   empty   Case 8 records the null-notice branch (1196-1204). Its timestamp is
//           the wall clock (1200), so it is recorded symbolically and bounded by
//           the run's own start and end seconds.
//   list    Cases 9 and 10 drive GroupNoticesListRequest (1024-1039) for a
//           requester who is not a member, and the real private static
//           LLClientView.HandleGroupNoticesListRequest (12135-12167), reading
//           the reply's fields back out of the received datagram. Three rows in
//           a descending-timestamp order make a sort visible, and the three
//           attachment identity fields ToGroupNoticeData drops
//           (GroupsExtendedData.cs 87-98) are named.
//   grid    Case 11 drives the real private OnGridInstantMessage (721-753) for
//           the two dialogs its switch at 740-751 takes, for a third dialog it
//           does not take, and for a target whose only presence is a child agent
//           or is deleted, against GetActiveRootClient (1466-1477).
//   accept  Case 12 records what the module passes to UpdateMembership
//           (960-966, the same agent string twice) and what the real
//           GroupsService UpdateMembership (865-882) writes through IGroupsData,
//           including the SameAgent guard at 868 and the absent membership at
//           875. The module runs no permission test and the service runs none;
//           each half's call list is the witness.
//   invite  Cases 13a-13d drive GroupsModule.InviteGroup (1408-1456) and the
//           real private static LLClientView.HandleInviteGroupRequest
//           (12247-12260) over it: the invite stored at 1425, the message
//           1428-1451 builds, and the datagram its real
//           LLClientView.SendInstantMessage (1167-1256) put on the wire for an
//           invitee who is an active root, so OutgoingInstantMessage's local
//           branch (1660-1664) runs. The two refusals that store nothing are
//           recorded beside it: no group record at 1416-1420, and a service
//           that answers false at 1425.
//   dialogs Cases 14a-14f drive the real private OnInstantMessage (342) for the
//           two dialogs its invitation arm at 358-421 takes and for the three
//           it does not: an accept whose add took, an accept whose add was
//           refused and the alert 385 raises, a decline, an invite id no row
//           names, a row belonging to another agent, and dialog 3 itself. The
//           accept's invitee is a child agent, so GetActiveRootClient
//           (1466-1477) answers null at 404 and at 1660 alike and the
//           added-member message takes the transfer branch at 1666-1673; the
//           fixture README names what that leaves unrecorded.
//
// The rig runs the pin's real Initialise, AddRegion and RegionLoaded over a
// bare FixtureScene, so the pin itself sets m_groupData from the scene; no
// private field of the module is written by the rig. The reflection into the
// pin is over members it declares private (OnInstantMessage,
// OnGridInstantMessage, HandleGroupNoticesListRequest,
// HandleInviteGroupRequest), over the private field the gate cases read back
// and over LLClientView.m_GroupsModule, which case 13d writes because the
// handler is static and takes the module from the view, and over SceneGraph's
// presence map, which the rig writes the way SceneGraph.cs 743 writes it.
//
// Four values the rig chooses and the pin therefore cannot decide, recorded
// as rig_* so a reader can tell them from the pin's:
//
//   the notice id. UUID.Random() at 453 has no seed, so cases 4, 5 and 6 record
//   whether the id the pin stored, the id it fanned out and the id the delivered
//   message carries are the SAME id, and never the id itself. Cases 7 and 8 call
//   CreateGroupNoticeIM with an id the rig chose, so their records are literal.
//   the invite id. UUID.Random() at 1423 has no seed either, so case 13a
//   records whether the id the pin stored, the id the stored message names and
//   the id on the wire are the SAME id, and never the id itself. Cases
//   14a-14f store their row under an id the rig chose, so their records are
//   literal.
//   the held attachment copy. HoldNoticeAttachment mints its own id (694), so
//   the rig's inventory answers AddItem false and the pin's own `?? item`
//   fallback at 501 keeps the rig's item. Case 6 records that AddItem was asked
//   for and that the stored item is the sender's, which is the whole of what the
//   pin decides there.
//   the bucket prefix. OnInstantMessage drops fifteen bytes at 465
//   (Substring(15)) and nothing in the pin builds a prefix, so its content is
//   not witnessable; the rig uses fifteen 0x41 bytes, records them, and the
//   decode depends only on the length the pin fixes.
//
// The attachment's asset type is a rig input too, taken from a named member of
// the OpenMetaverse assembly's AssetType enum rather than typed as a number.

using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;
using OpenSim.Data;
using OpenSim.Framework;
using OpenSim.Groups;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
// Both namespaces name a RegionInfo; the pin's is the one the scene reads (the
// tools/dwell-oracle alias, for the same collision).
using RegionInfo = OpenSim.Framework.RegionInfo;
// The pin's own alias, GroupsModule.cs:37: the permission test at 487 reads
// OpenSim.Framework.PermissionMask, not the identically named OpenMetaverse
// one, and so does this recording.
using PermissionMask = OpenSim.Framework.PermissionMask;
// The LLUDPClient's token bucket, as tools/dwell-oracle aliases it.
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.GroupNoticesOracle;

public static class Program
{
    const string Fixture = "group-notices.txt";
    const string Tool = "group-notices";

    // ------------------------------------------------------------- fixed ids

    // Every id in this recording is of the rig's own choosing, so two
    // generations agree byte for byte. The one id the pin mints itself is the
    // notice id (UUID.Random() at 453), which is never recorded literally.
    static readonly UUID Sender = UUID.Parse("76700001-0000-4000-8000-000000000001");
    static readonly UUID Group = UUID.Parse("76700002-0000-4000-8000-000000000001");
    static readonly UUID RegionId = UUID.Parse("76700003-0000-4000-8000-000000000001");
    static readonly UUID Session = UUID.Parse("76700004-0000-4000-8000-000000000001");
    static readonly UUID Item = UUID.Parse("76700005-0000-4000-8000-000000000001");
    static readonly UUID Foreign = UUID.Parse("76700006-0000-4000-8000-000000000001");
    static readonly UUID MemberA = UUID.Parse("76700007-0000-4000-8000-000000000001");
    static readonly UUID MemberB = UUID.Parse("76700007-0000-4000-8000-000000000002");
    static readonly UUID MemberC = UUID.Parse("76700007-0000-4000-8000-000000000003");
    static readonly UUID MemberD = UUID.Parse("76700007-0000-4000-8000-000000000004");
    static readonly UUID ChildOnly = UUID.Parse("76700008-0000-4000-8000-000000000001");
    static readonly UUID DeletedOne = UUID.Parse("76700009-0000-4000-8000-000000000001");
    static readonly UUID NonMember = UUID.Parse("7670000A-0000-4000-8000-000000000001");
    static readonly UUID UnknownNotice = UUID.Parse("7670000B-0000-4000-8000-000000000001");
    static readonly UUID ChosenNotice = UUID.Parse("7670000C-0000-4000-8000-000000000001");
    static readonly UUID ListedNewest = UUID.Parse("7670000D-0000-4000-8000-000000000001");
    static readonly UUID ListedMiddle = UUID.Parse("7670000D-0000-4000-8000-000000000002");
    static readonly UUID ListedOldest = UUID.Parse("7670000D-0000-4000-8000-000000000003");
    // Q771 (P5.29) adds two, both of them folders of the recipient's own. The
    // first is the one a viewer names in an accept's bucket, which 548-558 reads
    // and 577 hands GiveInventoryItem as the copy's folder; the second is what
    // 628's GetFolderForType answers and 639 moves the attachment into. Neither
    // is the group's notice folder, whose id is the group's and which 691 builds.
    static readonly UUID RecipientFolder = UUID.Parse("7670000E-0000-4000-8000-000000000001");
    static readonly UUID TrashFolder = UUID.Parse("7670000F-0000-4000-8000-000000000001");

    static readonly UUID Role = UUID.Parse("76000001-0000-4000-8000-000000000001");
    static readonly UUID ChosenInvite = UUID.Parse("76000002-0000-4000-8000-000000000001");
    static readonly UUID OtherInvite = UUID.Parse("76000002-0000-4000-8000-000000000002");

    // The Q760 rows (P5.26) take their three agents from the ones the rig
    // already registers, because which presence shape an invitee has is the
    // whole of what distinguishes the cases. Sender invites: it is a root, and
    // GroupsModule.cs 1412 reads its name. MemberA is invited and is a root,
    // so OutgoingInstantMessage (1656-1674) takes the first branch at 1660-1664
    // and the invite message reaches MemberA's socket. ChildOnly is the
    // invitee of the accept cases: 1471 rejects a child agent, so
    // GetActiveRootClient answers null both at 403 and at 404, the message
    // takes the second branch at 1666-1673 and the group data update at 407 is
    // never reached. That is the pin's own shape for a message whose recipient
    // is not on this region as a root, and the comment at 1668-1669 says so.
    static readonly UUID Inviter = Sender;
    static readonly UUID InviteeRoot = MemberA;
    static readonly UUID InviteeChild = ChildOnly;

    // The group's stored name, which 1442 puts in the invite text, and the name
    // IUserManagement answers for the inviter at 1412, which is the {0} of the
    // same format string. Both are rig inputs: the real service mints neither.
    const string GroupName = "Fixture Group One";
    const string InviterName = "Ann Inviter";

    // The sender's display name, the group's stored notice timestamp, the
    // attachment's name, the rig's fifteen-byte bucket prefix, and the
    // attachment's asset type. The timestamp is a fixed Unix second because the
    // pin's connector stands in for the groups service and the real one mints
    // it from the clock; a wall-clock value here would make the fixture differ
    // on every run. The asset type is a named member of the assembly's enum,
    // measured below, not a typed number.
    const string FromName = "Ann Noticegiver";
    const uint StoredTimestamp = 1767225600;
    const string AttachmentName = "Notice Attachment One";
    const string ItemName = "Notice Attachment One";
    // The two folders Q771's dialogs read. The names are the rig's: 691 builds the
    // group's own folder from the pin's own constant, which is recorded below and
    // not chosen here, and 628's trash folder is whatever the service answers.
    const string RecipientFolderName = "Notice Destination";
    const string TrashFolderName = "Recipient Trash";
    const string Body = "Subject One|Message";
    static readonly byte[] BucketPrefix = Encoding.ASCII.GetBytes("AAAAAAAAAAAAAAA");
    static readonly byte AttachmentAssetType = (byte)OpenMetaverse.AssetType.Notecard;
    static readonly string AttachmentAssetTypeName =
        Enum.GetName(typeof(OpenMetaverse.AssetType), OpenMetaverse.AssetType.Notecard);

    // ---------------------------------------------------------- pin members

    static readonly FieldInfo NoticesEnabledField =
        typeof(GroupsModule).GetField("m_groupNoticesEnabled", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("GroupsModule has no m_groupNoticesEnabled");

    static readonly FieldInfo SenderField =
        typeof(GroupsModule).GetField("m_noticeSender", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("GroupsModule has no m_noticeSender");

    static readonly MethodInfo OnInstantMessage =
        typeof(GroupsModule).GetMethod("OnInstantMessage", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("GroupsModule has no private OnInstantMessage");

    static readonly MethodInfo OnGridInstantMessage =
        typeof(GroupsModule).GetMethod("OnGridInstantMessage", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("GroupsModule has no private OnGridInstantMessage");

    static readonly MethodInfo HandleGroupNoticesListRequest =
        typeof(LLClientView).GetMethod("HandleGroupNoticesListRequest", BindingFlags.Static | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("LLClientView has no private static HandleGroupNoticesListRequest");

    // The (349) handler, LLClientView.cs 12247-12260, registered at 8700 beside
    // the two notice handlers. It is private static over an LLClientView and a
    // Packet, like the one case 10 drives.
    static readonly MethodInfo HandleInviteGroupRequest =
        typeof(LLClientView).GetMethod("HandleInviteGroupRequest", BindingFlags.Static | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("LLClientView has no private static HandleInviteGroupRequest");

    // ------------------------------------------------------------------ main

    public static int Main(string[] args)
    {
        // The recording is defined at the invariant culture, as
        // tools/group-chat-oracle forces: every recorded string here is ASCII,
        // and the forcing keeps a host locale out of the fixture.
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: GroupNoticesOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine(Tool + ": " + mismatch);
            return 2;
        }

        // The argument is resolved once, before the working directory moves,
        // as tools/group-chat-oracle notes.
        string directory = Path.GetFullPath(args[1]);
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        Directory.CreateDirectory(directory);

        List<string> lines;
        try
        {
            lines = Build(args[3]);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(Tool + ": " + error);
            return 1;
        }

        string text = string.Join("\n", lines) + "\n";
        int cases = lines.Count(line => line.StartsWith("case ", StringComparison.Ordinal));
        string path = Path.Combine(directory, Fixture);

        if (args[0] == "generate")
        {
            // Explicit LF and no byte order mark, as tools/dialog-bytes-oracle
            // writes: the fixture is text, and a platform newline or a BOM
            // would make two machines' fixtures differ.
            using var writer = new StreamWriter(
                File.Open(path, FileMode.Create, FileAccess.Write, FileShare.Read),
                new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
            writer.Write(text);
            Console.WriteLine($"{Tool}: {cases} cases, {text.Length} bytes");
            return 0;
        }

        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"{Tool}: missing fixture {path}");
            return 1;
        }
        if (File.ReadAllText(path).ReplaceLineEndings("\n") != text)
        {
            Console.Error.WriteLine(Tool + ": fixture differs from the pinned observation");
            return 1;
        }
        Console.WriteLine($"{Tool}: {cases} cases match at {args[3]}");
        return 0;
    }

    // ------------------------------------------------------ revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is. The three bindings --
    /// the assembly's FerroanRef metadata, the pin docs/REFERENCES.md records
    /// through tools/oracle-pins, and that checkout's own HEAD -- are the
    /// tools/group-chat-oracle pattern: a manual run cannot write a fixture
    /// under a pin it was not built at.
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

    // ----------------------------------------------------------------- build

    static List<string> Build(string revision)
    {
        var body = new List<string>();

        AddGateCases(body);
        using var rig = new Rig();
        AddAlertCases(body, rig);
        using var disabled = new Rig(noticesEnabled: false);
        AddDisabledCase(body, disabled);
        AddSplitCase(body, rig);
        AddFanOutCase(body, rig);
        AddDeliveredMessageCase(body, rig);
        AddBucketCases(body, rig);
        AddEmptyMessageCase(body, rig);
        AddListCases(body, rig);
        AddGridCases(body, rig);
        AddAcceptNoticesCases(body, rig);
        AddInviteCases(body, rig);
        AddDialogCases(body, rig);

        // Q771 (P5.29) last, and in the order its row gives the three packets:
        // the send whose hold takes, the accept, the decline.
        AddAttachmentCases(body, rig);

        int cases = body.Count(line => line.StartsWith("case ", StringComparison.Ordinal));
        var head = new List<string>();
        AddHeader(head, revision, cases);
        AddEnvironment(head, cases);
        head.AddRange(body);
        return head;
    }

    static void AddHeader(List<string> lines, string revision, int cases)
    {
        lines.Add("# Q767 group notices -- the pinned C# behaviour, recorded byte for byte.");
        lines.Add("#");
        lines.Add($"# Pin:         OpenSim-Tranquillity {revision} (docs/REFERENCES.md)");
        lines.Add("# Oracle:      tools/group-notices-oracle");
        lines.Add("# Regenerate:  cargo xtask group-notices generate");
        lines.Add("# Verify:      cargo xtask group-notices verify");
        lines.Add("#");
        lines.Add("# One block per recorded behaviour. `in` lines are what the rig handed the");
        lines.Add("# pin; `out` lines are what the pin produced, in the order the block was");
        lines.Add("# read. Every observed string, count and byte here comes from the pin or");
        lines.Add("# from the OpenMetaverse assembly; the values the rig chose as inputs appear");
        lines.Add("# only on `in` lines and in the env and rig blocks.");
        lines.Add("#");
        lines.Add("# UUIDs are the pin's own lowercase dashed form. Byte arrays are uppercase");
        lines.Add("# hex with no separator, and `-` is an empty or null array. 1 and 0 are true");
        lines.Add("# and false. `(empty)` is an empty or null string.");
        lines.Add("#");
        lines.Add("# A line is `key=value` and the value runs to end of line, so a `|` or an `=`");
        lines.Add("# inside one is literal: `body=Subject One|Message` and the rejoined message");
        lines.Add("# below parse without escaping. Split on the FIRST `=` only.");
        lines.Add("#");
        lines.Add("# Two values are not pinnable and are recorded as relations, not numbers --");
        lines.Add("# the way fixtures/physics-sit/responses.txt:12 records a randomly allocated");
        lines.Add("# LocalId. (1) The notice id GroupsModule.cs:453 mints with UUID.Random(),");
        lines.Add("# which the package gives no way to seed: it is masked out of every datagram");
        lines.Add("# and every imSessionID, and the mask records where it was.");
        lines.Add("# (2) The timestamp the empty-message branch stamps at 1200 off the wall");
        lines.Add("# clock: this oracle proves it against the run window and records nothing.");
        lines.Add("#");
        lines.Add("# Every wire_ datagram is hex as the client's socket received it, and every");
        lines.Add("# wire_N_* field below it is that datagram read back through the pin's own");
        lines.Add("# Packet.BuildPacket, so the fields are a second reading and not a restating.");
        lines.Add("# One part of a datagram is not pinnable: LLUDPServer.SendPacketFinal assigns");
        lines.Add("# each client's sequence number at Data[1..4] big-endian (1124-1127), so it");
        lines.Add("# counts the packets that client has already sent. header_sequence_at_1 says");
        lines.Add("# the number instead of hiding it. Compare a datagram after masking");
        lines.Add("# datagram_masked_at..+datagram_masked_length and after normalising it.");
        lines.Add("#");
        lines.Add("# header_at_0 is the whole header, and the pin states its layout in two places:");
        lines.Add("# LLClientView.cs 1258-1263's GenericMessageHeader writes flags, a four-byte");
        lines.Add("# sequence, one extra byte and then 0xff 0xff followed by the two-byte");
        lines.Add("# big-endian id, and LLUDPServer.cs 1190-1200 sizes it from Data[5] plus that");
        lines.Add("# FF FF test -- base 7, or 8, or 10 when both marker bytes are there, which is");
        lines.Add("# the form every datagram here carries. packet_id_at_8 is those two bytes.");
        lines.Add("#");
        lines.Add($"# {cases} cases.");
    }

    static void AddEnvironment(List<string> lines, int cases)
    {
        lines.Add($"env openmetaverse={typeof(UUID).Assembly.GetName().Version}");
        lines.Add($"env module_name={new GroupsModule().Name}");
        lines.Add($"env group_notices_enabled_default={B(NoticesEnabledDefault())}");
        lines.Add($"env count_cases={cases}");

        // The powers and dialogs the filter and the switch read, measured from
        // the assembly rather than typed: GroupsModule.cs 440 (SendNotices),
        // 518 (ReceiveNotices) and 740-751 (the dialogs).
        lines.Add($"env power_send_notices={U64((ulong)GroupPowers.SendNotices)}");
        lines.Add($"env power_receive_notices={U64((ulong)GroupPowers.ReceiveNotices)}");
        lines.Add($"env power_member_visible={U64((ulong)GroupPowers.MemberVisible)}");
        lines.Add($"env permission_transfer={U64((ulong)PermissionMask.Transfer)}");
        lines.Add($"env permission_copy={U64((ulong)PermissionMask.Copy)}");
        lines.Add($"env dialog_group_invitation={(int)InstantMessageDialog.GroupInvitation}");
        lines.Add($"env dialog_group_notice={(int)InstantMessageDialog.GroupNotice}");
        lines.Add($"env dialog_group_notice_inventory_accepted={(int)InstantMessageDialog.GroupNoticeInventoryAccepted}");
        lines.Add($"env dialog_group_notice_inventory_declined={(int)InstantMessageDialog.GroupNoticeInventoryDeclined}");
        lines.Add($"env dialog_group_notice_requested={(int)InstantMessageDialog.GroupNoticeRequested}");
        // The two dialogs the invite arm at GroupsModule.cs 358 tests for, and
        // the one the added-member message carries at 395. 358 compares against
        // the numbers and against nothing else, so a Ferroan decode that took a
        // third dialog as an answer would diverge here rather than pass.
        lines.Add($"env dialog_group_invitation_accept={(int)InstantMessageDialog.GroupInvitationAccept}");
        lines.Add($"env dialog_group_invitation_decline={(int)InstantMessageDialog.GroupInvitationDecline}");
        lines.Add($"env dialog_message_box={(int)InstantMessageDialog.MessageBox}");
        // GroupsModule.cs 728 compares against the literal 210, not against an
        // enum member, so the recording names it as the pin's own literal. That
        // dialog takes HandleEjectNotice (658-674) and returns before the switch
        // at 740, so no case here drives it.
        lines.Add("env eject_notice_dialog_literal=210");

        // Q771's two folder types, measured from the assembly rather than typed:
        // 691 builds the group's notice folder as FolderType.None and 628 asks for
        // FolderType.Trash, and Ferroan's two constants are these numbers.
        lines.Add($"env folder_type_none={(short)FolderType.None}");
        lines.Add($"env folder_type_trash={(short)FolderType.Trash}");
        // 552's `new UUID(im.binaryBucket, 0)` measured against the bytes
        // `ToBytes` writes, from the assembly and not from an assumption: a
        // viewer's accept bucket and the group id 1193 puts in a delivered one are
        // the same sixteen bytes read the same way, and case 7a's own
        // `tobytes_is_the_textual_order` is the witness for the writer's half.
        lines.Add($"env uuid_bytes_zero_is_the_textual_order={B(new UUID(TextualBytes(Group), 0).Equals(Group))}");

        // The bucket layout CreateGroupNoticeIM (1180-1193) writes and
        // OnInstantMessage (458-471) reads, all three offsets from the pin.
        lines.Add("env bucket_attachment_flag_offset=0");
        lines.Add("env bucket_asset_type_offset=1");
        lines.Add("env bucket_group_id_offset=2");
        lines.Add("env bucket_name_offset=18");
        lines.Add("env bucket_plain_length=19");
        lines.Add($"env bucket_prefix_length={BucketPrefix.Length}");
        lines.Add($"env bucket_prefix_hex={Hex(BucketPrefix)}");

        // The rig's own inputs, so a reader can tell them from the pin's.
        lines.Add($"rig group={Group}");
        lines.Add($"rig sender={Sender}");
        lines.Add($"rig session={Session}");
        lines.Add($"rig region={RegionId}");
        lines.Add($"rig item={Item}");
        // Q771's two folders, both of them the recipient's own: the one an accept's
        // bucket names and the one a decline's GetFolderForType answers.
        lines.Add($"rig recipient_folder={RecipientFolder}");
        lines.Add($"rig recipient_folder_name={RecipientFolderName}");
        lines.Add($"rig trash_folder={TrashFolder}");
        lines.Add($"rig trash_folder_name={TrashFolderName}");
        lines.Add($"rig foreign={Foreign}");
        lines.Add($"rig non_member={NonMember}");
        lines.Add($"rig unknown_notice={UnknownNotice}");
        lines.Add($"rig chosen_notice={ChosenNotice}");
        lines.Add($"rig from_name={FromName}");
        lines.Add($"rig stored_timestamp={StoredTimestamp}");
        lines.Add($"rig attachment_name={AttachmentName}");
        lines.Add($"rig item_name={ItemName}");
        lines.Add($"rig body={Body}");
        lines.Add($"rig asset_type_name={AttachmentAssetTypeName}");
        lines.Add($"rig asset_type_value={AttachmentAssetType}");
        // The Q760 rows' inputs: the role the invite names, the group's stored
        // name, the name IUserManagement answers for the inviter at 1412, and
        // the invite id the rig stores for the accept and decline cases. The
        // pin mints its own id at 1423 for the invite cases, and that one is
        // masked in the datagram rather than chosen. The presence shape of each
        // invitee is a per-case input and is recorded on that case's `in` line.
        lines.Add($"rig role={Role}");
        lines.Add($"rig group_name={GroupName}");
        lines.Add($"rig inviter_name={InviterName}");
        lines.Add($"rig chosen_invite={ChosenInvite}");
        lines.Add($"rig other_invite={OtherInvite}");
    }

    static bool NoticesEnabledDefault()
    {
        // Read from the pin's own field default before any configuration
        // reaches it, so the env line witnesses 55 rather than restating it.
        var probe = new GroupsModule();
        return (bool)NoticesEnabledField.GetValue(probe);
    }

    // ------------------------------------------------------- case 0, the gate

    static void AddGateCases(List<string> lines)
    {
        AddGateCase(lines, "0a", "gate-notices-enabled-unset", null);
        AddGateCase(lines, "0b", "gate-notices-enabled-false", false);
        AddGateCase(lines, "0c", "gate-notices-enabled-true", true);
    }

    /// <summary>
    /// One shape of the [Groups] section's NoticesEnabled key, and the private
    /// field Initialise (87) leaves behind. The module is fully enabled for all
    /// three -- Enabled and Module are set from the pin's own Name -- so the
    /// only difference between the rows is the key.
    /// </summary>
    static void AddGateCase(List<string> lines, string id, string name, bool? configured)
    {
        var module = new GroupsModule();
        var config = new IniConfigSource();
        IConfig groups = config.AddConfig("Groups");
        groups.Set("Enabled", "true");
        groups.Set("Module", module.Name);
        if (configured is bool value)
        {
            groups.Set("NoticesEnabled", value ? "true" : "false");
        }

        module.Initialise(config);
        bool enabled = (bool)NoticesEnabledField.GetValue(module);
        bool declares = module is IGroupsModule;
        var sender = SenderField.GetValue(module) as GroupNoticeSender;

        lines.Add($"case {id} {name}");
        lines.Add($"in  enabled=true module={module.Name} notices_enabled_key={(configured is bool v ? (v ? "true" : "false") : "unset")}");
        lines.Add($"out m_group_notices_enabled={B(enabled)}");
        lines.Add($"out declares_IGroupsModule={B(declares)}");
        lines.Add($"out notice_sender_created={B(sender != null)}");
        sender?.Dispose();
    }

    // -------------------------------------------------- case 1, the four alerts

    static void AddAlertCases(List<string> lines, Rig rig)
    {
        // 1a: GetAgentGroupMembership answers null, so 434-437 fires.
        rig.Reset();
        rig.Connector.Membership = null;
        lines.Add("case 1a alert-not-a-member");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body={Body} bucket=-");
        lines.Add("in  membership=null send_notices=none");
        RecordNotice(lines, rig, rig.RunNotice(Body));

        // 1b: a member whose GroupPowers carry no SendNotices, so 440-443
        // fires. Same connector call as 1a; the alert is what separates them.
        rig.Reset();
        rig.Connector.Membership = Membership(Group, 0UL);
        lines.Add("case 1b alert-no-send-notices");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body={Body} bucket=-");
        lines.Add("in  membership=present group_powers=0");
        RecordNotice(lines, rig, rig.RunNotice(Body));

        // 1c: the bucket names an owner who is not the sender, so 479-483
        // fires before GetItem is ever asked -- which is what the empty
        // inventory_calls line witnesses.
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);
        byte[] foreignBucket = AttachmentBucket(Item, Foreign);
        lines.Add("case 1c alert-foreign-inventory-item");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body={Body} bucket={Hex(foreignBucket)}");
        lines.Add($"in  bucket_item_id={Item} bucket_owner_id={Foreign} sender={Sender}");
        RecordNotice(lines, rig, rig.RunNotice(Body, foreignBucket));

        // 1d: the item is the sender's but lacks Copy, so 486-492 fires and
        // GetItem is asked. The pin's own grammar is kept verbatim, broken as
        // it is ("Item must be have").
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);
        rig.Inventory.Item = ItemWithPermissions((uint)PermissionMask.Transfer);
        byte[] ownBucket = AttachmentBucket(Item, Sender);
        lines.Add("case 1d alert-item-lacks-rights");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body={Body} bucket={Hex(ownBucket)}");
        lines.Add($"in  bucket_item_id={Item} bucket_owner_id={Sender} item_current_permissions={U64((ulong)PermissionMask.Transfer)} item_lacks_copy={B((rig.Inventory.Item.CurrentPermissions & (uint)PermissionMask.Copy) == 0)}");
        RecordNotice(lines, rig, rig.RunNotice(Body, ownBucket));
    }

    /// <summary>
    /// One notice case's observation: what the module asked of the connector
    /// and the inventory, what it stored, what it delivered, and the datagrams
    /// its real LLClientViews put on the wire.
    /// </summary>
    static void RecordNotice(List<string> lines, Rig rig, GridInstantMessage[] delivered)
    {
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out membership_read={B(rig.Connector.Calls.Contains("GetAgentGroupMembership"))}");
        lines.Add($"out member_list_read={B(rig.Connector.Calls.Contains("GetGroupMembers"))}");
        lines.Add($"out inventory_calls={Join(rig.Inventory.Calls)}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        lines.Add($"out notice_stored={rig.Connector.Records.Count}");
        lines.Add($"out delivered={delivered.Length}");
        WriteWire(lines, rig);
    }

    /// <summary>
    /// Every client's recorded datagrams, in agent-id order, each read back
    /// through the pin's own decoder. <paramref name="mintedInvite"/> is the id
    /// GroupsModule.cs 1423 minted with UUID.Random() in this case, which -- like
    /// the notice id at 453 -- has no seed and so is masked rather than pinned;
    /// passing it masks it instead of the notice id, and the case records which
    /// of the two was masked.
    /// </summary>
    static void WriteWire(List<string> lines, Rig rig, UUID? mintedInvite = null)
    {
        UUID? minted = mintedInvite ?? MintedNoticeId(rig);
        string maskedWhat = mintedInvite is UUID
            ? "the invite id UUID.Random() minted at GroupsModule.cs 1423"
            : "the notice id UUID.Random() minted at GroupsModule.cs 453";
        string mintedLabel = mintedInvite is UUID ? "invite" : "notice";
        int index = 0;
        foreach (ClientRig client in rig.OrderedClients)
        {
            foreach ((string literal, bool modal) alert in client.Alerts)
            {
                // The literal is what the module handed SendAgentAlertMessage;
                // the datagram below is what a viewer received, which
                // LLClientView.cs 3237-3238 prefixes with "/" for a non-modal
                // alert that is not already prefixed. Both are recorded, so
                // the rule is witnessed rather than asserted.
                lines.Add($"out alert_to_agent={client.AgentId}");
                lines.Add($"out alert_literal={alert.literal}");
                lines.Add($"out alert_modal={B(alert.modal)}");
            }
            foreach (byte[] datagram in client.Wire)
            {
                lines.Add($"out wire_{index}_to_agent={client.AgentId}");
                if (minted is UUID id)
                {
                    string masked = MaskDatagram(datagram, id, out List<int> at);
                    lines.Add($"out wire_{index}_datagram={masked}");
                    lines.Add($"out wire_{index}_datagram_masked_at={Join(at.Select(offset => offset.ToString(CultureInfo.InvariantCulture)))}");
                    lines.Add($"out wire_{index}_datagram_masked_length=16");
                    lines.Add($"out wire_{index}_datagram_masked_what={maskedWhat}");
                }
                else if (rig.WireHexUnpinnable is string why)
                {
                    lines.Add($"out wire_{index}_datagram=-");
                    lines.Add($"out wire_{index}_datagram_not_recorded={why}");
                    // LLClientView.cs 2916 sets `Header.Zerocoded`, so the packet
                    // is compressed before it is queued and its size is a function
                    // of the runs of zero inside it: an id minted at random
                    // compresses differently on every run, and so does a
                    // CreationDate stamped off the clock. The length goes with the
                    // hex rather than being recorded beside it.
                    lines.Add($"out wire_{index}_length_is_not_pinnable=zerocoded");
                }
                else
                {
                    lines.Add($"out wire_{index}_datagram={Hex(datagram)}");
                }
                if (rig.WireHexUnpinnable is null)
                {
                    lines.Add($"out wire_{index}_length={datagram.Length}");
                }
                // The header the pin's own receive side sizes, read back here
                // rather than described: LLUDPServer.cs 1090 reads Data[0] as
                // flags, 1124-1127 writes the per-client sequence at Data[1..4]
                // big-endian, and 1190-1200 sizes the header from Data[5] plus
                // the FF FF test at Data[6..7] (base 7, or 8, or 10).
                string sequence = datagram.Length >= 5 ? U64(SequenceAt(datagram)) : "-";
                lines.Add($"out wire_{index}_header_at_0={Hex(Take(datagram, 0, Math.Min(10, datagram.Length)))}");
                lines.Add($"out wire_{index}_header_sequence_at_1={sequence}");
                lines.Add($"out wire_{index}_header_extra_length_at_5={(datagram.Length >= 6 ? U64(datagram[5]) : "-")}");
                lines.Add($"out wire_{index}_packet_id_at_8={(datagram.Length >= 10 ? Convert.ToHexString(Take(datagram, 8, 2)) : "-")}");
                if (!TryDecode(datagram, out Packet decoded, out string reason))
                {
                    lines.Add($"out wire_{index}_decoded=0");
                    lines.Add($"out wire_{index}_decode_note={reason}");
                    ++index;
                    continue;
                }
                lines.Add($"out wire_{index}_decoded=1");
                lines.Add($"out wire_{index}_packet={decoded.GetType().Name}");
                switch (decoded)
                {
                    case AgentAlertMessagePacket alert:
                        lines.Add($"out wire_{index}_alert_agent_id={alert.AgentData.AgentID}");
                        lines.Add($"out wire_{index}_alert_message={Hex(alert.AlertData.Message)}");
                        lines.Add($"out wire_{index}_alert_message_text={Text(alert.AlertData.Message)}");
                        lines.Add($"out wire_{index}_alert_modal={B(alert.AlertData.Modal)}");
                        // The rule, witnessed rather than asserted: the datagram's
                        // text is one of this client's recorded literals with
                        // LLClientView.cs 3237-3238's "/" in front. Set-wide, so
                        // the line is present for every client however many
                        // alerts it took.
                        lines.Add($"out wire_{index}_alert_message_is_a_recorded_literal_slash_prefixed={B(client.Alerts.Any(a => Text(alert.AlertData.Message) == "/" + a.Text))}");
                        break;
                    case GroupNoticesListReplyPacket reply:
                        WriteListReply(lines, index, reply);
                        break;
                    case ImprovedInstantMessagePacket instant:
                        WriteInstantMessage(lines, index, instant, minted, mintedLabel);
                        break;
                    case UpdateCreateInventoryItemPacket create:
                        WriteCreateUpdate(lines, rig, index, create);
                        break;
                    default:
                        lines.Add($"out wire_{index}_fields=unhandled");
                        break;
                }
                ++index;
            }
        }
        if (index == 0)
        {
            lines.Add("out wire_datagrams=0");
        }
    }

    static void WriteListReply(List<string> lines, int index, GroupNoticesListReplyPacket reply)
    {
        lines.Add($"out wire_{index}_reply_agent_id={reply.AgentData.AgentID}");
        lines.Add($"out wire_{index}_reply_group_id={reply.AgentData.GroupID}");
        lines.Add($"out wire_{index}_reply_rows={reply.Data?.Length ?? 0}");
        for (int row = 0; row < (reply.Data?.Length ?? 0); ++row)
        {
            GroupNoticesListReplyPacket.DataBlock data = reply.Data[row];
            lines.Add($"out wire_{index}_row{row}_notice_id={data.NoticeID}");
            lines.Add($"out wire_{index}_row{row}_timestamp={data.Timestamp}");
            lines.Add($"out wire_{index}_row{row}_from_name={Hex(data.FromName)}");
            lines.Add($"out wire_{index}_row{row}_from_name_text={Text(data.FromName)}");
            lines.Add($"out wire_{index}_row{row}_subject={Hex(data.Subject)}");
            lines.Add($"out wire_{index}_row{row}_subject_text={Text(data.Subject)}");
            lines.Add($"out wire_{index}_row{row}_has_attachment={B(data.HasAttachment)}");
            lines.Add($"out wire_{index}_row{row}_asset_type={data.AssetType}");
        }
    }

    /// <summary>
    /// The improved instant message off the wire, read back through the pin's
    /// own decoder. SendInstantMessage hand-writes this packet at
    /// LLClientView.cs 1167-1256 rather than serialising one, so the datagram
    /// here is a second, independent reading of the same message.
    /// <paramref name="minted"/> is the id the module minted itself and
    /// <paramref name="mintedLabel"/> names which one that is, so the relation
    /// line says whether it was the notice id (453) or the invite id (1423).
    /// </summary>
    static void WriteInstantMessage(List<string> lines, int index, ImprovedInstantMessagePacket im, UUID? minted, string mintedLabel = "notice")
    {
        lines.Add($"out wire_{index}_im_agent_id={im.AgentData.AgentID}");
        lines.Add($"out wire_{index}_im_to_agent_id={im.MessageBlock.ToAgentID}");
        lines.Add($"out wire_{index}_im_from_group={B(im.MessageBlock.FromGroup)}");
        lines.Add($"out wire_{index}_im_dialog={im.MessageBlock.Dialog}");
        lines.Add($"out wire_{index}_im_offline={im.MessageBlock.Offline}");
        if (minted is UUID id && im.MessageBlock.ID.Equals(id))
        {
            // The id the fan-out or the invite minted, which the datagram masks.
            // Recorded as the relation, as fixtures/physics-sit/responses.txt
            // records a randomly allocated LocalId.
            lines.Add($"out wire_{index}_im_session_id_is_the_minted_{mintedLabel}_id=1");
        }
        else
        {
            lines.Add($"out wire_{index}_im_session_id={im.MessageBlock.ID}");
        }
        lines.Add($"out wire_{index}_im_parent_estate_id={im.MessageBlock.ParentEstateID}");
        lines.Add($"out wire_{index}_im_region_id={im.MessageBlock.RegionID}");
        lines.Add($"out wire_{index}_im_position={Position(im.MessageBlock.Position)}");
        lines.Add($"out wire_{index}_im_timestamp={im.MessageBlock.Timestamp}");
        lines.Add($"out wire_{index}_im_from_agent_name={Hex(im.MessageBlock.FromAgentName)}");
        lines.Add($"out wire_{index}_im_from_agent_name_text={Text(im.MessageBlock.FromAgentName)}");
        lines.Add($"out wire_{index}_im_message={Hex(im.MessageBlock.Message)}");
        lines.Add($"out wire_{index}_im_message_text={Text(im.MessageBlock.Message)}");
        lines.Add($"out wire_{index}_im_binary_bucket={Hex(im.MessageBlock.BinaryBucket)}");
    }

    /// <summary>
    /// The create-update off the wire, read back through the pin's own decoder.
    /// LLClientView.cs 2867-2918 builds this packet and 2917 queues it, so every
    /// field below is the pin's own serialisation of the item 586 or 647 handed
    /// it, and not a restating of the item the rig built. Q771's two dialogs end
    /// here, and this packet is the whole of what a viewer reads back from either.
    ///
    /// <para>
    /// Four fields are relations and not values in a case that carries them: an
    /// accept's copy has an id <c>UUID.Random()</c> minted (Scene.Inventory.cs
    /// 1254) and the CRC <c>LLClientView.cs</c> 2908-2915 computes over it, and
    /// both dialogs' item has a <c>CreationDate</c> that <c>InventoryItemBase</c>'s
    /// own constructor stamped off the clock. <c>rig.MintedItemId</c> and
    /// <c>rig.WallClockCreationDate</c> are those cases' markers, and
    /// <c>rig.WireHexUnpinnable</c> says why the datagram's hex is not recorded for
    /// them either.
    /// </para>
    /// </summary>
    static void WriteCreateUpdate(List<string> lines, Rig rig, int index, UpdateCreateInventoryItemPacket create)
    {
        lines.Add($"out wire_{index}_cu_agent_id={create.AgentData.AgentID}");
        lines.Add($"out wire_{index}_cu_sim_approved={B(create.AgentData.SimApproved)}");
        lines.Add($"out wire_{index}_cu_transaction_id={create.AgentData.TransactionID}");
        lines.Add($"out wire_{index}_cu_rows={create.InventoryData?.Length ?? 0}");
        for (int row = 0; row < (create.InventoryData?.Length ?? 0); ++row)
        {
            UpdateCreateInventoryItemPacket.InventoryDataBlock data = create.InventoryData[row];
            string prefix = $"out wire_{index}_cu_row{row}_";
            if (!rig.MintedItemId)
            {
                lines.Add($"{prefix}item_id={data.ItemID}");
            }
            else
            {
                InventoryItemBase handed = rig.Inventory.Added.Count == 0
                    ? null
                    : rig.Inventory.Added[^1];
                lines.Add($"{prefix}item_id_is_the_item_the_service_was_handed={B(handed is not null && handed.ID.Equals(data.ItemID))}");
                lines.Add($"{prefix}crc_is_covered_by_that_id_and_is_not_pinnable=1");
            }
            lines.Add($"{prefix}asset_id={data.AssetID}");
            lines.Add($"{prefix}creator_id={data.CreatorID}");
            lines.Add($"{prefix}base_mask={data.BaseMask}");
            lines.Add($"{prefix}description={Hex(data.Description)}");
            lines.Add($"{prefix}description_text={Text(data.Description)}");
            lines.Add($"{prefix}everyone_mask={data.EveryoneMask}");
            lines.Add($"{prefix}folder_id={data.FolderID}");
            lines.Add($"{prefix}inv_type={data.InvType}");
            lines.Add($"{prefix}name={Hex(data.Name)}");
            lines.Add($"{prefix}name_text={Text(data.Name)}");
            lines.Add($"{prefix}next_owner_mask={data.NextOwnerMask}");
            lines.Add($"{prefix}owner_id={data.OwnerID}");
            lines.Add($"{prefix}owner_mask={data.OwnerMask}");
            lines.Add($"{prefix}type={data.Type}");
            lines.Add($"{prefix}callback_id={data.CallbackID}");
            lines.Add($"{prefix}group_id={data.GroupID}");
            lines.Add($"{prefix}group_owned={B(data.GroupOwned)}");
            lines.Add($"{prefix}group_mask={data.GroupMask}");
            lines.Add($"{prefix}flags={data.Flags}");
            lines.Add($"{prefix}sale_price={data.SalePrice}");
            lines.Add($"{prefix}sale_type={data.SaleType}");
            if (rig.WallClockCreationDate)
            {
                lines.Add($"{prefix}creation_date_is_unix_seconds_now=1");
            }
            else
            {
                lines.Add($"{prefix}creation_date={data.CreationDate}");
            }
        }
    }

    // ------------------------------------------------ case 2, notices disabled

    static void AddDisabledCase(List<string> lines, Rig rig)
    {
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)(GroupPowers.SendNotices | GroupPowers.ReceiveNotices));
        foreach (UUID member in new[] { Sender, MemberA, MemberB, MemberC, MemberD })
        {
            rig.Connector.Members.Add(Member(member, true, AllPowers()));
        }

        lines.Add("case 2 notices-disabled");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body={Body} bucket=-");
        lines.Add("in  notices_enabled_key=false membership=present send_notices=yes members=5");
        RecordNotice(lines, rig, rig.RunNotice(Body));
    }

    // --------------------------------------------- cases 3 and 4, the split

    static void AddSplitCase(List<string> lines, Rig rig)
    {
        // Case 3: no '|' in the body, so 446-448 returns before UUID.Random()
        // and before AddGroupNotice. The membership read at 433 still happens,
        // which is what tells this case apart from case 2.
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);
        lines.Add("case 3 body-without-pipe");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body=Hello World bucket=-");
        lines.Add("in  membership=present send_notices=yes");
        RecordNotice(lines, rig, rig.RunNotice("Hello World"));

        // Case 4: the split is at the FIRST '|' (446), so the second stays in
        // the message. Both halves are read back from the arguments the pin
        // passed AddGroupNotice (503-508), and the stored pair is what
        // CreateGroupNoticeIM later rejoins at 1175.
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);
        rig.Connector.Members.Add(Member(MemberA, true, (ulong)GroupPowers.ReceiveNotices));
        lines.Add("case 4 split-at-first-pipe");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} from_agent_name={FromName} body=Subject One|Message|still message bucket=-");
        lines.Add("in  membership=present send_notices=yes members=1");
        GridInstantMessage[] delivered = rig.RunNotice("Subject One|Message|still message");
        RecordNotice(lines, rig, delivered);

        Require(rig.Connector.Records.Count == 1, "case 4: the pin did not store exactly one notice");
        NoticeRig.Notice stored = rig.Connector.Records[0];
        lines.Add($"out stored_requesting_agent={stored.RequestingAgent}");
        lines.Add($"out stored_group_id={stored.GroupID}");
        lines.Add($"out stored_from_name={Empty(stored.FromName)}");
        lines.Add($"out stored_subject={Empty(stored.Subject)}");
        lines.Add($"out stored_message={Empty(stored.Message)}");
        lines.Add($"out stored_has_attachment={B(stored.HasAttachment)}");
        lines.Add($"out stored_attachment_type={stored.AttachmentType}");
        lines.Add($"out stored_attachment_name={Empty(stored.AttachmentName)}");
        lines.Add($"out stored_attachment_item_id={stored.AttachmentItemID}");
        lines.Add($"out stored_attachment_owner_id={Empty(stored.AttachmentOwnerID)}");
        lines.Add($"out subject_stops_at_first_pipe={B(stored.Subject == "Subject One")}");
        lines.Add($"out message_keeps_second_pipe={B(stored.Message == "Message|still message")}");
        Require(delivered.Length == 1, "case 4: the pin did not deliver exactly one notice");
        lines.Add($"out delivered_notice_id_is_stored_notice_id={B(delivered[0].imSessionID.Equals(stored.NoticeID.Guid))}");
        lines.Add($"out rejoined_message={Empty(delivered[0].message)}");
        lines.Add($"out rejoined_is_subject_pipe_message={B(delivered[0].message == stored.Subject + "|" + stored.Message)}");
    }

    // ------------------------------------------------------- case 5, the fan-out

    static void AddFanOutCase(List<string> lines, Rig rig)
    {
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);

        // The five members, in the order the rig's connector answers them. The
        // sender is last: the pin does not exclude the sender from its own
        // notice (515-529), so a real group's sender is delivered to as well.
        // MemberC carries MemberVisible but not ReceiveNotices and is skipped,
        // and MemberD carries ReceiveNotices but not MemberVisible and is
        // delivered, so the two rows together show that ReceiveNotices is the
        // only power the filter at 518 reads and MemberVisible is not part of
        // it in either direction.
        rig.Connector.Members.AddRange(new[]
        {
            Member(MemberA, true, AllPowers()),
            Member(MemberB, false, AllPowers()),
            Member(MemberC, true, (ulong)(GroupPowers.SendNotices | GroupPowers.MemberVisible)),
            Member(MemberD, true, (ulong)(GroupPowers.SendNotices | GroupPowers.ReceiveNotices)),
            Member(Sender, true, (ulong)(GroupPowers.SendNotices | GroupPowers.ReceiveNotices)),
        });

        lines.Add("case 5 fan-out-filter");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} body={Body} bucket=-");
        lines.Add($"in  membership=present send_notices=yes members={rig.Connector.Members.Count}");
        GridInstantMessage[] delivered = rig.RunNotice(Body);
        RecordNotice(lines, rig, delivered);

        int index = 0;
        foreach (GroupMembersData member in rig.Connector.Members)
        {
            bool got = delivered.Any(im => im.toAgentID.Equals(member.AgentID.Guid));
            string verdict = !member.AcceptNotices
                ? "skipped_accept_notices_false"
                : (member.AgentPowers & (ulong)GroupPowers.ReceiveNotices) == 0
                    ? "skipped_agent_powers_lack_receive_notices"
                    : got ? "delivered" : "not_delivered";
            lines.Add($"out member_{index}_agent_id={member.AgentID}");
            lines.Add($"out member_{index}_accept_notices={B(member.AcceptNotices)}");
            lines.Add($"out member_{index}_agent_powers={U64(member.AgentPowers)}");
            lines.Add($"out member_{index}_has_receive_notices={B((member.AgentPowers & (ulong)GroupPowers.ReceiveNotices) != 0)}");
            lines.Add($"out member_{index}_presence={rig.Describe(member.AgentID)}");
            lines.Add($"out member_{index}_delivered={B(got)}");
            lines.Add($"out member_{index}_verdict={verdict}");
            ++index;
        }
        lines.Add($"out delivered_order={string.Join(",", delivered.Select(im => im.toAgentID.ToString()))}");
        lines.Add($"out delivered_set_is_the_filter_passing_set={B(Set(delivered.Select(im => im.toAgentID.ToString())).SequenceEqual(Set(rig.Connector.Members.Where(Receives).Select(m => m.AgentID.ToString()))))}");
        lines.Add($"out every_filter_passing_member_has_a_root_presence={B(rig.Connector.Members.Where(Receives).All(m => rig.Describe(m.AgentID) == "root"))}");
    }

    /// <summary>
    /// Ordinal-sorted agent strings, so a set comparison is
    /// order-insensitive. It goes through the string form because the two
    /// sides are not the same type -- GridInstantMessage.toAgentID is a
    /// Guid and GroupMembersData.AgentID is a UUID -- and neither can be
    /// handed a StringComparer.
    /// </summary>
    static string[] Set(IEnumerable<string> agents) =>
        agents.OrderBy(text => text, StringComparer.Ordinal).ToArray();

    static bool Receives(GroupMembersData member) =>
        member.AcceptNotices && (member.AgentPowers & (ulong)GroupPowers.ReceiveNotices) != 0;

    // ------------------------------------------- cases 6 and 7, message and bucket

    static void AddDeliveredMessageCase(List<string> lines, Rig rig)
    {
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);
        rig.Connector.Members.Add(Member(MemberA, true, (ulong)GroupPowers.ReceiveNotices));
        rig.Inventory.Item = ItemWithPermissions((uint)(PermissionMask.Transfer | PermissionMask.Copy));
        byte[] bucket = AttachmentBucket(Item, Sender);

        lines.Add("case 6 delivered-instant-message");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} from_agent_name={FromName}");
        lines.Add($"in  body={Body} bucket={Hex(bucket)}");
        lines.Add($"in  attachment_owner_id={Sender} item_current_permissions={U64((ulong)(PermissionMask.Transfer | PermissionMask.Copy))} members=1");
        GridInstantMessage[] delivered = rig.RunNotice(Body, bucket);
        Require(delivered.Length == 1, "case 6: the pin did not deliver exactly one notice");
        GridInstantMessage im = delivered[0];
        Require(rig.Connector.Records.Count == 1, "case 6: the pin did not store exactly one notice");
        NoticeRig.Notice stored = rig.Connector.Records[0];

        lines.Add($"out im_to_agent_id={im.toAgentID}");
        lines.Add($"out im_to_agent_id_is_the_member={B(im.toAgentID.Equals(MemberA.Guid))}");
        lines.Add($"out im_dialog={im.dialog}");
        lines.Add($"out im_dialog_is_group_notice={B(im.dialog == (byte)InstantMessageDialog.GroupNotice)}");
        lines.Add($"out im_from_group={B(im.fromGroup)}");
        lines.Add($"out im_offline={im.offline}");
        lines.Add($"out im_parent_estate_id={im.ParentEstateID}");
        lines.Add($"out im_position={Position(im.Position)}");
        lines.Add($"out im_region_id={im.RegionID}");
        lines.Add($"out im_from_agent_id={im.fromAgentID}");
        lines.Add($"out im_from_agent_id_is_the_group={B(im.fromAgentID.Equals(Group.Guid))}");
        lines.Add($"out im_from_agent_id_is_not_the_sender={B(!im.fromAgentID.Equals(Sender.Guid))}");
        lines.Add($"out im_timestamp={im.timestamp}");
        lines.Add($"out im_timestamp_is_the_stored_timestamp={B(im.timestamp == stored.Timestamp)}");
        lines.Add($"out im_from_agent_name={Empty(im.fromAgentName)}");
        lines.Add($"out im_from_agent_name_is_the_stored_from_name={B(im.fromAgentName == stored.FromName)}");
        lines.Add($"out im_message={Empty(im.message)}");
        lines.Add($"out im_message_is_the_stored_pair={B(im.message == stored.Subject + "|" + stored.Message)}");
        lines.Add($"out im_binary_bucket={Hex(im.binaryBucket)}");
        lines.Add($"out im_binary_bucket_length={im.binaryBucket?.Length ?? 0}");
        lines.Add($"out im_im_session_id_is_the_stored_notice_id={B(im.imSessionID.Equals(stored.NoticeID.Guid))}");
        lines.Add($"out stored_has_attachment={B(stored.HasAttachment)}");
        lines.Add($"out stored_attachment_type={stored.AttachmentType}");
        lines.Add($"out stored_attachment_name={Empty(stored.AttachmentName)}");
        lines.Add($"out stored_attachment_item_id={stored.AttachmentItemID}");
        lines.Add($"out stored_attachment_owner_id={Empty(stored.AttachmentOwnerID)}");
        lines.Add($"out attachment_hold_attempted={B(rig.Inventory.Calls.Contains("AddItem"))}");
        lines.Add($"out stored_item_is_the_sender_item={B(stored.AttachmentItemID.Equals(Item))}");
        lines.Add($"out get_group_notice_requests={Join(rig.Connector.Noticed)}");

        RecordNotice(lines, rig, delivered);
    }

    static void AddBucketCases(List<string> lines, Rig rig)
    {
        // Case 7 calls CreateGroupNoticeIM (1153-1207) directly, so the notice
        // id is the rig's and every byte is literal. Both branches of the
        // bucket, and the three byte orders UUID.ToBytes can be compared with.
        rig.Reset();
        rig.Connector.Notices.Add(new NoticeRig.Notice
        {
            RequestingAgent = Sender.ToString(),
            GroupID = Group,
            NoticeID = ChosenNotice,
            FromName = FromName,
            Subject = "Subject One",
            Message = "Message|still message",
            HasAttachment = true,
            AttachmentType = AttachmentAssetType,
            AttachmentName = AttachmentName,
            AttachmentItemID = Item,
            AttachmentOwnerID = Sender.ToString(),
            Timestamp = StoredTimestamp,
        });

        GridInstantMessage withAttachment = rig.Module.CreateGroupNoticeIM(
            Sender, ChosenNotice, (byte)InstantMessageDialog.GroupNotice);
        lines.Add("case 7a bucket-with-attachment");
        lines.Add($"in  agent={Sender} notice_id={ChosenNotice} dialog={(int)InstantMessageDialog.GroupNotice}");
        lines.Add($"in  has_attachment=1 attachment_type={AttachmentAssetType} attachment_name={AttachmentName} group={Group} subject=Subject One message=Message|still message timestamp={StoredTimestamp}");
        WriteMessage(lines, "with", withAttachment);
        byte[] bucket = withAttachment.binaryBucket;
        int nameLength = Encoding.UTF8.GetBytes(AttachmentName).Length;
        lines.Add($"out bucket_length={bucket.Length}");
        lines.Add($"out bucket_length_is_19_plus_name_utf8={B(bucket.Length == 19 + nameLength)}");
        lines.Add($"out bucket_name_utf8_length={nameLength}");
        lines.Add($"out bucket_0={bucket[0]}");
        lines.Add($"out bucket_1={bucket[1]}");
        lines.Add($"out bucket_1_is_the_attachment_type={B(bucket[1] == AttachmentAssetType)}");
        lines.Add($"out bucket_name_at_18={Hex(Take(bucket, 18, nameLength))}");
        lines.Add($"out bucket_name_at_18_text={Text(Take(bucket, 18, nameLength))}");
        lines.Add($"out bucket_trailing_byte_is_zero={B(bucket[bucket.Length - 1] == 0)}");
        WriteGroupIdOrder(lines, bucket, Group);

        rig.Connector.Notices[0].HasAttachment = false;
        rig.Connector.Notices[0].AttachmentType = 0;
        rig.Connector.Notices[0].AttachmentName = null;
        GridInstantMessage withoutAttachment = rig.Module.CreateGroupNoticeIM(
            Sender, ChosenNotice, (byte)InstantMessageDialog.GroupNotice);
        lines.Add("case 7b bucket-without-attachment");
        lines.Add($"in  agent={Sender} notice_id={ChosenNotice} dialog={(int)InstantMessageDialog.GroupNotice}");
        lines.Add($"in  has_attachment=0 group={Group} subject=Subject One message=Message|still message timestamp={StoredTimestamp}");
        WriteMessage(lines, "without", withoutAttachment);
        byte[] plain = withoutAttachment.binaryBucket;
        lines.Add($"out bucket_length={plain.Length}");
        lines.Add($"out bucket_length_is_19={B(plain.Length == 19)}");
        lines.Add($"out bucket_0={plain[0]}");
        lines.Add($"out bucket_1={plain[1]}");
        lines.Add($"out bucket_18={plain[18]}");
        lines.Add($"out bucket_all_zero_except_the_group_id={B(AllZeroExcept(plain))}");
        WriteGroupIdOrder(lines, plain, Group);
    }

    static void AddEmptyMessageCase(List<string> lines, Rig rig)
    {
        rig.Reset();
        // The connector holds no notice under this id, so GetGroupNotice
        // (1169) answers null and 1196-1204 composes the empty message.
        //
        // 1200 stamps it with Util.UnixTimeSinceEpoch(), a wall clock value no
        // fixture can pin. The window around the call is proved here with
        // Require and never recorded: tools/physics-sit-oracle records 3750's
        // randomly allocated LocalId as a relation rather than a number for the
        // same reason ("Scene allocates LocalIds from a random start",
        // Scene.cs 870), and fixtures/physics-sit/responses.txt:12 carries it.
        long before = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        GridInstantMessage msg = rig.Module.CreateGroupNoticeIM(
            Sender, UnknownNotice, (byte)InstantMessageDialog.GroupNotice);
        long after = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        Require(msg.timestamp >= (uint)before && msg.timestamp <= (uint)after,
            "case 8: timestamp falls outside the run window");

        lines.Add("case 8 empty-message-branch");
        lines.Add($"in  agent={Sender} notice_id={UnknownNotice} dialog={(int)InstantMessageDialog.GroupNotice}");
        lines.Add("in  connector_holds_notice=0");
        WriteMessage(lines, "empty", msg, pinTimestamp: false);
        lines.Add("out timestamp_source=Util.UnixTimeSinceEpoch()");
        lines.Add("out timestamp_is_not_recorded=wall clock, checked against the run window by this oracle");
        lines.Add($"out timestamp_is_not_the_stored_one={B(msg.timestamp != StoredTimestamp)}");
        lines.Add($"out timestamp_is_not_zero={B(msg.timestamp != 0)}");
        lines.Add($"out from_agent_id_is_zero={B(msg.fromAgentID.Equals(UUID.Zero.Guid))}");
        lines.Add($"out from_agent_name_is_empty={B(msg.fromAgentName == string.Empty)}");
        lines.Add($"out message_is_empty={B(msg.message == string.Empty)}");
        lines.Add($"out binary_bucket_is_empty={B(msg.binaryBucket != null && msg.binaryBucket.Length == 0)}");
        lines.Add($"out get_group_notice_requests={Join(rig.Connector.Noticed)}");
        Require(msg.fromAgentName == string.Empty, "case 8: fromAgentName is not empty");
        Require(msg.message == string.Empty, "case 8: message is not empty");
        Require(msg.binaryBucket != null && msg.binaryBucket.Length == 0, "case 8: binaryBucket is not empty");
        Require(msg.fromAgentID.Equals(UUID.Zero.Guid), "case 8: fromAgentID is not UUID.Zero");
    }

    /// <summary>
    /// <see cref="GridInstantMessage"/>'s fields as <c>CreateGroupNoticeIM</c>
    /// (1153-1207) leaves them. <paramref name="pinTimestamp"/> is false only
    /// for case 8, whose timestamp comes off the wall clock (1200) and so
    /// cannot be a fixture line.
    /// </summary>
    static void WriteMessage(List<string> lines, string prefix, GridInstantMessage im, bool pinTimestamp = true)
    {
        lines.Add($"out {prefix}_im_session_id={im.imSessionID}");
        WriteMessageFields(lines, prefix, im, pinTimestamp);
    }

    /// <summary>
    /// WriteMessage with the one field the pin minted itself masked.
    /// GroupsModule.cs 1434 puts the UUID.Random() invite id of 1423 in
    /// imSessionID, and that id has no seed -- the same reason the notice id at
    /// 453 is masked out of every datagram -- so the line records the relation
    /// instead and the datagram carries the mask. Every other field of the
    /// invite message is literal.
    /// </summary>
    static void WriteInviteMessage(List<string> lines, string prefix, GridInstantMessage im, UUID? minted)
    {
        lines.Add(minted is UUID id && im.imSessionID == id.Guid
            ? $"out {prefix}_im_session_id_is_the_minted_invite_id=1"
            : $"out {prefix}_im_session_id={im.imSessionID}");
        WriteMessageFields(lines, prefix, im, pinTimestamp: true);
    }

    static void WriteMessageFields(List<string> lines, string prefix, GridInstantMessage im, bool pinTimestamp)
    {
        lines.Add($"out {prefix}_to_agent_id={im.toAgentID}");
        lines.Add($"out {prefix}_dialog={im.dialog}");
        lines.Add($"out {prefix}_from_group={B(im.fromGroup)}");
        lines.Add($"out {prefix}_offline={im.offline}");
        lines.Add($"out {prefix}_parent_estate_id={im.ParentEstateID}");
        lines.Add($"out {prefix}_position={Position(im.Position)}");
        lines.Add($"out {prefix}_region_id={im.RegionID}");
        lines.Add($"out {prefix}_from_agent_id={im.fromAgentID}");
        lines.Add(pinTimestamp
            ? $"out {prefix}_timestamp={im.timestamp}"
            : $"out {prefix}_timestamp=(not recorded)");
        lines.Add($"out {prefix}_from_agent_name={Empty(im.fromAgentName)}");
        lines.Add($"out {prefix}_message={Empty(im.message)}");
        lines.Add($"out {prefix}_binary_bucket={Hex(im.binaryBucket)}");
        lines.Add($"out {prefix}_binary_bucket_length={im.binaryBucket?.Length ?? 0}");
    }

    /// <summary>
    /// The group id the pin wrote at bucket offset 2 (1193), against the two
    /// byte orders it is not: the UUID's own textual order and
    /// <see cref="Guid.ToByteArray"/>'s mixed-endian form. A pin or package
    /// move that changed <c>UUID.ToBytes</c> to either of those moves this
    /// row instead of passing quietly.
    /// </summary>
    static void WriteGroupIdOrder(List<string> lines, byte[] bucket, UUID group)
    {
        string written = Convert.ToHexString(Take(bucket, 2, 16));
        string textual = TextualOrder(group);
        string mixed = Convert.ToHexString(group.Guid.ToByteArray());
        lines.Add($"out group_id_at_2={written}");
        lines.Add($"out uuid_textual_order={textual}");
        lines.Add($"out guid_tobytearray={mixed}");
        lines.Add($"out tobytes_is_the_textual_order={B(written == textual)}");
        lines.Add($"out tobytes_is_guid_tobytearray={B(written == mixed)}");
        lines.Add($"out textual_and_guid_forms_differ={B(textual != mixed)}");
    }

    static string TextualOrder(UUID group)
    {
        // The UUID's canonical text read as the bytes it spells, dashes
        // removed: the order the pin's ToBytes writes it in, if it writes the
        // string's own order at all. The rig reads the pin's string, it does
        // not reimplement the writer.
        string text = group.ToString().Replace("-", string.Empty, StringComparison.Ordinal);
        var bytes = new byte[text.Length / 2];
        for (int index = 0; index < bytes.Length; ++index)
        {
            bytes[index] = Convert.ToByte(text.Substring(index * 2, 2), 16);
        }
        return Convert.ToHexString(bytes);
    }

    // ------------------------------------------------------ cases 9 and 10, list

    static void AddListCases(List<string> lines, Rig rig)
    {
        rig.Reset();
        // Three rows whose timestamps descend, in the order the connector
        // answers them. GroupsService.GetGroupNotices (907-922) sorts nothing
        // and caps nothing, so a sort or a cap in the pin would reorder or
        // truncate these and the order rows would move.
        rig.Connector.Listed.Add(ListedNotice(ListedNewest, 1767225603, "Newest One", true));
        rig.Connector.Listed.Add(ListedNotice(ListedMiddle, 1767225602, "Middle One", false));
        rig.Connector.Listed.Add(ListedNotice(ListedOldest, 1767225601, "Oldest One", true));

        // Case 9: the module's own list request, for a requester who is not a
        // member. GroupNoticesListRequest (1024-1039) carries the pin's own
        // ToDo at 1028 and no gate, so the rows come back; the connector's
        // call list holds GetGroupNotices and no membership read, which is the
        // witness that no gate ran.
        GroupNoticeData[] rows = rig.Module.GroupNoticesListRequest(rig.Client(NonMember).Proxy, Group);
        lines.Add("case 9 list-request-not-a-member");
        lines.Add($"in  requester={NonMember} group={Group} rows_provided={rig.Connector.Listed.Count}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out membership_read={B(rig.Connector.Calls.Contains("GetAgentGroupMembership"))}");
        lines.Add($"out rows_returned={rows.Length}");
        for (int index = 0; index < rows.Length; ++index)
        {
            lines.Add($"out row{index}_notice_id={rows[index].NoticeID}");
            lines.Add($"out row{index}_timestamp={rows[index].Timestamp}");
            lines.Add($"out row{index}_from_name={Empty(rows[index].FromName)}");
            lines.Add($"out row{index}_subject={Empty(rows[index].Subject)}");
            lines.Add($"out row{index}_has_attachment={B(rows[index].HasAttachment)}");
            lines.Add($"out row{index}_asset_type={rows[index].AssetType}");
        }
        lines.Add($"out order_is_the_connector_order={B(rows.Select(r => r.NoticeID).SequenceEqual(rig.Connector.Listed.Select(n => n.NoticeID)))}");
        lines.Add($"out rows_are_not_truncated={B(rows.Length == rig.Connector.Listed.Count)}");
        lines.Add("out dropped_attachment_fields=AttachmentName,AttachmentItemID,AttachmentOwnerID");

        // Case 10: the same list through the real LLClientView handler, which
        // builds the reply the handler table dispatches to. The view's own id
        // is the non-member's, so AgentData.AgentID witnesses that the reply
        // goes to the requester and not to the group.
        LLClientView view = rig.Client(NonMember).Harness.View;
        SetMember(view, "m_GroupsModule", rig.Module);
        var request = new GroupNoticesListRequestPacket();
        request.AgentData.AgentID = NonMember;
        request.AgentData.SessionID = Session;
        request.Data.GroupID = Group;
        HandleGroupNoticesListRequest.Invoke(null, new object[] { view, request });
        List<byte[]> datagrams = rig.Client(NonMember).Harness.Drain();
        Require(datagrams.Count == 1, $"case 10: the handler answered with {datagrams.Count} datagrams");

        lines.Add("case 10 list-reply-fields");
        lines.Add($"in  requester={NonMember} group={Group} request_group_id={Group} rows_provided={rig.Connector.Listed.Count}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out membership_read={B(rig.Connector.Calls.Contains("GetAgentGroupMembership"))}");
        lines.Add($"out wire_datagram={Hex(datagrams[0])}");
        lines.Add($"out wire_length={datagrams[0].Length}");
        Require(TryDecode(datagrams[0], out Packet decoded, out string reason),
            $"case 10: the datagram did not decode ({reason})");
        Require(decoded is GroupNoticesListReplyPacket,
            $"case 10: the datagram decoded to {decoded.GetType().Name}");
        WriteListReply(lines, 0, (GroupNoticesListReplyPacket)decoded);
        GroupNoticesListReplyPacket reply = (GroupNoticesListReplyPacket)decoded;
        lines.Add($"out reply_rows_in_the_connector_order={B(reply.Data.Select(d => d.NoticeID).SequenceEqual(rig.Connector.Listed.Select(n => n.NoticeID)))}");
        lines.Add($"out reply_rows_are_not_truncated={B(reply.Data.Length == rig.Connector.Listed.Count)}");
        lines.Add($"out reply_agent_id_is_the_requester={B(reply.AgentData.AgentID.Equals(NonMember))}");
        lines.Add($"out reply_group_id_is_the_echo={B(reply.AgentData.GroupID.Equals(Group))}");
        for (int index = 0; index < rows.Length && index < reply.Data.Length; ++index)
        {
            lines.Add($"out row{index}_from_name_round_tripped={B(Text(reply.Data[index].FromName) == rows[index].FromName)}");
            lines.Add($"out row{index}_subject_round_tripped={B(Text(reply.Data[index].Subject) == rows[index].Subject)}");
            lines.Add($"out row{index}_from_name_matches_string_to_bytes_256={B(reply.Data[index].FromName.Length == Util.StringToBytes256(rows[index].FromName).Length)}");
            lines.Add($"out row{index}_subject_matches_string_to_bytes_256={B(reply.Data[index].Subject.Length == Util.StringToBytes256(rows[index].Subject).Length)}");
        }
    }

    // ------------------------------------------------------- case 11, the grid path

    static void AddGridCases(List<string> lines, Rig rig)
    {
        AddGridCase(lines, rig, "11a", "grid-group-notice-forwarded",
            (byte)InstantMessageDialog.GroupNotice, MemberA);
        AddGridCase(lines, rig, "11b", "grid-group-invitation-forwarded",
            (byte)InstantMessageDialog.GroupInvitation, MemberB);
        AddGridCase(lines, rig, "11c", "grid-other-dialog-not-forwarded",
            (byte)InstantMessageDialog.GroupNoticeInventoryAccepted, MemberC);
        AddGridCase(lines, rig, "11d", "grid-child-agent-not-chosen",
            (byte)InstantMessageDialog.GroupNotice, ChildOnly);
        AddGridCase(lines, rig, "11e", "grid-deleted-presence-not-chosen",
            (byte)InstantMessageDialog.GroupNotice, DeletedOne);
    }

    /// <summary>
    /// One fromGroup grid message driven through the real private
    /// OnGridInstantMessage (721-753). The handler calls OnInstantMessage with
    /// a null client first (735), which returns at 347, so nothing the notice
    /// branch does is recorded here; then the switch at 740-751 decides whether
    /// GetActiveRootClient's answer is handed SendInstantMessage.
    /// </summary>
    static void AddGridCase(List<string> lines, Rig rig, string id, string name, byte dialog, UUID target)
    {
        rig.Reset();
        var msg = new GridInstantMessage
        {
            dialog = dialog,
            fromGroup = true,
            fromAgentID = Group.Guid,
            toAgentID = target.Guid,
            fromAgentName = FromName,
            message = Body,
            imSessionID = UUID.Zero.Guid,
            timestamp = StoredTimestamp,
            offline = 1,
            binaryBucket = Array.Empty<byte>(),
        };
        OnGridInstantMessage.Invoke(rig.Module, new object[] { msg });
        rig.DrainAll();

        ClientRig client = rig.Client(target);
        lines.Add($"case {id} {name}");
        lines.Add($"in  dialog={dialog} from_group=1 from_agent={Group} to_agent={target}");
        lines.Add($"in  target_presence={rig.Describe(target)}");
        lines.Add($"out module_sent={B(client.InstantMessages.Count > 0)}");
        lines.Add($"out send_count={client.InstantMessages.Count}");
        if (client.InstantMessages.Count > 0)
        {
            GridInstantMessage sent = client.InstantMessages[0];
            lines.Add($"out sent_dialog={sent.dialog}");
            lines.Add($"out sent_to_agent_id={sent.toAgentID}");
            lines.Add($"out sent_from_group={B(sent.fromGroup)}");
            lines.Add($"out sent_im_session_id={sent.imSessionID}");
            lines.Add($"out sent_message={Empty(sent.message)}");
            lines.Add($"out sent_is_the_same_object={B(ReferenceEquals(sent, msg))}");
        }
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out notice_stored={rig.Connector.Records.Count}");
        WriteWire(lines, rig);
    }

    // ----------------------------------------------- case 12, accept notices

    static void AddAcceptNoticesCases(List<string> lines, Rig rig)
    {
        // 12a: what the module passes. SetGroupAcceptNotices (960-966) hands
        // GetRequestingAgentIDStr(remoteClient) to BOTH agent arguments, so the
        // service's SameAgent guard can never fire from this path, and the
        // module runs no permission test of its own -- the connector's call
        // list holds UpdateMembership and nothing else.
        rig.Reset();
        rig.Module.SetGroupAcceptNotices(rig.Client(Sender).Proxy, Group, true, false);
        lines.Add("case 12a module-passes-the-same-agent-twice");
        lines.Add($"in  requester={Sender} group={Group} accept_notices=1 list_in_profile=0");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out membership_read={B(rig.Connector.Calls.Contains("GetAgentGroupMembership"))}");
        lines.Add($"out membership_updates={rig.Connector.Updates.Count}");
        foreach (string update in rig.Connector.Updates)
        {
            lines.Add($"out update={update}");
        }
        Require(rig.Connector.Updates.Count == 1, "case 12a: the module did not call UpdateMembership once");
        lines.Add($"out both_agent_arguments_are_the_requester={B(rig.Connector.Updates[0].StartsWith($"requesting_agent={Sender} agent={Sender}"))}");

        // 12b, 12c and 12d: the service half, over an uninitialized
        // GroupsService whose IGroupsData the rig records. UpdateMembership
        // (865-882) has no power check; its only guards are SameAgent (868)
        // and the absent membership (875), and the database's call list is the
        // witness that no third read happened.
        AddServiceWrite(lines, "12b", "service-ordinary-write", Sender.ToString(), Sender.ToString(), true, false, true);
        AddServiceWrite(lines, "12c", "service-same-agent-mismatch", Sender.ToString(), Foreign.ToString(), true, false, true);
        AddServiceWrite(lines, "12d", "service-membership-absent", Sender.ToString(), Sender.ToString(), true, false, false);
    }

    static void AddServiceWrite(List<string> lines, string id, string name, string requesting, string agent,
        bool acceptNotices, bool listInProfile, bool membershipPresent)
    {
        var data = new GroupDataRig();
        if (membershipPresent)
        {
            data.Member = new MembershipData
            {
                GroupID = Group,
                PrincipalID = agent,
                Data = new Dictionary<string, string>(StringComparer.Ordinal)
                {
                    ["AcceptNotices"] = "0",
                    ["ListInProfile"] = "0",
                    ["SelectedRoleID"] = UUID.Zero.ToString(),
                },
            };
        }

        var service = (GroupsService)RuntimeHelpers.GetUninitializedObject(typeof(GroupsService));
        SetMember(service, "m_Database", data.Proxy());
        service.UpdateMembership(requesting, agent, Group, acceptNotices, listInProfile);

        lines.Add($"case {id} {name}");
        lines.Add($"in  requesting_agent={requesting} agent={agent} group={Group} accept_notices={B(acceptNotices)} list_in_profile={B(listInProfile)} membership_present={B(membershipPresent)}");
        lines.Add($"out database_calls={Join(data.Calls)}");
        lines.Add($"out database_reads={Join(data.Reads)}");
        lines.Add($"out same_agent={B(string.Equals(requesting, agent, StringComparison.OrdinalIgnoreCase))}");
        lines.Add($"out wrote={B(data.Stored.Count != 0)}");
        lines.Add($"out power_read_called={B(data.Calls.Any(call => call.Contains("Power", StringComparison.Ordinal)))}");
        foreach (MembershipData stored in data.Stored)
        {
            lines.Add($"out stored_group_id={stored.GroupID}");
            lines.Add($"out stored_principal_id={stored.PrincipalID}");
            foreach (KeyValuePair<string, string> entry in stored.Data.OrderBy(entry => entry.Key, StringComparer.Ordinal))
            {
                lines.Add($"out stored_data_{entry.Key}={entry.Value}");
            }
        }
        if (membershipPresent)
        {
            // "_after", not "_written": in 12c the SameAgent guard (868)
            // returned before the write, so these carry the seeded 0 rather
            // than anything UpdateMembership put there. The pair
            // (same_agent, wrote, *_after) is what says which happened.
            lines.Add($"out accept_notices_after={data.Member.Data["AcceptNotices"]}");
            lines.Add($"out list_in_profile_after={data.Member.Data["ListInProfile"]}");
        }
    }

    // --------------------------------------------- cases 13a-13d, the invite

    /// <summary>
    /// GroupsModule.InviteGroup (1408-1456) and the (349) handler that reaches
    /// it: the ordinary invite and the message it puts on the wire, the group the
    /// service does not know (1415-1420), the store's refusal (1425-1426), and
    /// the handler's own loop over two blocks with the second refused
    /// (LLClientView.cs 12247-12260).
    ///
    /// The invite id is UUID.Random() at 1423 and has no seed, so it is masked
    /// out of the datagram and recorded as a relation, the convention this
    /// fixture already sets for the notice id at 453. Everything else in the
    /// invite message is literal.
    /// </summary>
    static void AddInviteCases(List<string> lines, Rig rig)
    {
        // 13a: the ordinary invite. The invitee is a root, so
        // OutgoingInstantMessage (1656-1674) takes the first branch at
        // 1660-1664 and the message reaches the invitee's own socket through
        // LLClientView.SendInstantMessage (1167-1256), which hand-writes the
        // datagram rather than serialising a packet.
        rig.Reset();
        rig.Connector.GroupRecord = GroupRecord(GroupName);
        bool invited = rig.RunInvite(Inviter, InviteeRoot);
        GridInstantMessage[] local = rig.Client(InviteeRoot).InstantMessages.ToArray();

        lines.Add("case 13a invite-message");
        lines.Add($"in  inviter={Inviter} inviter_presence={rig.Describe(Inviter)} group={Group} invitee={InviteeRoot} invitee_presence={rig.Describe(InviteeRoot)} role={Role}");
        lines.Add($"in  group_record_name={GroupName} inviter_name={InviterName} transfer_module_present=1");
        lines.Add($"out invited={B(invited)}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out user_management_calls={Join(rig.User.Reads)}");
        lines.Add($"out group_record_reads={Join(rig.Connector.GroupRecordReads)}");
        lines.Add($"out invite_store_calls={rig.Connector.InviteStores.Count}");
        lines.Add($"out invite_row_stored={B(rig.Connector.Invite is not null)}");
        lines.Add($"out minted_invite_id_is_not_the_group={B(rig.Connector.MintedInvite != Group)}");
        lines.Add($"out minted_invite_id_is_not_the_inviter={B(rig.Connector.MintedInvite != Inviter)}");
        lines.Add($"out minted_invite_id_is_not_the_invitee={B(rig.Connector.MintedInvite != InviteeRoot)}");
        Require(local.Length == 1, $"case 13a: the invite delivered {local.Length} messages locally");
        Require(rig.Transfer.Messages.Count == 0,
            "case 13a: the invite went to the transfer module, so the invitee was not an active root client");
        WriteInviteMessage(lines, "invite", local[0], rig.Connector.MintedInvite);
        lines.Add($"out invite_from_agent_id_is_the_group={B(local[0].fromAgentID == Group.Guid)}");
        lines.Add($"out invite_to_agent_id_is_the_invitee={B(local[0].toAgentID == InviteeRoot.Guid)}");
        lines.Add($"out invite_session_id_is_the_stored_invite_id={B(rig.Connector.MintedInvite is UUID id && local[0].imSessionID == id.Guid)}");
        lines.Add($"out invite_message_carries_the_group_name={B(local[0].message.Contains(GroupName, StringComparison.Ordinal))}");
        lines.Add($"out invite_message_carries_the_inviter_name={B(local[0].message.StartsWith(InviterName, StringComparison.Ordinal))}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        WriteWire(lines, rig, rig.Connector.MintedInvite);

        // 13b: the group the service does not know. 1415 reads the record and
        // 1416-1420 returns false before the id is minted, so nothing is stored
        // and the message block at 1428-1451 is not entered even though the rig's
        // transfer module is present.
        rig.Reset();
        rig.Connector.GroupRecord = null;
        invited = rig.RunInvite(Inviter, InviteeRoot);

        lines.Add("case 13b no-such-group");
        lines.Add($"in  inviter={Inviter} group={Group} invitee={InviteeRoot} role={Role} group_record=none inviter_name={InviterName}");
        lines.Add($"out invited={B(invited)}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out group_record_reads={Join(rig.Connector.GroupRecordReads)}");
        lines.Add($"out user_management_calls={Join(rig.User.Reads)}");
        lines.Add($"out invite_store_calls={rig.Connector.InviteStores.Count}");
        lines.Add($"out local_messages={rig.Client(InviteeRoot).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(!invited, "case 13b: InviteGroup answered true with no group record");
        Require(rig.Connector.InviteStores.Count == 0, "case 13b: the pin stored an invite with no group record");
        Require(rig.Client(InviteeRoot).InstantMessages.Count == 0, "case 13b: a refused invite still delivered a message");
        WriteWire(lines, rig);

        // 13c: the store refuses. 1425 asks and 1426's `if (invited)` fails, so
        // the message block is not entered and 1455 answers false. Which of the
        // service's three refusals meant is the service's own (GroupsService.cs
        // 557-562 banned, 564-567 already a member, 569-574 no permission to
        // invite or assign the role); the rig answers one false, and what this
        // row decides is the module's half.
        rig.Reset();
        rig.Connector.GroupRecord = GroupRecord(GroupName);
        rig.Connector.AddAgentToGroupResult = false;
        invited = rig.RunInvite(Inviter, InviteeRoot);

        lines.Add("case 13c store-refuses");
        lines.Add($"in  inviter={Inviter} group={Group} invitee={InviteeRoot} role={Role} add_agent_to_group_invite=false");
        lines.Add($"out invited={B(invited)}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_store_calls={rig.Connector.InviteStores.Count}");
        lines.Add($"out invite_row_stored={B(rig.Connector.Invite is not null)}");
        lines.Add($"out minted_invite_id={B(rig.Connector.MintedInvite is not null)}");
        lines.Add($"out local_messages={rig.Client(InviteeRoot).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(!invited, "case 13c: InviteGroup answered true after a refusal");
        Require(rig.Connector.Invite is null, "case 13c: the pin held a row the service refused");
        Require(rig.Connector.MintedInvite is null, "case 13c: the refused invite was recorded as stored");
        Require(rig.Client(InviteeRoot).InstantMessages.Count == 0, "case 13c: a refused invite still delivered a message");
        WriteWire(lines, rig);

        // 13d: the (349) itself, through LLClientView.HandleInviteGroupRequest
        // (12247-12260) over a two-block request whose second invitee the store
        // refuses. The handler tests m_GroupsModule for null at 12249, casts at
        // 12251, and runs InviteGroupRequest once per InviteData block at
        // 12253-12258; InviteGroupRequest (1403-1406) is InviteGroup with the
        // requesting client's own id, which GetRequestingAgentID (1702-1705)
        // reads off client.AgentId. Nothing is answered back: the handler returns
        // void, and the table at 8700 dispatches it like the other group
        // requests, so the inviter's socket carries no packet and no alert.
        rig.Reset();
        rig.Connector.GroupRecord = GroupRecord(GroupName);
        rig.Connector.RefuseInviteFromCall = 2;
        LLClientView view = rig.Client(Inviter).Harness.View;
        SetMember(view, "m_GroupsModule", rig.Module);
        var request = new InviteGroupRequestPacket();
        request.AgentData.AgentID = Inviter;
        request.AgentData.SessionID = Session;
        request.GroupData.GroupID = Group;
        request.InviteData = new[]
        {
            new InviteGroupRequestPacket.InviteDataBlock { InviteeID = InviteeRoot, RoleID = Role },
            new InviteGroupRequestPacket.InviteDataBlock { InviteeID = MemberB, RoleID = Role },
        };
        HandleInviteGroupRequest.Invoke(null, new object[] { view, request });
        rig.DrainAll();

        lines.Add("case 13d request-two-blocks");
        lines.Add($"in  blocks=2 first_invitee={InviteeRoot} second_invitee={MemberB} role={Role} group={Group} requesting_agent={Inviter} refuse_the_second_store=1");
        lines.Add($"out handler_returns_void=1");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_store_calls={rig.Connector.InviteStores.Count}");
        lines.Add($"out invite_row_stored={B(rig.Connector.Invite is not null)}");
        lines.Add($"out stored_row_is_for_the_first_invitee={B(rig.Connector.Invite?.AgentID == InviteeRoot.ToString())}");
        lines.Add($"out messages_to_first={rig.Client(InviteeRoot).InstantMessages.Count}");
        lines.Add($"out messages_to_second={rig.Client(MemberB).InstantMessages.Count}");
        lines.Add($"out reply_datagrams_to_the_inviter={rig.Client(Inviter).Wire.Count}");
        lines.Add($"out alerts_to_the_inviter={rig.Client(Inviter).Alerts.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(rig.Connector.InviteStores.Count == 2, $"case 13d: the handler asked for {rig.Connector.InviteStores.Count} stores, not two");
        Require(rig.Client(InviteeRoot).InstantMessages.Count == 1, "case 13d: the first block delivered no message");
        Require(rig.Client(MemberB).InstantMessages.Count == 0, "case 13d: the refused second block delivered a message");
        Require(rig.Client(Inviter).Wire.Count == 0, "case 13d: the handler answered the inviter with a packet");
        Require(rig.Client(Inviter).Alerts.Count == 0, "case 13d: the handler alerted the inviter");
        WriteWire(lines, rig, rig.Connector.MintedInvite);
    }

    // ------------------------------------------- cases 14a-14f, the two dialogs

    /// <summary>
    /// GroupsModule.OnInstantMessage's group invitation arm (358-421), driven
    /// through the real private method over the rig's own client, the way
    /// LLClientView.HandlerImprovedInstantMessage (9126-9149) hands one to the
    /// module: AgentData.AgentID as the sending agent (9136), MessageBlock.Dialog
    /// as the dialog (9139) and MessageBlock.ID as the session id (9142). Six
    /// rows -- the accept whose invitee is a child agent, the accept the store
    /// refuses, the decline, an invite id no row names, a row whose invitee is not
    /// the sending agent, and a dialog the arm does not take.
    ///
    /// The accept's invitee is ChildOnly on purpose. 1471 rejects a child agent,
    /// so GetActiveRootClient answers null at both 403 and 404: the message takes
    /// OutgoingInstantMessage's second branch (1666-1673) and is recorded on the
    /// rig's transfer module with every field, and the group data update at
    /// 404-407 is never reached. That is the pin's own shape for a message whose
    /// recipient is not an active root on this region, and the comment at
    /// 1668-1669 says so. The local branch's update needs a Scene rig this oracle
    /// does not have, and the fixture's README names that as not carried.
    ///
    /// The arm's `else if` at 427 matters to two of these rows: a dialog of 35 or
    /// 36 that is refused at 366 or 375 does not fall through into the group
    /// notices arm, so a refusal is silence and not a notice.
    /// </summary>
    static void AddDialogCases(List<string> lines, Rig rig)
    {
        byte accept = (byte)InstantMessageDialog.GroupInvitationAccept;
        byte decline = (byte)InstantMessageDialog.GroupInvitationDecline;
        byte invitation = (byte)InstantMessageDialog.GroupInvitation;
        // GroupsService.cs 505's banned literal, which the module's 385 alert
        // concatenates. The rig stands in for the service, so the reason is a rig
        // input and the `in` line says which; what the row decides is 385's text.
        const string banned = "You are banned from this group";

        // 14a: the accept, and the store takes it.
        rig.Reset();
        rig.Connector.Invite = Invite(InviteeChild, ChosenInvite);
        long before = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        GridInstantMessage[] local = rig.RunDialog(InviteeChild, accept, ChosenInvite);
        long after = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        Require(local.Length == 0, "case 14a: the accept was delivered locally, so the invitee was an active root client");
        Require(rig.Transfer.Messages.Count == 1, $"case 14a: the transfer module took {rig.Transfer.Messages.Count} messages");
        Require(rig.Connector.MemberAdds.Count == 1, $"case 14a: 384 was asked {rig.Connector.MemberAdds.Count} times");
        Require(rig.Connector.InviteWithdrawals.Count == 1, "case 14a: 411 did not withdraw the invite");
        GridInstantMessage added = rig.Transfer.Messages[0].Message;
        Require(added.timestamp >= (uint)before && added.timestamp <= (uint)after,
            "case 14a: the timestamp falls outside the run window");

        lines.Add("case 14a accept");
        lines.Add($"in  invitee={InviteeChild} invitee_presence={rig.Describe(InviteeChild)} dialog={accept} invite_id={ChosenInvite} from_agent={InviteeChild} group={Group} role={Role} add_agent_to_group=true stored_row=yes");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_reads={Join(rig.Connector.InviteReads)}");
        lines.Add($"out member_adds={Join(rig.Connector.MemberAdds)}");
        lines.Add($"out invite_withdrawals={Join(rig.Connector.InviteWithdrawals)}");
        lines.Add($"out member_removals={Join(rig.Connector.MemberRemovals)}");
        lines.Add($"out local_messages={local.Length}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        lines.Add($"out transfer_module_to_root_only={B(rig.Transfer.Messages[0].ToRootOnly)}");
        lines.Add($"out transfer_module_result_notification_passed={B(rig.Transfer.Messages[0].ResultPassed)}");
        WriteMessage(lines, "accept", added, pinTimestamp: false);
        lines.Add("out timestamp_source=Util.UnixTimeSinceEpoch()");
        lines.Add("out timestamp_is_not_recorded=wall clock, checked against the run window by this oracle");
        lines.Add($"out timestamp_is_not_zero={B(added.timestamp != 0)}");
        lines.Add($"out accept_from_agent_id_is_zero={B(added.fromAgentID.Equals(UUID.Zero.Guid))}");
        lines.Add($"out accept_to_agent_id_is_the_invitee={B(added.toAgentID == InviteeChild.Guid)}");
        lines.Add($"out accept_session_id_is_zero={B(added.imSessionID.Equals(Guid.Empty))}");
        lines.Add($"out accept_from_agent_name_is_groups={B(added.fromAgentName == "Groups")}");
        lines.Add($"out accept_message_is_the_literal={B(added.message == "You have been added to the group.")}");
        lines.Add($"out accept_binary_bucket_is_empty={B(added.binaryBucket != null && added.binaryBucket.Length == 0)}");
        lines.Add($"out accept_region_id_is_zero={B(added.RegionID.Equals(UUID.Zero.Guid))}");
        lines.Add($"out accept_dialog_is_message_box={B(added.dialog == (byte)InstantMessageDialog.MessageBox)}");
        lines.Add($"out accept_from_group={B(added.fromGroup)}");
        // Not an assertion but a consequence of the rig's shape: its IClientAPI
        // proxies answer five members and throw on the rest, so had 404-407 run,
        // 1640's SendAgentDataUpdate or 1554's UpdateGroupMembership or 1555's
        // SendAgentGroupDataUpdate would have failed the run instead of passing.
        lines.Add("out group_data_update_calls=0 (the rig's IClientAPI proxies answer five members and throw on the rest, so 1554, 1555 and 1640 would have failed the run)");
        WriteWire(lines, rig);

        // 14b: the accept, and the store refuses. 384 answers false, so 385's
        // alert goes to the sending client and the message block at 386-403 is
        // not entered. 411 is outside both branches, so the invite is withdrawn
        // either way.
        rig.Reset();
        rig.Connector.Invite = Invite(InviteeChild, ChosenInvite);
        rig.Connector.AddAgentToGroupResult = false;
        rig.Connector.AddAgentToGroupReason = banned;
        rig.RunDialog(InviteeChild, accept, ChosenInvite);

        lines.Add("case 14b accept-refused");
        lines.Add($"in  invitee={InviteeChild} invitee_presence={rig.Describe(InviteeChild)} dialog={accept} invite_id={ChosenInvite} add_agent_to_group=false add_agent_to_group_reason={banned}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out member_adds={Join(rig.Connector.MemberAdds)}");
        lines.Add($"out invite_withdrawals={Join(rig.Connector.InviteWithdrawals)}");
        lines.Add($"out alerts={rig.Client(InviteeChild).Alerts.Count}");
        lines.Add($"out local_messages={rig.Client(InviteeChild).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(rig.Client(InviteeChild).Alerts.Count == 1, "case 14b: the refusal raised no alert");
        Require(rig.Client(InviteeChild).Alerts[0].Text == "Unable to add you to the group: " + banned,
            "case 14b: the alert is not 385's concatenation");
        Require(!rig.Client(InviteeChild).Alerts[0].Modal, "case 14b: 385's second argument is not false");
        Require(rig.Connector.InviteWithdrawals.Count == 1, "case 14b: 411 did not withdraw the invite after a refusal");
        Require(rig.Transfer.Messages.Count == 0, "case 14b: a refused accept still sent the added-member message");
        WriteWire(lines, rig);

        // 14c: the decline. 415-421 withdraws the invite and removes the agent,
        // and makes no client call at all, so the row is silence on the wire.
        rig.Reset();
        rig.Connector.Invite = Invite(InviteeChild, ChosenInvite);
        rig.RunDialog(InviteeChild, decline, ChosenInvite);

        lines.Add("case 14c decline");
        lines.Add($"in  invitee={InviteeChild} invitee_presence={rig.Describe(InviteeChild)} dialog={decline} invite_id={ChosenInvite} from_agent={InviteeChild}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_reads={Join(rig.Connector.InviteReads)}");
        lines.Add($"out member_adds={Join(rig.Connector.MemberAdds)}");
        lines.Add($"out invite_withdrawals={Join(rig.Connector.InviteWithdrawals)}");
        lines.Add($"out member_removals={Join(rig.Connector.MemberRemovals)}");
        lines.Add($"out alerts={rig.Client(InviteeChild).Alerts.Count}");
        lines.Add($"out local_messages={rig.Client(InviteeChild).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(rig.Connector.MemberAdds.Count == 0, "case 14c: the decline added the member");
        Require(rig.Connector.InviteWithdrawals.Count == 1, "case 14c: 420 did not withdraw the invite");
        Require(rig.Connector.MemberRemovals.Count == 1, "case 14c: 421 did not remove the agent");
        Require(rig.Connector.MemberRemovals[0] == $"requesting_agent={InviteeChild} agent={InviteeChild} group={Group}",
            "case 14c: 421's arguments are not the row's own");
        WriteWire(lines, rig);

        // 14d: an invite id no row names. 361 asks and 363-367 returns, so the
        // arm is silent and, being an `if` whose `else if` follows at 427, the
        // notices arm does not run either.
        rig.Reset();
        rig.Connector.Invite = Invite(InviteeChild, ChosenInvite);
        rig.RunDialog(InviteeChild, accept, OtherInvite);

        lines.Add("case 14d unknown-invite-id");
        lines.Add($"in  invitee={InviteeChild} dialog={accept} invite_id={OtherInvite} stored_invite_id={ChosenInvite}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_reads={Join(rig.Connector.InviteReads)}");
        lines.Add($"out member_adds={Join(rig.Connector.MemberAdds)}");
        lines.Add($"out invite_withdrawals={Join(rig.Connector.InviteWithdrawals)}");
        lines.Add($"out alerts={rig.Client(InviteeChild).Alerts.Count}");
        lines.Add($"out local_messages={rig.Client(InviteeChild).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(rig.Connector.InviteReads.Count == 1, "case 14d: 361 was not asked once");
        Require(rig.Connector.MemberAdds.Count == 0 && rig.Connector.InviteWithdrawals.Count == 0,
            "case 14d: an unknown invite id still wrote");
        Require(rig.Client(InviteeChild).Alerts.Count == 0, "case 14d: an unknown invite id raised an alert");
        WriteWire(lines, rig);

        // 14e: the row belongs to another agent. GroupsService.cs 591-605
        // retrieves an invitation by its id alone and does not filter on the
        // requesting agent, so 361 finds the row; 374 parses the row's agent
        // string back into a UUID and 375 compares it against the message's
        // fromAgentID, which 9136 took from the packet's own AgentData.AgentID.
        // The comparison fails, so nothing is written and nothing is said.
        rig.Reset();
        rig.Connector.Invite = Invite(InviteeChild, ChosenInvite);
        rig.RunDialog(MemberB, accept, ChosenInvite);

        lines.Add("case 14e row-belongs-to-another-agent");
        lines.Add($"in  sender={MemberB} row_invitee={InviteeChild} dialog={accept} invite_id={ChosenInvite} stored_row_agent_id={Invite(InviteeChild, ChosenInvite).AgentID}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_reads={Join(rig.Connector.InviteReads)}");
        lines.Add($"out member_adds={Join(rig.Connector.MemberAdds)}");
        lines.Add($"out invite_withdrawals={Join(rig.Connector.InviteWithdrawals)}");
        lines.Add($"out alerts={rig.Client(MemberB).Alerts.Count}");
        lines.Add($"out local_messages={rig.Client(MemberB).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(rig.Connector.InviteReads.Count == 1, "case 14e: 361 was not asked once");
        Require(rig.Connector.MemberAdds.Count == 0, "case 14e: another agent's invite was accepted");
        Require(rig.Connector.InviteWithdrawals.Count == 0, "case 14e: another agent's invite was withdrawn");
        Require(rig.Client(MemberB).Alerts.Count == 0, "case 14e: another agent's invite raised an alert");
        WriteWire(lines, rig);

        // 14f: a dialog the arm does not take. 358 tests the two numbers and
        // nothing else, so a GroupInvitation (3) -- the dialog the invite itself
        // carries at 1443 -- does not enter the arm, 361 is never asked, and the
        // `else if` at 427 does not take it either because 3 is not 32.
        rig.Reset();
        rig.Connector.Invite = Invite(InviteeChild, ChosenInvite);
        rig.RunDialog(InviteeChild, invitation, ChosenInvite);

        lines.Add("case 14f dialog-not-an-answer");
        lines.Add($"in  invitee={InviteeChild} dialog={invitation} invite_id={ChosenInvite} stored_row_agent_id={InviteeChild}");
        lines.Add($"out connector_calls={Join(rig.Connector.Calls)}");
        lines.Add($"out invite_reads={Join(rig.Connector.InviteReads)}");
        lines.Add($"out member_adds={Join(rig.Connector.MemberAdds)}");
        lines.Add($"out invite_withdrawals={Join(rig.Connector.InviteWithdrawals)}");
        lines.Add($"out alerts={rig.Client(InviteeChild).Alerts.Count}");
        lines.Add($"out local_messages={rig.Client(InviteeChild).InstantMessages.Count}");
        lines.Add($"out transfer_module_calls={Join(rig.Transfer.Calls)}");
        Require(rig.Connector.Calls.Count == 0, $"case 14f: the arm asked the service {rig.Connector.Calls.Count} times for a dialog it does not take");
        Require(rig.Client(InviteeChild).Alerts.Count == 0, "case 14f: a dialog the arm does not take raised an alert");
        WriteWire(lines, rig);
    }

    // ------------------------- cases 15a-15c, Q771's copy and its two dialogs

    /// <summary>
    /// Q771 (P5.29): the three packets the row closes on, in the order the row
    /// gives them.
    ///
    /// <para>
    /// 15a is the send with an item whose hold **takes**, which is case 6's other
    /// branch: the same four inventory calls with <c>AddItem</c> answering true
    /// instead of false, and the notice carrying the group's own copy rather than
    /// the sender's item. 15b is the accept, dialog 33, which gives that copy to
    /// the recipient in the folder the bucket names. 15c is the decline, dialog 34,
    /// which moves the attachment into the recipient's trash.
    /// </para>
    ///
    /// <para>
    /// 15b and 15c read a notice the rig seeds and not one the pin minted, for the
    /// reason the header already gives for masking 453's <c>UUID.Random()</c>: an
    /// id with no seed can only be recorded as a relation, and 560's and 604's
    /// reads could not be named. Case 7a seeds <c>ChosenNotice</c> for the same
    /// reason, and seeding it here leaves the id both dialogs read a literal.
    /// </para>
    /// </summary>
    static void AddAttachmentCases(List<string> lines, Rig rig)
    {
        AddHoldTakesCase(lines, rig);
        AddAcceptCase(lines, rig);
        AddDeclineCase(lines, rig);
    }

    /// <summary>
    /// The notice 15b and 15c read, seeded into <c>Notices</c> and not into
    /// <c>Records</c>. <c>MintedNoticeId</c> reads <c>Records</c>, so a case that
    /// stored nothing has no id to mask -- and here there is nothing to mask, the
    /// id being the rig's <c>ChosenNotice</c>, which is the whole reason both
    /// dialogs can name the notice they read.
    /// </summary>
    static void SeedNotice(Rig rig, string owner)
    {
        rig.Connector.Notices.Add(new NoticeRig.Notice
        {
            RequestingAgent = owner,
            GroupID = Group,
            NoticeID = ChosenNotice,
            FromName = FromName,
            Subject = "Subject One",
            Message = "Message",
            HasAttachment = true,
            AttachmentType = AttachmentAssetType,
            AttachmentName = AttachmentName,
            AttachmentItemID = Item,
            AttachmentOwnerID = owner,
            Timestamp = StoredTimestamp,
        });
    }

    /// <summary>
    /// The sixteen bytes a viewer puts in an accept's bucket, in the order the
    /// canonical text spells them. 548-558 keeps the first sixteen of
    /// <c>im.binaryBucket</c> and 552 reads them with <c>new UUID(bytes, 0)</c>, so
    /// the rig's choice is the text's own order and the pin's answer is recorded
    /// below as the folder the copy landed in -- a witness through the give and
    /// not through a second reading of the decode.
    /// </summary>
    static byte[] TextualBytes(UUID value) => Convert.FromHexString(TextualOrder(value));

    static void AddHoldTakesCase(List<string> lines, Rig rig)
    {
        rig.Reset();
        rig.Connector.Membership = Membership(Group, (ulong)GroupPowers.SendNotices);
        rig.Connector.Members.Add(Member(MemberA, true, (ulong)GroupPowers.ReceiveNotices));
        rig.Inventory.Item = ItemWithPermissions((uint)(PermissionMask.Transfer | PermissionMask.Copy));
        // 685-719's last line, and the one field that separates this case from
        // case 6: the service takes the copy, so the hold answers it and 501's
        // `?? item` is not reached.
        rig.Inventory.AddItemAnswer = true;
        byte[] bucket = AttachmentBucket(Item, Sender);
        long started = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        lines.Add("case 15a notice-carries-the-groups-copy");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} from_agent_name={FromName}");
        lines.Add($"in  body={Body} bucket={Hex(bucket)}");
        lines.Add($"in  attachment_owner_id={Sender} item_current_permissions={U64((ulong)(PermissionMask.Transfer | PermissionMask.Copy))} members=1 add_item_answers=1");
        GridInstantMessage[] delivered = rig.RunNotice(Body, bucket);
        long ended = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        Require(delivered.Length == 1, "case 15a: the pin did not deliver exactly one notice");
        Require(rig.Connector.Records.Count == 1, "case 15a: the pin did not store exactly one notice");
        Require(rig.Inventory.FolderReads.Count == 1, "case 15a: 690 was not asked exactly once");
        Require(rig.Inventory.AddedFolders.Count == 1, "case 15a: the hold did not ask AddFolder exactly once");
        Require(rig.Inventory.Added.Count == 1, "case 15a: the hold did not ask AddItem exactly once");
        NoticeRig.Notice stored = rig.Connector.Records[0];
        InventoryFolderBase folder = rig.Inventory.AddedFolders[0];
        InventoryItemBase held = rig.Inventory.Added[0];
        InventoryItemBase senderItem = rig.Inventory.Item;
        Require(folder.ID.Equals(Group), "case 15a: the folder the hold built is not the group's");
        Require(held.Owner.Equals(Group), "case 15a: the held copy is not owned by the group");
        Require(held.Folder.Equals(Group), "case 15a: the held copy is not in the group's folder");
        Require(!held.ID.Equals(Item), "case 15a: the held copy carries the sender's id");
        Require((long)held.CreationDate >= started && (long)held.CreationDate <= ended,
            "case 15a: 710's CreationDate is outside the run window");

        // 690's read, which is why 691 is reached at all: the group has no folder
        // of its own yet, and the rig answers null.
        lines.Add($"out hold_folder_read_principal={rig.Inventory.FolderReads[0].Principal}");
        lines.Add($"out hold_folder_read_folder={rig.Inventory.FolderReads[0].Folder}");
        lines.Add("out hold_folder_answered_null=1");
        // 691's build, every field of the InventoryFolderBase the pin constructs:
        // the group's id as the folder's, the pin's own constant as its name, the
        // group as its owner, FolderType.None, a nil parent and version 1.
        lines.Add($"out hold_folder_id={folder.ID}");
        lines.Add($"out hold_folder_id_is_the_group={B(folder.ID.Equals(Group))}");
        lines.Add($"out hold_folder_name={folder.Name}");
        lines.Add($"out hold_folder_name_is_the_pin_constant={B(folder.Name == GroupsModule.NoticeAttachmentsFolder)}");
        lines.Add($"out hold_folder_owner={folder.Owner}");
        lines.Add($"out hold_folder_owner_is_the_group={B(folder.Owner.Equals(Group))}");
        lines.Add($"out hold_folder_type={folder.Type}");
        lines.Add($"out hold_folder_type_is_none={B(folder.Type == (short)FolderType.None)}");
        lines.Add($"out hold_folder_parent={folder.ParentID}");
        lines.Add($"out hold_folder_parent_is_nil={B(folder.ParentID.Equals(UUID.Zero))}");
        lines.Add($"out hold_folder_version={folder.Version}");
        // 694-711's copy: the two identifiers the pin mints or takes from the
        // group, the four the give path would clear, and the thirteen it copies off
        // the sender's item.
        lines.Add($"out held_id_is_not_nil={B(!held.ID.Equals(UUID.Zero))}");
        lines.Add($"out held_id_is_not_the_sender_item={B(!held.ID.Equals(Item))}");
        lines.Add($"out held_owner={held.Owner}");
        lines.Add($"out held_folder={held.Folder}");
        lines.Add($"out held_group_id={held.GroupID}");
        lines.Add($"out held_group_owned={B(held.GroupOwned)}");
        lines.Add($"out held_sale_price={held.SalePrice}");
        lines.Add($"out held_sale_type={held.SaleType}");
        lines.Add($"out held_experience_id={held.ExperienceID}");
        lines.Add($"out held_asset_id_is_the_sender_item_asset={B(held.AssetID.Equals(senderItem.AssetID))}");
        lines.Add($"out held_asset_type={held.AssetType}");
        lines.Add($"out held_asset_type_is_the_sender_item_asset_type={B(held.AssetType == senderItem.AssetType)}");
        lines.Add($"out held_inv_type={held.InvType}");
        lines.Add($"out held_inv_type_is_the_sender_item_inv_type={B(held.InvType == senderItem.InvType)}");
        lines.Add($"out held_name={Empty(held.Name)}");
        lines.Add($"out held_name_is_the_sender_item_name={B(held.Name == senderItem.Name)}");
        lines.Add($"out held_description={Empty(held.Description)}");
        lines.Add($"out held_description_is_the_sender_item_description={B(held.Description == senderItem.Description)}");
        lines.Add($"out held_creator_id={Empty(held.CreatorId)}");
        lines.Add($"out held_creator_id_is_the_sender_item_creator={B(held.CreatorId == senderItem.CreatorId)}");
        lines.Add($"out held_creator_data={Empty(held.CreatorData)}");
        lines.Add($"out held_creator_data_is_the_sender_item_creator_data={B(held.CreatorData == senderItem.CreatorData)}");
        lines.Add($"out held_flags={held.Flags}");
        lines.Add($"out held_flags_is_the_sender_item_flags={B(held.Flags == senderItem.Flags)}");
        lines.Add($"out held_base_permissions={held.BasePermissions}");
        lines.Add($"out held_base_permissions_is_the_sender_item_base={B(held.BasePermissions == senderItem.BasePermissions)}");
        lines.Add($"out held_current_permissions={held.CurrentPermissions}");
        lines.Add($"out held_current_permissions_is_the_sender_item_current={B(held.CurrentPermissions == senderItem.CurrentPermissions)}");
        lines.Add($"out held_next_permissions={held.NextPermissions}");
        lines.Add($"out held_next_permissions_is_the_sender_item_next={B(held.NextPermissions == senderItem.NextPermissions)}");
        lines.Add($"out held_everyone_permissions={held.EveryOnePermissions}");
        lines.Add($"out held_everyone_permissions_is_the_sender_item_everyone={B(held.EveryOnePermissions == senderItem.EveryOnePermissions)}");
        lines.Add($"out held_group_permissions={held.GroupPermissions}");
        lines.Add($"out held_group_permissions_is_the_sender_item_group={B(held.GroupPermissions == senderItem.GroupPermissions)}");
        lines.Add("out held_creation_date_is_unix_seconds_now=1");
        // 503-508's row, and case 6's two lines read the other way: this notice
        // carries the group's copy and not the sender's item.
        lines.Add($"out stored_has_attachment={B(stored.HasAttachment)}");
        lines.Add($"out stored_attachment_type={stored.AttachmentType}");
        lines.Add($"out stored_attachment_name={Empty(stored.AttachmentName)}");
        lines.Add($"out stored_attachment_item_id_is_the_held_item={B(stored.AttachmentItemID.Equals(held.ID))}");
        lines.Add($"out stored_attachment_item_id_is_not_the_sender_item={B(!stored.AttachmentItemID.Equals(Item))}");
        lines.Add($"out stored_item_is_the_sender_item={B(stored.AttachmentItemID.Equals(Item))}");
        lines.Add($"out stored_attachment_owner_id={Empty(stored.AttachmentOwnerID)}");
        lines.Add($"out stored_attachment_owner_is_the_group={B(stored.AttachmentOwnerID == Group.ToString())}");
        lines.Add($"out attachment_hold_attempted={B(rig.Inventory.Calls.Contains("AddItem"))}");
        RecordNotice(lines, rig, delivered);
    }

    static void AddAcceptCase(List<string> lines, Rig rig)
    {
        rig.Reset();
        SeedNotice(rig, Sender.ToString());
        rig.Inventory.Item = ItemWithPermissions((uint)(PermissionMask.Transfer | PermissionMask.Copy));
        // Scene.Inventory.cs 616's add, which AddInventoryItem (614-672) makes on
        // its first road because the bucket named a folder: true, so the copy
        // stands where the viewer asked for it and 628-650's fallback folder is
        // not reached.
        rig.Inventory.AddItemAnswer = true;
        byte[] bucket = TextualBytes(RecipientFolder);

        lines.Add("case 15b accept-copies-the-attachment");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNoticeInventoryAccepted} agent={MemberA} to_group={Group} notice_id={ChosenNotice}");
        lines.Add($"in  bucket={Hex(bucket)} bucket_length={bucket.Length} named_folder={RecipientFolder}");
        lines.Add($"in  attachment_owner_id={Sender} attachment_item_id={Item} attachment_type={AttachmentAssetType} attachment_name={AttachmentName} add_item_answers=1");
        long started = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        GridInstantMessage[] delivered = rig.RunAttachmentDialog(
            (byte)InstantMessageDialog.GroupNoticeInventoryAccepted, MemberA, ChosenNotice, bucket);
        long ended = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        Require(delivered.Length == 0, "case 15b: the accept delivered an instant message");
        Require(rig.Connector.Noticed.Count == 1, "case 15b: 560 did not read exactly one notice");
        Require(rig.Inventory.ItemReads.Count == 1, "case 15b: 577's give did not read exactly one item");
        Require(rig.Inventory.Added.Count == 1, "case 15b: the give did not add exactly one item");
        Require(rig.Client(MemberA).CreateUpdates.Count == 1, "case 15b: 586 did not send exactly one create-update");
        InventoryItemBase copy = rig.Inventory.Added[0];
        InventoryItemBase senderItem = rig.Inventory.Item;
        Require(copy.Folder.Equals(RecipientFolder), "case 15b: the copy did not land in the named folder");
        Require(copy.Owner.Equals(MemberA), "case 15b: the copy is not owned by the recipient");
        Require(copy.ID.Equals(rig.Client(MemberA).CreateUpdates[0].Item.ID),
            "case 15b: the create-update is not of the copy the give made");
        // Two values in this case's create-update differ on every run: the copy's
        // id, which 577's give mints at Scene.Inventory.cs 1254 and the CRC
        // LLClientView.cs 2908-2915 computes over it, and the CreationDate
        // InventoryItemBase's own constructor stamped, which 1254's initialiser
        // never assigns. Both are recorded as relations and the hex is not
        // recorded at all, for the reason the header gives for 453's notice id.
        Require((long)copy.CreationDate >= started && (long)copy.CreationDate <= ended,
            "case 15b: the copy's CreationDate is outside the run window");
        rig.WireHexUnpinnable = "the copy's id UUID.Random() minted at Scene.Inventory.cs 1254, the CRC LLClientView.cs 2908-2915 computes over it, and the CreationDate InventoryItemBase's constructor stamped";
        rig.MintedItemId = true;
        rig.WallClockCreationDate = true;

        lines.Add($"out notice_found={B(rig.Connector.Noticed.Count == 1)}");
        lines.Add($"out get_group_notice_requests={Join(rig.Connector.Noticed)}");
        // 570-572: the giver starts as `new UUID(im.toAgentID)` and is overwritten
        // by the parse of the notice's AttachmentOwnerID, so the give reads the
        // sender's inventory and not the group's and not the recipient's.
        lines.Add($"out give_read_principal={rig.Inventory.ItemReads[0].Principal}");
        lines.Add($"out give_read_id={rig.Inventory.ItemReads[0].Id}");
        lines.Add($"out giver_is_the_attachment_owner={B(rig.Inventory.ItemReads[0].Principal.Equals(Sender))}");
        lines.Add($"out giver_is_not_to_agent_id={B(!rig.Inventory.ItemReads[0].Principal.Equals(Group))}");
        lines.Add($"out add_creator_user_calls={rig.User.Creators.Count}");
        if (rig.User.Creators.Count == 1)
        {
            lines.Add($"out add_creator_user_creator_id={rig.User.Creators[0].CreatorId}");
            lines.Add($"out add_creator_user_creator_data={Empty(rig.User.Creators[0].CreatorData)}");
        }
        lines.Add($"out copy_id_is_not_the_sender_item={B(!copy.ID.Equals(Item))}");
        lines.Add($"out copy_owner={copy.Owner}");
        lines.Add($"out copy_folder={copy.Folder}");
        lines.Add($"out copy_folder_is_the_named_folder={B(copy.Folder.Equals(RecipientFolder))}");
        lines.Add($"out copy_name={Empty(copy.Name)}");
        lines.Add($"out copy_name_is_the_sender_item_name={B(copy.Name == senderItem.Name)}");
        lines.Add($"out copy_asset_id_is_the_sender_item_asset={B(copy.AssetID.Equals(senderItem.AssetID))}");
        lines.Add($"out copy_asset_type={copy.AssetType}");
        lines.Add($"out copy_inv_type={copy.InvType}");
        lines.Add($"out copy_description={Empty(copy.Description)}");
        lines.Add($"out copy_creator_id={Empty(copy.CreatorId)}");
        lines.Add($"out copy_creator_data={Empty(copy.CreatorData)}");
        lines.Add($"out copy_flags={copy.Flags}");
        lines.Add($"out copy_base_permissions={copy.BasePermissions}");
        lines.Add($"out copy_current_permissions={copy.CurrentPermissions}");
        lines.Add($"out copy_next_permissions={copy.NextPermissions}");
        lines.Add($"out copy_everyone_permissions={copy.EveryOnePermissions}");
        lines.Add($"out copy_group_permissions={copy.GroupPermissions}");
        lines.Add($"out copy_group_id={copy.GroupID}");
        lines.Add($"out copy_group_owned={B(copy.GroupOwned)}");
        lines.Add($"out copy_sale_price={copy.SalePrice}");
        lines.Add($"out copy_sale_type={copy.SaleType}");
        lines.Add("out copy_creation_date_is_unix_seconds_now=1");
        lines.Add($"out copy_experience_id={copy.ExperienceID}");
        lines.Add($"out alert_count={rig.Client(MemberA).Alerts.Count}");
        lines.Add($"out create_update_count={rig.Client(MemberA).CreateUpdates.Count}");
        lines.Add($"out create_update_callback_id={rig.Client(MemberA).CreateUpdates[0].Callback}");
        lines.Add($"out create_update_item_is_the_copy={B(rig.Client(MemberA).CreateUpdates[0].Item.ID.Equals(copy.ID))}");
        RecordNotice(lines, rig, delivered);
    }

    static void AddDeclineCase(List<string> lines, Rig rig)
    {
        // The window opens **here** and not beside the run, because the value it
        // bounds is the rig item's own `CreationDate` and `InventoryItemBase`'s
        // constructor stamps it off the clock: `GetItem` answers `Item` and 639 hands
        // the same object back, so the date 647's create-update carries was minted
        // when the item was built and not when the dialog ran. A window taken after
        // the build passes only while both land in the same wall-clock second, which
        // is an intermittent `verify` failure and not a proof. 15a and 15b take theirs
        // beside the run and are right to: their copies are minted inside it.
        long started = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        rig.Reset();
        string owner = Sender.ToString();
        SeedNotice(rig, owner);
        rig.Inventory.Item = ItemWithPermissions((uint)(PermissionMask.Transfer | PermissionMask.Copy));
        // 628's answer. The rig's item sits in no folder at all -- ItemWithPermissions
        // leaves Folder at the nil id -- which is 635's first test passing, and the
        // decline arm never reads the bucket, so the dialog is driven with none.
        rig.Inventory.Trash = new InventoryFolderBase(
            TrashFolder, TrashFolderName, MemberA, (short)FolderType.Trash, UUID.Zero, 1);
        UUID itemFolderBefore = rig.Inventory.Item.Folder;

        lines.Add("case 15c decline-trashes-the-attachment");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNoticeInventoryDeclined} agent={MemberA} to_group={Group} notice_id={ChosenNotice}");
        lines.Add($"in  attachment_owner_id={owner} attachment_item_id={Item} item_folder={itemFolderBefore} trash_folder={TrashFolder}");
        GridInstantMessage[] delivered = rig.RunAttachmentDialog(
            (byte)InstantMessageDialog.GroupNoticeInventoryDeclined, MemberA, ChosenNotice, null);
        long ended = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        Require(delivered.Length == 0, "case 15c: the decline delivered an instant message");
        Require(rig.Connector.Noticed.Count == 1, "case 15c: 604 did not read exactly one notice");
        Require(rig.Inventory.ItemReads.Count == 1, "case 15c: 624 did not read exactly one item");
        Require(rig.Inventory.TypeReads.Count == 1, "case 15c: 628 did not ask exactly once");
        Require(rig.Inventory.Moves.Count == 1, "case 15c: 639 did not move exactly one item");
        Require(rig.Client(MemberA).CreateUpdates.Count == 1, "case 15c: 647 did not send exactly one create-update");
        InventoryItemBase moved = rig.Inventory.Moves[0].Items[0];
        Require(moved.ID.Equals(Item), "case 15c: the decline did not move the attachment");
        Require(moved.Folder.Equals(TrashFolder), "case 15c: 638 did not set the item's folder to the trash");
        // The moved item is the rig's own, so its id pins and so does the CRC over
        // it; its CreationDate does not. InventoryItemBase's constructor stamped
        // that off the clock and nothing on the decline road assigns it, so the
        // hex is not recorded and the date is a relation.
        Require((long)moved.CreationDate >= started && (long)moved.CreationDate <= ended,
            "case 15c: the moved item's CreationDate is outside the run window");
        rig.WireHexUnpinnable = "the item's CreationDate, which InventoryItemBase's constructor stamped off the clock";
        rig.WallClockCreationDate = true;

        lines.Add($"out notice_found={B(rig.Connector.Noticed.Count == 1)}");
        lines.Add($"out get_group_notice_requests={Join(rig.Connector.Noticed)}");
        // 624's read, whose principal is the requester and not the owner: a decline
        // asks for the attachment in the decliner's own inventory, which is why
        // 635's second test compares the requester against the owner's text.
        lines.Add($"out decline_read_principal={rig.Inventory.ItemReads[0].Principal}");
        lines.Add($"out decline_read_id={rig.Inventory.ItemReads[0].Id}");
        lines.Add($"out decline_read_principal_is_the_requester={B(rig.Inventory.ItemReads[0].Principal.Equals(MemberA))}");
        lines.Add($"out decline_read_principal_is_not_the_owner={B(!rig.Inventory.ItemReads[0].Principal.Equals(Sender))}");
        // 628's lookup, and 613-617's three tests, which let the decline through.
        lines.Add($"out trash_read_principal={rig.Inventory.TypeReads[0].Principal}");
        lines.Add($"out trash_read_type={rig.Inventory.TypeReads[0].Type}");
        lines.Add($"out trash_read_type_is_trash={B(rig.Inventory.TypeReads[0].Type == (short)FolderType.Trash)}");
        lines.Add($"out trash_answered={rig.Inventory.Trash.ID}");
        lines.Add($"out attachment_id_is_not_nil={B(!Item.Equals(UUID.Zero))}");
        lines.Add($"out attachment_owner_is_not_null=1");
        lines.Add($"out attachment_owner_is_not_zero={B(!owner.Equals(UUID.Zero.ToString()))}");
        lines.Add($"out item_folder_before={itemFolderBefore}");
        lines.Add($"out item_folder_is_not_trash={B(!itemFolderBefore.Equals(TrashFolder))}");
        lines.Add($"out requester_is_not_the_attachment_owner={B(!MemberA.ToString().Equals(owner))}");
        // 638-639: the folder is set before the move, and the principal the move is
        // given is the item's owner and not the requester.
        lines.Add($"out move_principal={rig.Inventory.Moves[0].Owner}");
        lines.Add($"out move_principal_is_the_item_owner={B(rig.Inventory.Moves[0].Owner.Equals(moved.Owner))}");
        lines.Add($"out move_items={rig.Inventory.Moves[0].Items.Count}");
        lines.Add($"out move_item_id={moved.ID}");
        lines.Add($"out move_item_folder={moved.Folder}");
        lines.Add($"out move_item_folder_is_trash={B(moved.Folder.Equals(TrashFolder))}");
        // 641-645's null test, which no run can take: 624 answered null or 625-626
        // returned, and nothing between there and 641 assigns the variable. The
        // alert at 643 is therefore unreachable and 647 is where every decline
        // that got this far ends.
        lines.Add($"out alert_after_move={rig.Client(MemberA).Alerts.Count}");
        lines.Add($"out create_update_count={rig.Client(MemberA).CreateUpdates.Count}");
        lines.Add($"out create_update_callback_id={rig.Client(MemberA).CreateUpdates[0].Callback}");
        lines.Add($"out create_update_item_is_the_moved_item={B(rig.Client(MemberA).CreateUpdates[0].Item.ID.Equals(moved.ID))}");
        RecordNotice(lines, rig, delivered);
    }

    // ------------------------------------------------------------------- rig

    /// <summary>
    /// One module, one scene, one connector, one inventory, one user management
    /// and one client per agent the cases name. Initialise, AddRegion and
    /// RegionLoaded run for real, so the pin itself sets m_groupData from the
    /// scene; the only rig writes into the pin are the presence map entries
    /// (SceneGraph.cs 743's own write), the list view's m_GroupsModule, which
    /// the handler at 12137 reads, and case 13d's write of the same field on the
    /// inviter's LLClientView, which the static handler at 12251 casts.
    /// </summary>
    sealed class Rig : IDisposable
    {
        public FixtureScene Scene { get; }
        public GroupsModule Module { get; }
        public NoticeRig Connector { get; } = new();
        public InventoryRig Inventory { get; } = new();
        public TransferRig Transfer { get; } = new();
        public UserRig User { get; } = new();
        public readonly Dictionary<UUID, ClientRig> Clients = new();

        /// <summary>
        /// Why a case's wire datagrams are recorded without their hex, or null when
        /// they are recorded whole. Two of Q771's three cases set it: a create-update
        /// carries values that differ on every run, and a fixture carrying them
        /// would fail its own verify. The convention is the fixture header's own --
        /// a value that is not pinnable is recorded as a relation and not as a
        /// number -- and the decoded fields below carry what the packet says.
        /// </summary>
        public string WireHexUnpinnable;

        /// <summary>
        /// The case's item carries an id the pin minted with <c>UUID.Random()</c>,
        /// so the packet's <c>ItemID</c> and the CRC that covers it are relations
        /// and not values. True for an accept, whose copy Scene.Inventory.cs 1254
        /// mints; false for a decline, whose item is the rig's own.
        /// </summary>
        public bool MintedItemId;

        /// <summary>
        /// The case's item carries a <c>CreationDate</c> the clock stamped.
        /// <c>InventoryItemBase</c>'s own constructor fills it from
        /// <c>Util.UnixTimeSinceEpoch()</c> and Scene.Inventory.cs 1254's
        /// initialiser does not assign it, so both dialogs' create-updates carry a
        /// value that differs on every run. This is the fixture header's second
        /// unpinnable value, the one at GroupsModule.cs 1200, arriving by another
        /// road.
        /// </summary>
        public bool WallClockCreationDate;

        public Rig(bool? noticesEnabled = null)
        {
            Scene = new FixtureScene(
                new RegionInfo { RegionName = "Fixture", RegionID = RegionId },
                new IniConfigSource());

            Scene.RegisterModuleInterface(Connector.Proxy());
            Scene.RegisterModuleInterface(Inventory.Proxy());
            Scene.RegisterModuleInterface(Transfer.Proxy());
            Scene.RegisterModuleInterface(User.Proxy());

            Module = new GroupsModule();
            var config = new IniConfigSource();
            IConfig groups = config.AddConfig("Groups");
            groups.Set("Enabled", "true");
            groups.Set("Module", Module.Name);
            if (noticesEnabled is bool value)
            {
                groups.Set("NoticesEnabled", value ? "true" : "false");
            }
            Module.Initialise(config);
            Module.AddRegion(Scene);
            Module.RegionLoaded(Scene);

            if (Scene.RequestModuleInterface<IGroupsModule>() != Module)
            {
                throw new InvalidOperationException(
                    "GroupsModule did not survive RegionLoaded on the fixture scene: the pin called "
                    + "RemoveRegion, so the rig is missing an interface RegionLoaded asks for");
            }
            if (GetMember(Module, "m_groupData") == null)
            {
                throw new InvalidOperationException("GroupsModule.m_groupData is null after RegionLoaded");
            }

            // One client per agent the cases name. ChildOnly and DeletedOne are
            // not members; they exist only for GetActiveRootClient's two
            // guards, and NonMember exists only to ask for a list it may not
            // see, so none of the three is a member of the rig's group.
            foreach (UUID agent in new[] { Sender, MemberA, MemberB, MemberC, MemberD, ChildOnly, DeletedOne, NonMember })
            {
                Clients[agent] = new ClientRig(Scene, agent);
            }

            Register(Scene, Sender, Clients[Sender], childAgent: false, deleted: false);
            Register(Scene, MemberA, Clients[MemberA], childAgent: false, deleted: false);
            Register(Scene, MemberB, Clients[MemberB], childAgent: false, deleted: false);
            Register(Scene, MemberC, Clients[MemberC], childAgent: false, deleted: false);
            Register(Scene, MemberD, Clients[MemberD], childAgent: false, deleted: false);
            Register(Scene, ChildOnly, Clients[ChildOnly], childAgent: true, deleted: false);
            Register(Scene, DeletedOne, Clients[DeletedOne], childAgent: false, deleted: true);
        }

        void Register(Scene target, UUID agent, ClientRig client, bool childAgent, bool deleted)
        {
            var body = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
            body.IsChildAgent = childAgent;
            body.ControllingClient = client.Proxy;
            if (deleted)
            {
                SetBackingField(body, "IsDeleted", true);
            }
            if (target.GetScenePresence(agent) != null)
            {
                throw new InvalidOperationException($"{agent}: the scene already holds a presence");
            }

            // The pin's own write (SceneGraph.cs 743), reached through the
            // graph the scene holds at Scene.cs 1246: GetScenePresence
            // (5725-5728) is public but the map is private.
            object graph = GetMember(target, "m_sceneGraph");
            var map = (Dictionary<UUID, ScenePresence>)GetMember(graph, "m_scenePresenceMap");
            map[agent] = body;
            if (!ReferenceEquals(target.GetScenePresence(agent), body))
            {
                throw new InvalidOperationException($"{agent}: the presence was not registered");
            }
        }

        public ClientRig Client(UUID agent) =>
            Clients.TryGetValue(agent, out ClientRig client)
                ? client
                : throw new InvalidOperationException($"the rig has no client for {agent}");

        /// <summary>
        /// The clients in agent-id order. A dictionary's enumeration order is
        /// an implementation detail, and the fixture records the datagrams in
        /// this order, so the order is chosen rather than inherited.
        /// </summary>
        public IEnumerable<ClientRig> OrderedClients =>
            Clients.OrderBy(pair => pair.Key.ToString(), StringComparer.Ordinal).Select(pair => pair.Value);

        public string Describe(UUID agent)
        {
            ScenePresence body = Scene.GetScenePresence(agent);
            if (body == null)
            {
                return "absent";
            }
            return body.IsChildAgent
                ? "child_agent"
                : (bool)GetBackingField(body, "IsDeleted") ? "deleted" : "root";
        }

        public GridInstantMessage[] RunNotice(string body, byte[] bucket = null)
        {
            var im = new GridInstantMessage
            {
                dialog = (byte)InstantMessageDialog.GroupNotice,
                fromGroup = false,
                fromAgentID = Sender.Guid,
                toAgentID = Group.Guid,
                fromAgentName = FromName,
                message = body,
                imSessionID = UUID.Zero.Guid,
                timestamp = 0,
                offline = 0,
                binaryBucket = bucket ?? Array.Empty<byte>(),
            };
            OnInstantMessage.Invoke(Module, new object[] { Client(Sender).Proxy, im });
            WaitForTransferModule();
            DrainAll();
            return OrderedClients.SelectMany(client => client.InstantMessages).ToArray();
        }

        /// <summary>
        /// One instant message on a dialog other than 32, driven the way
        /// <c>HandlerImprovedInstantMessage</c> (LLClientView.cs 9126-9149) drives
        /// it: the module's own private <c>OnInstantMessage</c> over the pin's real
        /// client proxy, so 342-355's three head tests are the pin's and not the
        /// rig's. Q771's two dialogs are 33 and 34, which the same handler answers
        /// at 535 and 589.
        ///
        /// <para>
        /// <see cref="WaitForTransferModule"/> is not called here, and the reason is
        /// worth recording: 33 and 34 return void and neither reaches 528's away
        /// list, so there is no background worker to bound. What they do produce is
        /// synchronous on this thread -- 577's give, 639's move, and the
        /// create-update at 586 or 647 -- and <see cref="DrainAll"/> reads it after.
        /// </para>
        /// </summary>
        public GridInstantMessage[] RunAttachmentDialog(byte dialog, UUID agent, UUID notice, byte[] bucket)
        {
            var im = new GridInstantMessage
            {
                dialog = dialog,
                fromGroup = false,
                fromAgentID = agent.Guid,
                toAgentID = Group.Guid,
                fromAgentName = FromName,
                message = string.Empty,
                imSessionID = notice.Guid,
                timestamp = 0,
                offline = 0,
                binaryBucket = bucket ?? Array.Empty<byte>(),
            };
            OnInstantMessage.Invoke(Module, new object[] { Client(agent).Proxy, im });
            DrainAll();
            return OrderedClients.SelectMany(client => client.InstantMessages).ToArray();
        }

        /// <summary>
        /// One improved instant message through the pin's real private
        /// OnInstantMessage (342), over the rig's own client for
        /// <paramref name="from"/> -- the way LLClientView's
        /// HandlerImprovedInstantMessage (9126-9149) hands one to the module,
        /// with AgentData.AgentID as the sending agent (9136), MessageBlock.Dialog
        /// as the dialog (9139) and MessageBlock.ID as the session id (9142).
        /// Returns the messages the first branch of OutgoingInstantMessage
        /// (1660-1664) delivered locally; the second branch's (1666-1673) are on
        /// Transfer.Messages. Both paths are synchronous, so unlike RunNotice
        /// this waits for nothing.
        /// </summary>
        public GridInstantMessage[] RunDialog(UUID from, byte dialog, UUID session, string message = "")
        {
            var im = new GridInstantMessage
            {
                dialog = dialog,
                fromGroup = false,
                fromAgentID = from.Guid,
                toAgentID = Group.Guid,
                fromAgentName = InviterName,
                message = message,
                imSessionID = session.Guid,
                timestamp = 0,
                offline = 0,
                binaryBucket = Array.Empty<byte>(),
            };
            OnInstantMessage.Invoke(Module, new object[] { Client(from).Proxy, im });
            DrainAll();
            return OrderedClients.SelectMany(client => client.InstantMessages).ToArray();
        }

        /// <summary>
        /// GroupsModule.InviteGroup (1408-1456), which is public. The (349)
        /// handler calls InviteGroupRequest (1403-1406), the same call with the
        /// requesting client's own id in place of the agent argument; case 13d
        /// drives the handler and the rest call this, so the invite id the pin
        /// minted at 1423 is the rig's only way to see one.
        ///
        /// The drain is part of the call and not of the cases. InviteGroup's
        /// message leaves through the real LLClientView.SendInstantMessage into
        /// the invitee's outbox, and a case that left it there would have the
        /// next case's own drain record it as its datagram: `Rig.Reset` clears
        /// what a client has already recorded and cannot take a packet back out
        /// of the pin.
        /// </summary>
        public bool RunInvite(UUID inviter, UUID invitee)
        {
            bool invited = Module.InviteGroup(Client(inviter).Proxy, inviter, Group, invitee, Role);
            DrainAll();
            return invited;
        }

        /// <summary>
        /// Every client's outbox drain, kept on the client so the cases read
        /// the datagrams after the pin has finished with them.
        /// </summary>
        public void DrainAll()
        {
            foreach (ClientRig client in Clients.Values)
            {
                client.Wire.AddRange(client.Harness.Drain());
            }
        }

        /// <summary>
        /// The away list is GroupNoticeSender's, and its workers are background
        /// tasks (GroupNoticeSender.cs 69), so a message queued at 531 would
        /// reach the transfer module after the case returned. Polling for the
        /// recorder's first call bounds that: none within the window means the
        /// list was empty and Send was never called.
        /// </summary>
        void WaitForTransferModule()
        {
            for (int attempt = 0; attempt < 50; ++attempt)
            {
                if (Transfer.Calls.Count != 0)
                {
                    return;
                }
                Thread.Sleep(10);
            }
        }

        public void Reset()
        {
            Connector.Reset();
            Inventory.Reset();
            Transfer.Reset();
            User.Reset();
            WireHexUnpinnable = null;
            MintedItemId = false;
            WallClockCreationDate = false;
            foreach (ClientRig client in Clients.Values)
            {
                client.Reset();
            }
        }

        public void Dispose()
        {
            foreach (ClientRig client in Clients.Values)
            {
                client.Dispose();
            }
            (SenderField.GetValue(Module) as GroupNoticeSender)?.Dispose();
        }
    }

    /// <summary>
    /// One agent's client: a real harness-backed LLClientView behind a
    /// recording IClientAPI, so the alert the module sends and the instant
    /// message it delivers both go through the pin's own wire code and are
    /// recorded twice -- once as the call the module made, once as the
    /// datagram the viewer would have received.
    /// </summary>
    sealed class ClientRig : IDisposable
    {
        public UUID AgentId { get; }
        public WireHarness Harness { get; }
        public IClientAPI Proxy { get; }
        public readonly List<byte[]> Wire = new();
        public readonly List<(string Text, bool Modal)> Alerts = new();
        public readonly List<GridInstantMessage> InstantMessages = new();

        /// <summary>
        /// The create-updates 586 and 647 sent this client, each with the callback
        /// id the pin passed. Q771's two dialogs end there, and the datagram is on
        /// <see cref="Wire"/> with the rest because
        /// <see cref="CreateUpdate"/> hands the item to the pin's own
        /// <c>LLClientView</c>, which builds the packet and queues it.
        /// </summary>
        public readonly List<(InventoryItemBase Item, uint Callback)> CreateUpdates = new();

        public ClientRig(FixtureScene scene, UUID agentId)
        {
            AgentId = agentId;
            Harness = new WireHarness(agentId, Session);
            SetMember(Harness.View, "m_scene", scene);
            Harness.View.IsActive = true;
            Proxy = InputProxy.For<IClientAPI>((method, args) => method switch
            {
                "get_AgentId" => AgentId,
                "get_Scene" => scene,
                "get_IsActive" => true,
                "SendAgentAlertMessage" => Alert((string)args[0], (bool)args[1]),
                "SendInstantMessage" => Instant((GridInstantMessage)args[0]),
                "SendInventoryItemCreateUpdate" => CreateUpdate((InventoryItemBase)args[0], (uint)args[1]),
                _ => throw new InvalidOperationException($"unexpected IClientAPI.{method}"),
            });
        }

        object Alert(string text, bool modal)
        {
            Alerts.Add((text, modal));
            Harness.View.SendAgentAlertMessage(text, modal);
            return null;
        }

        object Instant(GridInstantMessage im)
        {
            InstantMessages.Add(im);
            Harness.View.SendInstantMessage(im);
            return null;
        }

        /// <summary>
        /// 586's and 647's <c>SendInventoryItemCreateUpdate(itemCopy, 0)</c>. The
        /// two-argument overload is the one the module calls (LLClientView.cs
        /// 2860-2863), which forwards to the three-argument one at 2867 with
        /// <c>UUID.Zero</c> as the transaction, so the packet the viewer receives
        /// carries a nil transaction and the callback id the pin passed.
        /// </summary>
        object CreateUpdate(InventoryItemBase item, uint callback)
        {
            CreateUpdates.Add((item, callback));
            Harness.View.SendInventoryItemCreateUpdate(item, callback);
            return null;
        }

        public void Reset()
        {
            Wire.Clear();
            Alerts.Clear();
            InstantMessages.Clear();
            CreateUpdates.Clear();
        }

        public void Dispose() => Harness.Dispose();
    }

    /// <summary>
    /// The rig's IGroupsServicesConnector. It records every method the pin's
    /// module actually asked for, in call order, and answers the six the notice
    /// paths read and the six the invitation paths read. Every other member
    /// throws by name: no case's path reaches one, and a pin move that made
    /// either path ask for a seventh read would fail the run rather than answer
    /// a default.
    /// </summary>
    sealed class NoticeRig
    {
        public sealed class Notice
        {
            public string RequestingAgent;
            public UUID GroupID;
            public UUID NoticeID;
            public string FromName;
            public string Subject;
            public string Message;
            public bool HasAttachment;
            public byte AttachmentType;
            public string AttachmentName;
            public UUID AttachmentItemID;
            public string AttachmentOwnerID;
            public uint Timestamp = StoredTimestamp;

            public GroupNoticeInfo Info() => new()
            {
                GroupID = GroupID,
                Message = Message,
                noticeData = new ExtendedGroupNoticeData
                {
                    NoticeID = NoticeID,
                    Timestamp = Timestamp,
                    FromName = FromName,
                    Subject = Subject,
                    HasAttachment = HasAttachment,
                    AttachmentType = AttachmentType,
                    AttachmentName = AttachmentName,
                    AttachmentItemID = AttachmentItemID,
                    AttachmentOwnerID = AttachmentOwnerID,
                },
            };
        }

        public readonly List<string> Calls = new();
        public readonly List<Notice> Records = new();
        public readonly List<Notice> Notices = new();
        public readonly List<string> Noticed = new();
        public readonly List<GroupMembersData> Members = new();
        public readonly List<ExtendedGroupNoticeData> Listed = new();
        public readonly List<string> Updates = new();
        public ExtendedGroupMembershipData Membership;

        // The six members the invitation paths of GroupsModule read and write:
        // GetGroupRecord (1415), AddAgentToGroupInvite (1425), GetAgentToGroupInvite
        // (361), AddAgentToGroup (384), RemoveAgentToGroupInvite (411 and 420)
        // and RemoveAgentFromGroup (421). The rig stands in for the groups
        // service here, as it does for the notice paths, so what these answer is
        // the rig's choice and the `in` line of each case says which. The
        // service's own five refusals (GroupsService.cs 484-620) are already
        // ported and are not what these cases decide.
        public ExtendedGroupRecord GroupRecord;
        public GroupInviteInfo Invite;
        public bool AddAgentToGroupResult = true;
        public string AddAgentToGroupReason = string.Empty;

        /// <summary>
        /// The one-based call of AddAgentToGroupInvite this rig refuses, or 0 to
        /// answer every call. Case 13d refuses the second of two blocks, which
        /// is how a (349) whose later entries the service turns down is built.
        /// </summary>
        public int RefuseInviteFromCall;

        public readonly List<string> GroupRecordReads = new();
        public readonly List<string> InviteStores = new();
        public readonly List<string> InviteReads = new();
        public readonly List<string> MemberAdds = new();
        public readonly List<string> MemberRemovals = new();
        public readonly List<string> InviteWithdrawals = new();
        public UUID? MintedInvite;

        public IGroupsServicesConnector Proxy() => InputProxy.For<IGroupsServicesConnector>((method, args) =>
        {
            Calls.Add(method);
            switch (method)
            {
                case "GetAgentGroupMembership":
                    return Membership;
                case "GetGroupMembers":
                    return Members;
                case "AddGroupNotice":
                {
                    var record = new Notice
                    {
                        RequestingAgent = (string)args[0],
                        GroupID = (UUID)args[1],
                        NoticeID = (UUID)args[2],
                        FromName = (string)args[3],
                        Subject = (string)args[4],
                        Message = (string)args[5],
                        HasAttachment = (bool)args[6],
                        AttachmentType = (byte)args[7],
                        AttachmentName = (string)args[8],
                        AttachmentItemID = (UUID)args[9],
                        AttachmentOwnerID = (string)args[10],
                    };
                    Records.Add(record);
                    return true;
                }
                case "GetGroupNotice":
                {
                    // CreateGroupNoticeIM is called with UUID.Zero as the
                    // requesting agent from the fan-out (522), so the string
                    // the pin passed is worth recording: it is not the
                    // sender's. The id it asked for is the one the pin minted
                    // at 453, which no fixture can pin, so the record carries
                    // the relation instead -- the way
                    // fixtures/physics-sit/responses.txt records a randomly
                    // allocated LocalId rather than the number.
                    UUID noticeId = (UUID)args[1];
                    Notice hit = Records.Concat(Notices).FirstOrDefault(stored => stored.NoticeID.Equals(noticeId));
                    Noticed.Add($"requesting_agent={args[0]} id_is_a_notice_the_rig_holds={B(hit != null)} "
                        + $"id_is_the_one_just_stored={B(hit != null && Records.Contains(hit))}");
                    return hit?.Info();
                }
                case "GetGroupNotices":
                    return Listed;
                // ------------------------------------------------ the invitations
                case "GetGroupRecord":
                    GroupRecordReads.Add($"requesting_agent={args[0]} group={args[1]} name={NameOrEmpty(args[2])}");
                    return GroupRecord;
                case "AddAgentToGroupInvite":
                {
                    UUID inviteId = (UUID)args[1];
                    InviteStores.Add($"requesting_agent={args[0]} invite_id={inviteId} group={args[2]} role={args[3]} agent={args[4]}");
                    bool refused = RefuseInviteFromCall != 0 && RefuseInviteFromCall == InviteStores.Count;
                    if (refused || !AddAgentToGroupResult)
                    {
                        return false;
                    }

                    // The row 361 reads back. The pin stores what 1425 passed and
                    // reads it by the invitee's own agent string and the id it
                    // minted, so the rig keys the row the same way.
                    Invite = new GroupInviteInfo
                    {
                        GroupID = (UUID)args[2],
                        RoleID = (UUID)args[3],
                        AgentID = (string)args[4],
                        InviteID = inviteId,
                    };
                    MintedInvite = inviteId;
                    return true;
                }
                case "GetAgentToGroupInvite":
                    InviteReads.Add($"requesting_agent={args[0]} invite_id={args[1]}");
                    return Invite is { } info && info.InviteID.Equals((UUID)args[1]) ? info : null;
                case "AddAgentToGroup":
                    MemberAdds.Add($"requesting_agent={args[0]} agent={args[1]} group={args[2]} role={args[3]} token={NameOrEmpty(args[4])}");
                    // The `out string reason` at GroupsService.cs 484: DispatchProxy
                    // hands the out slot in the argument array, so writing it here
                    // is what the pin's 384 receives.
                    args[5] = AddAgentToGroupReason;
                    return AddAgentToGroupResult;
                case "RemoveAgentFromGroup":
                    MemberRemovals.Add($"requesting_agent={args[0]} agent={args[1]} group={args[2]}");
                    return null;
                case "RemoveAgentToGroupInvite":
                    InviteWithdrawals.Add($"requesting_agent={args[0]} invite_id={args[1]}");
                    return null;
                case "UpdateMembership":
                    Updates.Add($"requesting_agent={args[0]} agent={args[1]} group={args[2]} "
                        + $"accept_notices={B((bool)args[3])} list_in_profile={B((bool)args[4])}");
                    return null;
                default:
                    throw new InvalidOperationException($"unexpected IGroupsServicesConnector.{method}");
            }
        });

        public void Reset()
        {
            Calls.Clear();
            Records.Clear();
            Notices.Clear();
            Noticed.Clear();
            Members.Clear();
            Listed.Clear();
            Updates.Clear();
            Membership = null;
            GroupRecord = null;
            Invite = null;
            AddAgentToGroupResult = true;
            AddAgentToGroupReason = string.Empty;
            RefuseInviteFromCall = 0;
            GroupRecordReads.Clear();
            InviteStores.Clear();
            InviteReads.Clear();
            MemberAdds.Clear();
            MemberRemovals.Clear();
            InviteWithdrawals.Clear();
            MintedInvite = null;
        }
    }

    /// <summary>
    /// The rig's IInventoryService. It records every method the pin asked for, in
    /// call order, and answers the ones the notice paths and Q771's two dialogs
    /// reach; every other member throws by name, so a pin move that made one of
    /// them ask for a fifth read would fail the run rather than answer a default.
    ///
    /// <para>
    /// The hold's two roads are one field and not two rigs. <c>AddFolder</c>
    /// answers true in both, so 691's folder is built and asked for either way,
    /// and <c>AddItem</c> answers false in case 6 -- which is what leaves 501's
    /// <c>?? item</c> carrying the sender's item, the held copy's id being
    /// <c>UUID.Random()</c> at 694 and so unpinnable -- and true in case 15a, the
    /// road where the notice carries the group's own copy.
    /// </para>
    ///
    /// <para>
    /// <c>GetFolder</c> answers null in every recorded case, which is 690's
    /// "the group has no such folder yet" and the reason 691 is reached at all. A
    /// group that already had one would take 690's short circuit and skip the
    /// <c>AddFolder</c>, and no case here records that.
    /// </para>
    /// </summary>
    sealed class InventoryRig
    {
        public readonly List<string> Calls = new();
        public InventoryItemBase Item;

        /// <summary>
        /// What 685-719's last line answers. False is case 6's: the service would
        /// not take the copy, the hold answers null and 501 keeps the sender's item.
        /// </summary>
        public bool AddItemAnswer;

        /// <summary>628's answer, and null in every case but 15c.</summary>
        public InventoryFolderBase Trash;

        /// <summary>Every folder 691 asked the service to build, in call order.</summary>
        public readonly List<InventoryFolderBase> AddedFolders = new();

        /// <summary>Every item the service was handed, which for 15a is the hold's
        /// copy and for 15b the one <c>GiveInventoryItem</c> made.</summary>
        public readonly List<InventoryItemBase> Added = new();

        /// <summary>690's <c>GetFolder</c> reads: the principal and the folder.</summary>
        public readonly List<(UUID Principal, UUID Folder)> FolderReads = new();

        /// <summary>
        /// Every <c>GetItem</c> read, principal and id. The principal is the
        /// witness that separates the three callers: 485 reads the sender's own,
        /// 577's give reads the giver's, and 624 reads the **requester's** -- a
        /// decline asks for the attachment in the decliner's own inventory and not
        /// in the owner's, which is why 635's second test exists.
        /// </summary>
        public readonly List<(UUID Principal, UUID Id)> ItemReads = new();

        /// <summary>628's <c>GetFolderForType</c> reads.</summary>
        public readonly List<(UUID Principal, short Type)> TypeReads = new();

        /// <summary>639's <c>MoveItems</c>: the owner it was given and the list.</summary>
        public readonly List<(UUID Owner, List<InventoryItemBase> Items)> Moves = new();

        public IInventoryService Proxy() => InputProxy.For<IInventoryService>((method, args) =>
        {
            Calls.Add(method);
            switch (method)
            {
                case "GetItem":
                    ItemReads.Add(((UUID)args[0], (UUID)args[1]));
                    return Item;
                case "GetFolder":
                    FolderReads.Add(((UUID)args[0], (UUID)args[1]));
                    return null;
                case "AddFolder":
                {
                    var folder = (InventoryFolderBase)args[0];
                    AddedFolders.Add(folder);
                    return true;
                }
                case "AddItem":
                {
                    var item = (InventoryItemBase)args[0];
                    Added.Add(item);
                    return AddItemAnswer;
                }
                case "GetFolderForType":
                    TypeReads.Add(((UUID)args[0], (short)(FolderType)args[1]));
                    return Trash;
                case "MoveItems":
                {
                    var owner = (UUID)args[0];
                    var items = (List<InventoryItemBase>)args[1];
                    Moves.Add((owner, items));
                    return true;
                }
                default:
                    throw new InvalidOperationException($"unexpected IInventoryService.{method}");
            }
        });

        public void Reset()
        {
            Calls.Clear();
            Item = null;
            AddItemAnswer = false;
            Trash = null;
            AddedFolders.Clear();
            Added.Clear();
            FolderReads.Clear();
            ItemReads.Clear();
            TypeReads.Clear();
            Moves.Clear();
        }
    }

    /// <summary>
    /// The rig's IMessageTransferModule, the one GroupNoticeSender's workers
    /// would be handed (GroupsModule.cs 90 and 530-531) and the one
    /// OutgoingInstantMessage's second branch (1666-1673) hands a message whose
    /// recipient is not an active root client on any scene the module serves. It
    /// records the call and the whole message, so a case whose away list was
    /// empty proves it: a message queued there shows up here and nowhere else.
    /// The result notification at 1671 is passed and not invoked, because the
    /// pin's own delegate only logs under m_debugEnabled and the real module
    /// invokes it when the transfer finishes, which is after the case has
    /// returned.
    /// </summary>
    sealed class TransferRig
    {
        public readonly List<string> Calls = new();
        public readonly List<(GridInstantMessage Message, bool ToRootOnly, bool ResultPassed)> Messages = new();

        public IMessageTransferModule Proxy() => InputProxy.For<IMessageTransferModule>((method, args) =>
        {
            Calls.Add(method);
            if (method == "SendInstantMessage")
            {
                // IMessageTransferModule.cs 49: (GridInstantMessage im,
                // MessageResultNotification result, bool ToRootOnly = false).
                // GroupsModule.cs 1672 passes ToRootOnly: msg.dialog == 210.
                Messages.Add((
                    (GridInstantMessage)args[0],
                    args.Length > 2 && args[2] is bool rootOnly && rootOnly,
                    args.Length > 1 && args[1] is not null));
                return null;
            }
            throw new InvalidOperationException($"unexpected IMessageTransferModule.{method}");
        });

        public void Reset()
        {
            Calls.Clear();
            Messages.Clear();
        }
    }

    /// <summary>
    /// The rig's IUserManagement, and the two members the rows reach. GroupsModule.cs
    /// 1412 reads the inviter's display name before anything else InviteGroup does,
    /// and 1442 puts it in the message's text, so a case that records the message
    /// records this name beside it. 1242's <c>uman?.AddCreatorUser(...)</c> is the
    /// notice paths' member, Q771's accept being the first case to reach it; its two
    /// arguments are the item's creator id read as a uuid and its creator data, and
    /// they are recorded rather than answered. Every other member throws by name, as
    /// the rig's others do; the two-argument GetUserName overload is not the one 1412
    /// resolves to and is refused by argument count rather than by name.
    /// </summary>
    sealed class UserRig
    {
        public readonly List<string> Reads = new();

        /// <summary>Every AddCreatorUser the pin made, in call order.</summary>
        public readonly List<(UUID CreatorId, string CreatorData)> Creators = new();

        public string Name = InviterName;

        public IUserManagement Proxy() => InputProxy.For<IUserManagement>((method, args) =>
        {
            if (method == "GetUserName" && args.Length == 1)
            {
                Reads.Add($"agent={args[0]}");
                return Name;
            }

            if (method == "AddCreatorUser")
            {
                Creators.Add(((UUID)args[0], (string)args[1]));
                return null;
            }

            throw new InvalidOperationException($"unexpected IUserManagement.{method}");
        });

        public void Reset()
        {
            Reads.Clear();
            Creators.Clear();
        }
    }

    /// <summary>
    /// The rig's IGroupsData, for the service half of case 12. It records every
    /// method GroupsService.UpdateMembership asked for, so the absence of a
    /// power check is the witness that the call list holds RetrieveMember and
    /// StoreMember and nothing between them.
    /// </summary>
    sealed class GroupDataRig
    {
        public readonly List<string> Calls = new();
        public readonly List<string> Reads = new();
        public readonly List<MembershipData> Stored = new();
        public MembershipData Member;

        public IGroupsData Proxy() => InputProxy.For<IGroupsData>((method, args) =>
        {
            Calls.Add(method);
            if (method == "RetrieveMember")
            {
                Reads.Add($"group={args[0]} principal={args[1]}");
                return Member;
            }
            if (method == "StoreMember")
            {
                Stored.Add((MembershipData)args[0]);
                return true;
            }
            throw new InvalidOperationException($"unexpected IGroupsData.{method}");
        });
    }

    /// <summary>
    /// One case's socket, server shell, client at sequence 1 and view shell: an
    /// uninitialized LLUDPServer over a bound socket, a real LLUDPClient with
    /// the stock throttle rates, and an uninitialized LLClientView carrying the
    /// two and the ids -- tools/dwell-oracle's harness, with the scene and the
    /// groups module the notice paths read set on the view.
    /// </summary>
    sealed class WireHarness : IDisposable
    {
        public LLClientView View { get; }
        readonly UdpClient Listener;
        readonly Socket ServerSocket;
        readonly LLUDPServer Server;
        readonly LLUDPClient Client;

        public WireHarness(UUID agent, UUID session)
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
            // Every member set above is read back through the same type walk
            // SetMember writes through, in the same order, so a name that
            // resolves somewhere the write did not land throws here instead of
            // putting a zero into the recording.
            if (!ReferenceEquals(GetMember(View, "m_udpServer"), Server))
            {
                throw new InvalidOperationException("m_udpServer was not set");
            }
            if (!ReferenceEquals(GetMember(View, "m_udpClient"), Client))
            {
                throw new InvalidOperationException("m_udpClient was not set");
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

        /// <summary>
        /// The client's outbox drain, in category order, through the server's
        /// own final send, and the datagrams that arrive --
        /// tools/dwell-oracle's Drain and Receive. `DequeueOutgoing` gates on
        /// throttle tokens a fresh bucket has none of, and the outboxes hold
        /// the packet regardless.
        /// </summary>
        public List<byte[]> Drain()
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
            return Receive(400);
        }

        List<byte[]> Receive(int milliseconds)
        {
            var received = new List<byte[]>();
            Listener.Client.ReceiveTimeout = milliseconds;
            IPEndPoint from = new(IPAddress.Any, 0);
            while (true)
            {
                try
                {
                    received.Add(Listener.Receive(ref from));
                }
                catch (SocketException)
                {
                    break;
                }
            }
            return received;
        }

        public void Dispose()
        {
            Listener.Dispose();
            ServerSocket.Dispose();
        }
    }

    /// <summary>
    /// The scene the module runs over: the light rig tools/environment-module-oracle
    /// uses -- a bare RegionInfo and an empty config behind the GetConfig
    /// override -- which Scene's constructor and AddRegion's EventManager
    /// subscriptions accept as they are.
    /// </summary>
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// <summary>
    /// The DispatchProxy helper tools/group-chat-oracle uses: every member
    /// arrives under its name, and the closure answers or throws by name, so a
    /// case that reaches a member the rig does not answer fails the run instead
    /// of answering something the pin would.
    /// </summary>
    public class InputProxy : DispatchProxy
    {
        Func<string, object[], object> read;
        public static T For<T>(Func<string, object[], object> read) where T : class
        {
            T proxy = Create<T, InputProxy>();
            ((InputProxy)(object)proxy).read = read;
            return proxy;
        }
        protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
    }

    // ------------------------------------------------------------- observation

    /// <summary>
    /// The datagram through the pin's own receive-side decoder
    /// (`Packet.BuildPacket`, the call LLUDPServer makes for every packet it
    /// reads) -- tools/dwell-oracle's Decode, made tolerant: an improved
    /// instant message is hand-written at LLClientView.cs 1167-1256 rather than
    /// serialised, so a datagram the decoder does not know is recorded as such
    /// instead of failing the run.
    /// </summary>
    static bool TryDecode(byte[] got, out Packet packet, out string reason)
    {
        packet = null;
        reason = null;
        if (got.Length < 10)
        {
            reason = "shorter_than_the_header";
            return false;
        }
        try
        {
            int length = got.Length;
            byte[] zeroBuffer = new byte[got.Length * 2 + 16];
            packet = Packet.BuildPacket(got, ref length, zeroBuffer);
            if (packet == null)
            {
                reason = "no_known_packet";
                packet = null;
                return false;
            }
            return true;
        }
        catch (Exception error)
        {
            reason = error.GetType().Name;
            packet = null;
            return false;
        }
    }

    /// <summary>
    /// The sixteen bytes <c>UUID.ToBytes</c> writes for a value, the form the
    /// pin puts on the wire (LLClientView.cs 1179 and GroupsModule.cs 1193).
    /// </summary>
    static byte[] WireBytes(UUID value)
    {
        var buffer = new byte[16];
        value.ToBytes(buffer, 0);
        return buffer;
    }

    /// <summary>
    /// The datagram with every run of the pin-minted notice id's wire bytes
    /// filled with <c>?</c>, and the offsets those runs start at.
    /// <c>UUID.Random()</c> at GroupsModule.cs 453 has no seed -- the assembly
    /// carries no static state for it and two calls in one process differ -- so
    /// the id itself can never match a regenerated fixture and the bytes it
    /// occupies are masked rather than pinned. Everything else in the datagram
    /// is literal. The convention is the one
    /// fixtures/physics-sit/responses.txt sets for a randomly allocated
    /// LocalId: record the relation instead of the number, and say here which
    /// bytes are placeholders.
    /// </summary>
    static string MaskDatagram(byte[] datagram, UUID minted, out List<int> at)
    {
        at = new List<int>();
        byte[] needle = WireBytes(minted);
        var copy = (byte[])datagram.Clone();
        for (int index = 0; index + needle.Length <= datagram.Length; ++index)
        {
            if (!datagram.AsSpan(index, needle.Length).SequenceEqual(needle))
            {
                continue;
            }
            at.Add(index);
            Array.Fill(copy, (byte)'?', index, needle.Length);
        }
        return Convert.ToHexString(copy);
    }

    /// <summary>
    /// The notice id the pin minted for this case, or <see langword="null"/>
    /// when it stored no notice. Derived from the connector's own record of
    /// what AddGroupNotice was called with, so a case that stores nothing --
    /// an alert, a silent return, a disabled module -- masks nothing.
    /// </summary>
    static UUID? MintedNoticeId(Rig rig) =>
        rig.Connector.Records.Count == 1 ? rig.Connector.Records[0].NoticeID : null;

    static string Text(byte[] bytes)
    {
        if (bytes is null || bytes.Length == 0)
        {
            return string.Empty;
        }
        int end = bytes.Length;
        while (end > 0 && bytes[end - 1] == 0)
        {
            --end;
        }
        return Encoding.UTF8.GetString(bytes, 0, end);
    }

    static byte[] Take(byte[] bytes, int offset, int count)
    {
        var slice = new byte[count];
        Buffer.BlockCopy(bytes, offset, slice, 0, count);
        return slice;
    }

    /// <summary>
    /// The per-client sequence number LLUDPServer.SendPacketFinal writes at
    /// Data[1..4] big-endian (LLUDPServer.cs 1124-1127,
    /// <c>Utils.UIntToBytesBig(sequenceNumber, buffer.Data, 1)</c>). Read
    /// back byte by byte rather than through BitConverter, which is
    /// host-endian.
    /// </summary>
    static uint SequenceAt(byte[] datagram) =>
        ((uint)datagram[1] << 24) | ((uint)datagram[2] << 16) | ((uint)datagram[3] << 8) | datagram[4];

    static bool AllZeroExcept(byte[] bucket)
    {
        for (int index = 0; index < bucket.Length; ++index)
        {
            if (index >= 2 && index < 18)
            {
                continue;
            }
            if (bucket[index] != 0)
            {
                return false;
            }
        }
        return true;
    }

    static void Require(bool condition, string what)
    {
        if (!condition)
        {
            throw new InvalidOperationException(what);
        }
    }

    // ------------------------------------------------------------------ values

    static string B(bool value) => value ? "1" : "0";

    static string U64(ulong value) => value.ToString(CultureInfo.InvariantCulture);

    static string Hex(byte[] bytes) => bytes is null || bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);

    static string Empty(string text) => string.IsNullOrEmpty(text) ? "(empty)" : text;

    /// <summary>
    /// An argument box that may hold null, as GetGroupRecord's name argument
    /// does when 1415 passes null and AddAgentToGroup's token does when 384
    /// passes string.Empty. Recorded as (empty) for either, and named so a
    /// reader can tell the two apart from the call's own signature.
    /// </summary>
    static string NameOrEmpty(object argument) => argument is string text ? Empty(text) : "(null)";

    static string Join(IEnumerable<string> values)
    {
        string joined = string.Join(",", values);
        return joined.Length == 0 ? "-" : joined;
    }

    static string Position(Vector3 position) => string.Join(",", new[]
    {
        position.X.ToString(CultureInfo.InvariantCulture),
        position.Y.ToString(CultureInfo.InvariantCulture),
        position.Z.ToString(CultureInfo.InvariantCulture),
    });

    // ------------------------------------------------------------------ inputs

    static ulong AllPowers() =>
        (ulong)(GroupPowers.SendNotices | GroupPowers.ReceiveNotices | GroupPowers.MemberVisible);

    static ExtendedGroupMembershipData Membership(UUID group, ulong powers) => new()
    {
        GroupID = group,
        GroupName = "Notice Group One",
        GroupPowers = powers,
        AcceptNotices = true,
        ListInProfile = true,
    };

    static GroupMembersData Member(UUID agent, bool acceptNotices, ulong powers) => new()
    {
        AgentID = agent,
        AgentPowers = powers,
        AcceptNotices = acceptNotices,
        OnlineStatus = "online",
        Title = "member",
        ListInProfile = true,
    };

    /// <summary>
    /// The group record GroupsModule.cs 1415 reads and 1442 puts its name in the
    /// invite text. ExtendedGroupRecord adds four fields (GroupsExtendedData.cs
    /// 40-46) that InviteGroup does not read, so only the two it does read are
    /// set and the rest stay at GroupRecord's own defaults (GroupData.cs 33-46).
    /// </summary>
    static ExtendedGroupRecord GroupRecord(string name) => new()
    {
        GroupID = Group,
        GroupName = name,
    };

    /// <summary>
    /// The invite row 361 reads back. GroupsService.AddAgentToGroupInvite (555-589)
    /// stores the invitee's agent string and the id it was given, and 374 parses
    /// that string back into a UUID with the six-argument
    /// ParseUniversalUserIdentifier (Util.cs 3928-4009), so the row's AgentID is
    /// the invitee's own and the accept's 375 test compares it against the
    /// sending agent.
    /// </summary>
    static GroupInviteInfo Invite(UUID invitee, UUID inviteId) => new()
    {
        GroupID = Group,
        RoleID = Role,
        AgentID = invitee.ToString(),
        InviteID = inviteId,
    };

    static ExtendedGroupNoticeData ListedNotice(UUID noticeId, uint timestamp, string subject, bool hasAttachment) => new()
    {
        NoticeID = noticeId,
        Timestamp = timestamp,
        FromName = FromName,
        Subject = subject,
        HasAttachment = hasAttachment,
        AttachmentType = hasAttachment ? AttachmentAssetType : (byte)0,
        AttachmentName = hasAttachment ? AttachmentName : null,
        AttachmentItemID = hasAttachment ? Item : UUID.Zero,
        AttachmentOwnerID = hasAttachment ? Sender.ToString() : string.Empty,
    };

    static InventoryItemBase ItemWithPermissions(uint permissions) => new(Item, Sender)
    {
        Name = ItemName,
        AssetType = AttachmentAssetType,
        CurrentPermissions = permissions,
        Folder = UUID.Zero,
    };

    /// <summary>
    /// The attachment bucket OnInstantMessage decodes at 458-471: a byte whose
    /// first is above zero, then the fifteen-byte prefix Substring(15) drops,
    /// then the LLSD XML whose item_id and owner_id the pin reads by key.
    /// Nothing in the pin builds this prefix, so its content is the rig's; its
    /// length is the pin's.
    /// </summary>
    static byte[] AttachmentBucket(UUID itemId, UUID ownerId)
    {
        var map = new OSDMap();
        map["item_id"] = OSD.FromUUID(itemId);
        map["owner_id"] = OSD.FromUUID(ownerId);
        byte[] xml = Encoding.UTF8.GetBytes(OSDParser.SerializeLLSDXmlString(map));
        var bucket = new byte[BucketPrefix.Length + xml.Length];
        Buffer.BlockCopy(BucketPrefix, 0, bucket, 0, BucketPrefix.Length);
        Buffer.BlockCopy(xml, 0, bucket, BucketPrefix.Length, xml.Length);
        return bucket;
    }

    // ------------------------------------------------------------- reflection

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

    /// <summary>
    /// The backing field of an auto-property whose setter the rig cannot reach:
    /// ScenePresence.IsDeleted is `protected internal set` (EntityBase.cs 90),
    /// so case 11e's deleted presence is written through the field the compiler
    /// generated for it.
    /// </summary>
    static void SetBackingField(object target, string name, object value)
    {
        FieldInfo field = BackingField(target, name)
            ?? throw new InvalidOperationException(name + " has no backing field on " + target.GetType());
        field.SetValue(target, value);
    }

    static object GetBackingField(object target, string name)
    {
        FieldInfo field = BackingField(target, name)
            ?? throw new InvalidOperationException(name + " has no backing field on " + target.GetType());
        return field.GetValue(target);
    }

    static FieldInfo BackingField(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(
                "<" + name + ">k__BackingField", BindingFlags.Instance | BindingFlags.NonPublic);
            if (field != null)
            {
                return field;
            }
        }

        return null;
    }
}