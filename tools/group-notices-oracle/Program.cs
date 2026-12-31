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
//           from the AddGroupNotice arguments (503-511), for a body with two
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
                else
                {
                    lines.Add($"out wire_{index}_datagram={Hex(datagram)}");
                }
                lines.Add($"out wire_{index}_length={datagram.Length}");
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
        // passed AddGroupNotice (503-511), and the stored pair is what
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
    sealed class Rig : IDisposable
    {
        public FixtureScene Scene { get; }
        public GroupsModule Module { get; }
        public NoticeRig Connector { get; } = new();
        public InventoryRig Inventory { get; } = new();
        public TransferRig Transfer { get; } = new();
        public readonly Dictionary<UUID, ClientRig> Clients = new();

        public Rig(bool? noticesEnabled = null)
        {
            Scene = new FixtureScene(
                new RegionInfo { RegionName = "Fixture", RegionID = RegionId },
                new IniConfigSource());

            Scene.RegisterModuleInterface(Connector.Proxy());
            Scene.RegisterModuleInterface(Inventory.Proxy());
            Scene.RegisterModuleInterface(Transfer.Proxy());
            Scene.RegisterModuleInterface(InputProxy.For<IUserManagement>(
                (method, _) => throw new InvalidOperationException($"unexpected IUserManagement.{method}")));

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

        public void Reset()
        {
            Wire.Clear();
            Alerts.Clear();
            InstantMessages.Clear();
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
    /// The rig's IInventoryService. AddFolder answers true so
    /// HoldNoticeAttachment (685-719) runs to its AddItem, and AddItem answers
    /// false so the pin's own `?? item` fallback at 500 keeps the rig's item:
    /// the held copy's id is UUID.Random() (694) and recording it would make
    /// the fixture differ on every run.
    /// </summary>
    sealed class InventoryRig
    {
        public readonly List<string> Calls = new();
        public InventoryItemBase Item;

        public IInventoryService Proxy() => InputProxy.For<IInventoryService>((method, args) =>
        {
            Calls.Add(method);
            switch (method)
            {
                case "GetItem":
                    return Item;
                case "GetFolder":
                    return null;
                case "AddFolder":
                    return true;
                case "AddItem":
                    return false;
                default:
                    throw new InvalidOperationException($"unexpected IInventoryService.{method}");
            }
        });

        public void Reset()
        {
            Calls.Clear();
            Item = null;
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