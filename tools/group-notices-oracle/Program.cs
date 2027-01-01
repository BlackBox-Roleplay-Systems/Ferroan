// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q767 group notice oracle. `generate` writes
// `fixtures/group-notices/group-notices.txt`; `verify` rebuilds the same text
// and compares it byte for byte, so a pin move moves the fixture instead of
// passing quietly. The closing evidence for the row compares against this
// compiled pinned C#, never a Ferroan round trip.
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
//
// The rig runs the pin's real Initialise, AddRegion and RegionLoaded over a
// bare FixtureScene, so the pin itself sets m_groupData from the scene; no
// private field of the module is written by the rig. The reflection into the
// pin is over members it declares private (OnInstantMessage,
// OnGridInstantMessage, HandleGroupNoticesListRequest), over the private field
// the gate cases read back, and over SceneGraph's presence map, which the rig
// writes the way SceneGraph.cs 743 writes it.
//
// Three values the rig chooses and the pin therefore cannot decide, recorded
// as rig_* so a reader can tell them from the pin's:
//
//   the notice id. UUID.Random() at 453 has no seed, so cases 4, 5 and 6 record
//   whether the id the pin stored, the id it fanned out and the id the delivered
//   message carries are the SAME id, and never the id itself. Cases 7 and 8 call
//   CreateGroupNoticeIM with an id the rig chose, so their records are literal.
//   the held attachment copy. HoldNoticeAttachment mints its own id (694), so
//   the rig's inventory answers AddItem false and the pin's own `?? item`
//   fallback at 500 keeps the rig's item. Case 6 records that AddItem was asked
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
    // first is the one a viewer names in an accept's bucket, which 549-556 reads
    // and 575 hands GiveInventoryItem as the copy's folder; the second is what
    // 624's GetFolderForType answers and 636 moves the attachment into. Neither
    // is the group's notice folder, whose id is the group's and which 689 builds.
    static readonly UUID RecipientFolder = UUID.Parse("7670000E-0000-4000-8000-000000000001");
    static readonly UUID TrashFolder = UUID.Parse("7670000F-0000-4000-8000-000000000001");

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
    // The two folders Q771's dialogs read. The names are the rig's: 689 builds the
    // group's own folder from the pin's own constant, which is recorded below and
    // not chosen here, and 624's trash folder is whatever the service answers.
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
        // GroupsModule.cs 722 compares against the literal 210, not against an
        // enum member, so the recording names it as the pin's own literal. That
        // dialog takes HandleEjectNotice (658-674) and returns before the switch
        // at 740, so no case here drives it.
        lines.Add("env eject_notice_dialog_literal=210");

        // Q771's two folder types, measured from the assembly rather than typed:
        // 689 builds the group's notice folder as FolderType.None and 624 asks for
        // FolderType.Trash, and Ferroan's two constants are these numbers.
        lines.Add($"env folder_type_none={(short)FolderType.None}");
        lines.Add($"env folder_type_trash={(short)FolderType.Trash}");
        // 554's `new UUID(im.binaryBucket, 0)` measured against the bytes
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

    static void WriteWire(List<string> lines, Rig rig)
    {
        UUID? minted = MintedNoticeId(rig);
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
                    lines.Add($"out wire_{index}_datagram_masked_what=the notice id UUID.Random() minted at GroupsModule.cs 453");
                }
                else if (rig.WireHexUnpinnable is string why)
                {
                    lines.Add($"out wire_{index}_datagram=-");
                    lines.Add($"out wire_{index}_datagram_not_recorded={why}");
                    // LLClientView.cs 2917 sets `Header.Zerocoded`, so the packet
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
                        WriteInstantMessage(lines, index, instant, minted);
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
    /// </summary>
    static void WriteInstantMessage(List<string> lines, int index, ImprovedInstantMessagePacket im, UUID? minted)
    {
        lines.Add($"out wire_{index}_im_agent_id={im.AgentData.AgentID}");
        lines.Add($"out wire_{index}_im_to_agent_id={im.MessageBlock.ToAgentID}");
        lines.Add($"out wire_{index}_im_from_group={B(im.MessageBlock.FromGroup)}");
        lines.Add($"out wire_{index}_im_dialog={im.MessageBlock.Dialog}");
        lines.Add($"out wire_{index}_im_offline={im.MessageBlock.Offline}");
        if (minted is UUID id && im.MessageBlock.ID.Equals(id))
        {
            // The id the fan-out minted, which the datagram masks. Recorded as
            // the relation, as fixtures/physics-sit/responses.txt records a
            // randomly allocated LocalId.
            lines.Add($"out wire_{index}_im_session_id_is_the_minted_notice_id=1");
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
    /// LLClientView.cs 2867-2920 builds this packet and 2918 queues it, so every
    /// field below is the pin's own serialisation of the item 586 or 643 handed
    /// it, and not a restating of the item the rig built. Q771's two dialogs end
    /// here, and this packet is the whole of what a viewer reads back from either.
    ///
    /// <para>
    /// Four fields are relations and not values in a case that carries them: an
    /// accept's copy has an id <c>UUID.Random()</c> minted (Scene.Inventory.cs
    /// 1252) and the CRC at 2913-2917 that covers it, and both dialogs' item has a
    /// <c>CreationDate</c> that <c>InventoryItemBase</c>'s own constructor stamped
    /// off the clock. <c>rig.MintedItemId</c> and <c>rig.WallClockCreationDate</c>
    /// are those cases' markers, and <c>rig.WireHexUnpinnable</c> says why the
    /// datagram's hex is not recorded for them either.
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

    // ------------------------------------------------------------------- rig

    /// <summary>
    /// One module, one scene, one connector, one inventory and one client per
    /// agent the cases name. Initialise, AddRegion and RegionLoaded run for
    /// real, so the pin itself sets m_groupData from the scene; the only rig
    /// writes into the pin are the presence map entries (SceneGraph.cs 743's
    /// own write) and the list view's m_GroupsModule, which the handler at
    /// 12137 reads.
    /// </summary>
    // ------------------------- cases 13a-13c, Q771's copy and its two dialogs

    /// <summary>
    /// Q771 (P5.29): the three packets the row closes on, in the order the row
    /// gives them.
    ///
    /// <para>
    /// 13a is the send with an item whose hold **takes**, which is case 6's other
    /// branch: the same four inventory calls with <c>AddItem</c> answering true
    /// instead of false, and the notice carrying the group's own copy rather than
    /// the sender's item. 13b is the accept, dialog 33, which gives that copy to
    /// the recipient in the folder the bucket names. 13c is the decline, dialog 34,
    /// which moves the attachment into the recipient's trash.
    /// </para>
    ///
    /// <para>
    /// 13b and 13c read a notice the rig seeds and not one the pin minted, for the
    /// reason the header already gives for masking 453's <c>UUID.Random()</c>: an
    /// id with no seed can only be recorded as a relation, and 559's and 603's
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
    /// The notice 13b and 13c read, seeded into <c>Notices</c> and not into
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
    /// canonical text spells them. 549-556 keeps the first sixteen of
    /// <c>im.binaryBucket</c> and 554 reads them with <c>new UUID(bytes, 0)</c>, so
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

        lines.Add("case 13a notice-carries-the-groups-copy");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNotice} to_group={Group} from_agent={Sender} from_agent_name={FromName}");
        lines.Add($"in  body={Body} bucket={Hex(bucket)}");
        lines.Add($"in  attachment_owner_id={Sender} item_current_permissions={U64((ulong)(PermissionMask.Transfer | PermissionMask.Copy))} members=1 add_item_answers=1");
        GridInstantMessage[] delivered = rig.RunNotice(Body, bucket);
        long ended = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        Require(delivered.Length == 1, "case 13a: the pin did not deliver exactly one notice");
        Require(rig.Connector.Records.Count == 1, "case 13a: the pin did not store exactly one notice");
        Require(rig.Inventory.FolderReads.Count == 1, "case 13a: 688 was not asked exactly once");
        Require(rig.Inventory.AddedFolders.Count == 1, "case 13a: the hold did not ask AddFolder exactly once");
        Require(rig.Inventory.Added.Count == 1, "case 13a: the hold did not ask AddItem exactly once");
        NoticeRig.Notice stored = rig.Connector.Records[0];
        InventoryFolderBase folder = rig.Inventory.AddedFolders[0];
        InventoryItemBase held = rig.Inventory.Added[0];
        InventoryItemBase senderItem = rig.Inventory.Item;
        Require(folder.ID.Equals(Group), "case 13a: the folder the hold built is not the group's");
        Require(held.Owner.Equals(Group), "case 13a: the held copy is not owned by the group");
        Require(held.Folder.Equals(Group), "case 13a: the held copy is not in the group's folder");
        Require(!held.ID.Equals(Item), "case 13a: the held copy carries the sender's id");
        Require((long)held.CreationDate >= started && (long)held.CreationDate <= ended,
            "case 13a: 707's CreationDate is outside the run window");

        // 688's read, which is why 689 is reached at all: the group has no folder
        // of its own yet, and the rig answers null.
        lines.Add($"out hold_folder_read_principal={rig.Inventory.FolderReads[0].Principal}");
        lines.Add($"out hold_folder_read_folder={rig.Inventory.FolderReads[0].Folder}");
        lines.Add("out hold_folder_answered_null=1");
        // 689's build, every field of the InventoryFolderBase the pin constructs:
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
        // 694-708's copy: the two identifiers the pin mints or takes from the
        // group, the four the give path would clear, and the twelve it copies off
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
        // Scene.Inventory.cs 1216's add, which AddInventoryItem (614-672) makes on
        // its first road because the bucket named a folder: true, so the copy
        // stands where the viewer asked for it and 628-650's fallback folder is
        // not reached.
        rig.Inventory.AddItemAnswer = true;
        byte[] bucket = TextualBytes(RecipientFolder);

        lines.Add("case 13b accept-copies-the-attachment");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNoticeInventoryAccepted} agent={MemberA} to_group={Group} notice_id={ChosenNotice}");
        lines.Add($"in  bucket={Hex(bucket)} bucket_length={bucket.Length} named_folder={RecipientFolder}");
        lines.Add($"in  attachment_owner_id={Sender} attachment_item_id={Item} attachment_type={AttachmentAssetType} attachment_name={AttachmentName} add_item_answers=1");
        long started = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        GridInstantMessage[] delivered = rig.RunDialog(
            (byte)InstantMessageDialog.GroupNoticeInventoryAccepted, MemberA, ChosenNotice, bucket);
        long ended = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        Require(delivered.Length == 0, "case 13b: the accept delivered an instant message");
        Require(rig.Connector.Noticed.Count == 1, "case 13b: 559 did not read exactly one notice");
        Require(rig.Inventory.ItemReads.Count == 1, "case 13b: 575's give did not read exactly one item");
        Require(rig.Inventory.Added.Count == 1, "case 13b: the give did not add exactly one item");
        Require(rig.Client(MemberA).CreateUpdates.Count == 1, "case 13b: 586 did not send exactly one create-update");
        InventoryItemBase copy = rig.Inventory.Added[0];
        InventoryItemBase senderItem = rig.Inventory.Item;
        Require(copy.Folder.Equals(RecipientFolder), "case 13b: the copy did not land in the named folder");
        Require(copy.Owner.Equals(MemberA), "case 13b: the copy is not owned by the recipient");
        Require(copy.ID.Equals(rig.Client(MemberA).CreateUpdates[0].Item.ID),
            "case 13b: the create-update is not of the copy the give made");
        // Two values in this case's create-update differ on every run: the copy's
        // id, which 575's give mints at Scene.Inventory.cs 1252 and the CRC at
        // 2913-2917 that covers it, and the CreationDate InventoryItemBase's own
        // constructor stamped, which 1252's initialiser never assigns. Both are
        // recorded as relations and the hex is not recorded at all, for the reason
        // the header gives for 453's notice id.
        Require((long)copy.CreationDate >= started && (long)copy.CreationDate <= ended,
            "case 13b: the copy's CreationDate is outside the run window");
        rig.WireHexUnpinnable = "the copy's id UUID.Random() minted at Scene.Inventory.cs 1252, the CRC at 2913-2917 that covers it, and the CreationDate InventoryItemBase's constructor stamped";
        rig.MintedItemId = true;
        rig.WallClockCreationDate = true;

        lines.Add($"out notice_found={B(rig.Connector.Noticed.Count == 1)}");
        lines.Add($"out get_group_notice_requests={Join(rig.Connector.Noticed)}");
        // 568-570: the giver starts as `new UUID(im.toAgentID)` and is overwritten
        // by the parse of the notice's AttachmentOwnerID, so the give reads the
        // sender's inventory and not the group's and not the recipient's.
        lines.Add($"out give_read_principal={rig.Inventory.ItemReads[0].Principal}");
        lines.Add($"out give_read_id={rig.Inventory.ItemReads[0].Id}");
        lines.Add($"out giver_is_the_attachment_owner={B(rig.Inventory.ItemReads[0].Principal.Equals(Sender))}");
        lines.Add($"out giver_is_not_to_agent_id={B(!rig.Inventory.ItemReads[0].Principal.Equals(Group))}");
        lines.Add($"out add_creator_user_calls={rig.UserManagement.Count}");
        if (rig.UserManagement.Count == 1)
        {
            lines.Add($"out add_creator_user_creator_id={rig.UserManagement[0].CreatorId}");
            lines.Add($"out add_creator_user_creator_data={Empty(rig.UserManagement[0].CreatorData)}");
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
        // constructor stamps it off the clock: `GetItem` answers `Item` and 636 hands
        // the same object back, so the date 643's create-update carries was minted
        // when the item was built and not when the dialog ran. A window taken after
        // the build passes only while both land in the same wall-clock second, which
        // is an intermittent `verify` failure and not a proof. 13a and 13b take theirs
        // beside the run and are right to: their copies are minted inside it.
        long started = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        rig.Reset();
        string owner = Sender.ToString();
        SeedNotice(rig, owner);
        rig.Inventory.Item = ItemWithPermissions((uint)(PermissionMask.Transfer | PermissionMask.Copy));
        // 624's answer. The rig's item sits in no folder at all -- ItemWithPermissions
        // leaves Folder at the nil id -- which is 632's first test passing, and the
        // decline arm never reads the bucket, so the dialog is driven with none.
        rig.Inventory.Trash = new InventoryFolderBase(
            TrashFolder, TrashFolderName, MemberA, (short)FolderType.Trash, UUID.Zero, 1);
        UUID itemFolderBefore = rig.Inventory.Item.Folder;

        lines.Add("case 13c decline-trashes-the-attachment");
        lines.Add($"in  dialog={(int)InstantMessageDialog.GroupNoticeInventoryDeclined} agent={MemberA} to_group={Group} notice_id={ChosenNotice}");
        lines.Add($"in  attachment_owner_id={owner} attachment_item_id={Item} item_folder={itemFolderBefore} trash_folder={TrashFolder}");
        GridInstantMessage[] delivered = rig.RunDialog(
            (byte)InstantMessageDialog.GroupNoticeInventoryDeclined, MemberA, ChosenNotice, null);
        long ended = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        Require(delivered.Length == 0, "case 13c: the decline delivered an instant message");
        Require(rig.Connector.Noticed.Count == 1, "case 13c: 603 did not read exactly one notice");
        Require(rig.Inventory.ItemReads.Count == 1, "case 13c: 621 did not read exactly one item");
        Require(rig.Inventory.TypeReads.Count == 1, "case 13c: 624 did not ask exactly once");
        Require(rig.Inventory.Moves.Count == 1, "case 13c: 636 did not move exactly one item");
        Require(rig.Client(MemberA).CreateUpdates.Count == 1, "case 13c: 643 did not send exactly one create-update");
        InventoryItemBase moved = rig.Inventory.Moves[0].Items[0];
        Require(moved.ID.Equals(Item), "case 13c: the decline did not move the attachment");
        Require(moved.Folder.Equals(TrashFolder), "case 13c: 635 did not set the item's folder to the trash");
        // The moved item is the rig's own, so its id pins and so does the CRC over
        // it; its CreationDate does not. InventoryItemBase's constructor stamped
        // that off the clock and nothing on the decline road assigns it, so the
        // hex is not recorded and the date is a relation.
        Require((long)moved.CreationDate >= started && (long)moved.CreationDate <= ended,
            "case 13c: the moved item's CreationDate is outside the run window");
        rig.WireHexUnpinnable = "the item's CreationDate, which InventoryItemBase's constructor stamped off the clock";
        rig.WallClockCreationDate = true;

        lines.Add($"out notice_found={B(rig.Connector.Noticed.Count == 1)}");
        lines.Add($"out get_group_notice_requests={Join(rig.Connector.Noticed)}");
        // 621's read, whose principal is the requester and not the owner: a decline
        // asks for the attachment in the decliner's own inventory, which is why
        // 632's second test compares the requester against the owner's text.
        lines.Add($"out decline_read_principal={rig.Inventory.ItemReads[0].Principal}");
        lines.Add($"out decline_read_id={rig.Inventory.ItemReads[0].Id}");
        lines.Add($"out decline_read_principal_is_the_requester={B(rig.Inventory.ItemReads[0].Principal.Equals(MemberA))}");
        lines.Add($"out decline_read_principal_is_not_the_owner={B(!rig.Inventory.ItemReads[0].Principal.Equals(Sender))}");
        // 624's lookup, and 611-615's three tests, which let the decline through.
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
        // 635-636: the folder is set before the move, and the principal the move is
        // given is the item's owner and not the requester.
        lines.Add($"out move_principal={rig.Inventory.Moves[0].Owner}");
        lines.Add($"out move_principal_is_the_item_owner={B(rig.Inventory.Moves[0].Owner.Equals(moved.Owner))}");
        lines.Add($"out move_items={rig.Inventory.Moves[0].Items.Count}");
        lines.Add($"out move_item_id={moved.ID}");
        lines.Add($"out move_item_folder={moved.Folder}");
        lines.Add($"out move_item_folder_is_trash={B(moved.Folder.Equals(TrashFolder))}");
        // 638-641's null test, which no run can take: 621 answered null or 622-623
        // returned, and nothing between there and 638 assigns the variable. The
        // alert at 639 is therefore unreachable and 643 is where every decline
        // that got this far ends.
        lines.Add($"out alert_after_move={rig.Client(MemberA).Alerts.Count}");
        lines.Add($"out create_update_count={rig.Client(MemberA).CreateUpdates.Count}");
        lines.Add($"out create_update_callback_id={rig.Client(MemberA).CreateUpdates[0].Callback}");
        lines.Add($"out create_update_item_is_the_moved_item={B(rig.Client(MemberA).CreateUpdates[0].Item.ID.Equals(moved.ID))}");
        RecordNotice(lines, rig, delivered);
    }

    sealed class Rig : IDisposable
    {
        public FixtureScene Scene { get; }
        public GroupsModule Module { get; }
        public NoticeRig Connector { get; } = new();
        public InventoryRig Inventory { get; } = new();
        public TransferRig Transfer { get; } = new();
        public readonly Dictionary<UUID, ClientRig> Clients = new();

        /// <summary>
        /// 1240's <c>uman?.AddCreatorUser(...)</c>, the one member of
        /// <c>IUserManagement</c> the notice paths reach and Q771's accept is the
        /// first case to reach it. The arguments are the item's creator id read as
        /// a uuid and its creator data.
        /// </summary>
        public readonly List<(UUID CreatorId, string CreatorData)> UserManagement = new();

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
        /// and not values. True for an accept, whose copy Scene.Inventory.cs 1252
        /// mints; false for a decline, whose item is the rig's own.
        /// </summary>
        public bool MintedItemId;

        /// <summary>
        /// The case's item carries a <c>CreationDate</c> the clock stamped.
        /// <c>InventoryItemBase</c>'s own constructor fills it from
        /// <c>Util.UnixTimeSinceEpoch()</c> and Scene.Inventory.cs 1252's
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
            Scene.RegisterModuleInterface(InputProxy.For<IUserManagement>((method, args) =>
            {
                if (method == "AddCreatorUser")
                {
                    UserManagement.Add(((UUID)args[0], (string)args[1]));
                    return null;
                }
                throw new InvalidOperationException($"unexpected IUserManagement.{method}");
            }));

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
        /// synchronous on this thread -- 575's give, 636's move, and the
        /// create-update at 586 or 643 -- and <see cref="DrainAll"/> reads it after.
        /// </para>
        /// </summary>
        public GridInstantMessage[] RunDialog(byte dialog, UUID agent, UUID notice, byte[] bucket)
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
            UserManagement.Clear();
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
        /// The create-updates 586 and 643 sent this client, each with the callback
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
        /// 586's and 643's <c>SendInventoryItemCreateUpdate(itemCopy, 0)</c>. The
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
    /// paths read. Every other member throws by name: no case's path reaches
    /// one, and a pin move that made a notice path ask for a seventh read would
    /// fail the run rather than answer a default.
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
    /// answers true in both, so 689's folder is built and asked for either way,
    /// and <c>AddItem</c> answers false in case 6 -- which is what leaves 501's
    /// <c>?? item</c> carrying the sender's item, the held copy's id being
    /// <c>UUID.Random()</c> at 694 and so unpinnable -- and true in case 13a, the
    /// road where the notice carries the group's own copy.
    /// </para>
    ///
    /// <para>
    /// <c>GetFolder</c> answers null in every recorded case, which is 688's
    /// "the group has no such folder yet" and the reason 689 is reached at all. A
    /// group that already had one would take 688's short circuit and skip the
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

        /// <summary>624's answer, and null in every case but 13c.</summary>
        public InventoryFolderBase Trash;

        /// <summary>Every folder 689 asked the service to build, in call order.</summary>
        public readonly List<InventoryFolderBase> AddedFolders = new();

        /// <summary>Every item the service was handed, which for 13a is the hold's
        /// copy and for 13b the one <c>GiveInventoryItem</c> made.</summary>
        public readonly List<InventoryItemBase> Added = new();

        /// <summary>688's <c>GetFolder</c> reads: the principal and the folder.</summary>
        public readonly List<(UUID Principal, UUID Folder)> FolderReads = new();

        /// <summary>
        /// Every <c>GetItem</c> read, principal and id. The principal is the
        /// witness that separates the three callers: 485 reads the sender's own,
        /// 575's give reads the giver's, and 621 reads the **requester's** -- a
        /// decline asks for the attachment in the decliner's own inventory and not
        /// in the owner's, which is why 632's second test exists.
        /// </summary>
        public readonly List<(UUID Principal, UUID Id)> ItemReads = new();

        /// <summary>624's <c>GetFolderForType</c> reads.</summary>
        public readonly List<(UUID Principal, short Type)> TypeReads = new();

        /// <summary>636's <c>MoveItems</c>: the owner it was given and the list.</summary>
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
    /// would be handed (GroupsModule.cs 90 and 530-531). It records the call
    /// and nothing else, so a case whose away list was empty proves it: an away
    /// message would show up here and nowhere else.
    /// </summary>
    sealed class TransferRig
    {
        public readonly List<string> Calls = new();

        public IMessageTransferModule Proxy() => InputProxy.For<IMessageTransferModule>((method, args) =>
        {
            Calls.Add(method);
            if (method == "SendInstantMessage")
            {
                return null;
            }
            throw new InvalidOperationException($"unexpected IMessageTransferModule.{method}");
        });

        public void Reset() => Calls.Clear();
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