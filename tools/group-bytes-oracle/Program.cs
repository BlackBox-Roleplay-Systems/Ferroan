// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The bytes Q759's three group requests and the create reply carry, recorded
// from the assembly that builds them. The pin's own bodies live on
// `LLClientView` and on the Groups module, and a package-only oracle runs
// neither — so, as `tools/alert-bytes-oracle` and `tools/dialog-bytes-oracle`
// do, this one records the byte rule and the packet framing from the assembly
// the pin links, and the strings are the module's own literals read verbatim
// out of the C#. Every piece of C# named below is at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and the package is
// `UtopiaSkye.OpenMetaverse` 1.2.9 (assembly version 1.2.0.0), the reference
// the pin's `Directory.Build.props` 30 carries:
//
//   - `LLClientView.HandleCreateGroupRequest` (12070-12086) decodes the (339)
//     `CreateGroupRequest` with `Utils.BytesToString` on `GroupData.Name` and
//     `GroupData.Charter` (12078 and 12079) and hands the eight fields to
//     `c.m_GroupsModule.CreateGroup`. `HandleUpdateGroupInfo` (12088-12103) is
//     the same read over the (341) and takes the charter alone (12096), the
//     template's `GroupData` for that number carrying no `Name`; and
//     `HandleSetGroupAcceptNotices` (12105-12115) takes the two booleans off
//     the (370) with no text at all.
//     All three are registered async at 8686-8688 and all three return behind
//     `if (c.m_GroupsModule is null)` at 12072-12073, 12090-12091 and
//     12107-12108.
//   - `GroupsModule.CreateGroup` (968-1022) sends the (340) `CreateGroupReply`
//     through `LLClientView.SendCreateGroupReply` (4469-4481) at five points —
//     the duplicate name (974), the staff level (987), the funds (999), the
//     success (1013) and the service's own reason (1019) — and that sender
//     fills `ReplyData.Message` with `Utils.StringToBytes(message)`, the
//     **one-argument** overload at 4478, which caps nothing.
//   - `GroupsModule.UpdateGroupInfo` (949-958) alerts only on a false return,
//     through `SendAgentAlertMessage(reason, false)` (957), and both connectors
//     leave that `reason` empty — `GroupsServiceLocalConnectorModule`'s
//     `UpdateGroup` returns a bare bool and
//     `GroupsServiceRemoteConnectorModule.UpdateGroup` (171-179) assigns
//     `reason = r` from an `r` it never writes — so the text that reaches the
//     slash rule at 3232-3243 is the empty string and the field carries "/".
//   - `GroupsModule.SetGroupAcceptNotices` (960-966) sends nothing.
//
// Two things only the assembly knows and this recording answers. The first is
// `Utils.BytesToString`, libopenmetaverse `OpenMetaverse.Types/
// UtilsConversions.cs` 1894-1902 at `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`:
// it drops at most **one trailing** NUL and decodes everything before it, so an
// embedded NUL survives and the bytes behind it survive with it. Ferroan's
// `field_str` cuts at the first NUL and is a different rule; the `bs` rows are
// the witness that tells the two apart. The second is the one-argument
// `StringToBytes` inside a real packet: `reply-message-past-the-field` gives it
// 300 characters and the (340) `Message` is a `Variable 1` field
// (`message_template.msg` 7508), so the array is 301 bytes under a count byte
// of 45 — TB298's shape, and the reason Ferroan cuts under
// `client.group-reply-bytes` rather than reproducing it.
//
// This oracle does not run Ferroan, builds no Tranquillity source and needs no
// pin checkout: the package version is the whole stack. It writes
// `fixtures/group-bytes/group-bytes.txt`, which the ferroan-client tests read.
using System.Text;
using OpenMetaverse;
using OpenMetaverse.Packets;

string version = typeof(Utils).Assembly.GetName().Version?.ToString() ?? "?";
if (version != "1.2.0.0")
{
    Console.Error.WriteLine(
        $"openmetaverse {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse 1.2.9)");
    return 1;
}

if (args.Length < 1)
{
    Console.Error.WriteLine("usage: GroupBytesOracle <output-directory>");
    return 1;
}

Directory.CreateDirectory(args[0]);
string path = Path.Combine(args[0], "group-bytes.txt");
using (var writer = new StreamWriter(
           File.Open(path, FileMode.Create, FileAccess.Write, FileShare.Read),
           new UTF8Encoding(encoderShouldEmitUTF8Identifier: false)))
{
    // Explicit LF rather than WriteLine: Environment.NewLine is CRLF on Windows,
    // which a fixture regenerated there would carry into every line the Rust
    // tests compare against. The alert-bytes and dialog-bytes oracles write the
    // same way, and the jolt recorders normalize their output the same way.
    writer.Write($"env openmetaverse={version}\n");

    WriteBytesToString(writer);
    WritePackets(writer);
}

Console.WriteLine($"wrote {path}: the decoder rows and the packet cases, openmetaverse {version}");

return 0;

// Every input is exactly what reaches the method, and the names are the ones
// the fixture README and the ferroan-client tests cite.
void WriteBytesToString(StreamWriter writer)
{
    (string Name, byte[] Input)[] cases =
    {
        // The empty field, and a field that is one NUL: both decode to the
        // empty string, which is what a viewer's empty name or charter gives.
        ("empty", Array.Empty<byte>()),
        ("nul-only", new byte[] { 0 }),
        // The ordinary field with and without its terminator.
        ("abc", Encoding.UTF8.GetBytes("abc")),
        ("abc-nul", Encoding.UTF8.GetBytes("abc\0")),
        // The two that tell `BytesToString` from a first-NUL cut: the interior
        // NUL stays in the string and the bytes behind it survive.
        ("embedded-nul", Encoding.UTF8.GetBytes("a\0bc")),
        ("embedded-nul-trailing", Encoding.UTF8.GetBytes("a\0bc\0")),
        ("nul-second", Encoding.UTF8.GetBytes("ac\0b")),
        // Only one trailing NUL is dropped, so two leave one behind.
        ("double-trailing-nul", new byte[] { 0x61, 0, 0 }),
        // A multi-byte character with and without its terminator: the drop is
        // by byte and not by character, and neither splits the character.
        ("mb", Encoding.UTF8.GetBytes("é")),
        ("mb-nul", Encoding.UTF8.GetBytes("é\0")),
        // Bytes that are not UTF-8 at all. `Encoding.UTF8.GetString` replaces
        // each undecodable byte with U+FFFD, so two of them give two
        // replacements and not one — the Ferroan port is
        // `String::from_utf8_lossy`, which does the same.
        ("not-utf8", new byte[] { 0xff, 0xfe }),
        ("not-utf8-with-abc", new byte[] { 0xff, 0x61, 0xfe }),
        // The module's own name and charter, the two fields 12078 and 12079
        // decode, as a viewer would send them: the name terminated and the
        // charter terminated, and the charter carrying an interior NUL the way
        // a paste from a text field can.
        ("row-name", Encoding.UTF8.GetBytes("Test Group\0")),
        ("row-charter", Encoding.UTF8.GetBytes("A charter\0")),
        ("row-charter-nul", Encoding.UTF8.GetBytes("A\0charter")),
    };
    foreach ((string name, byte[] input) in cases)
    {
        string decoded = Utils.BytesToString(input);
        writer.Write(
            $"bs {name} in={Convert.ToHexString(input)} "
            + $"out={Out(Encoding.UTF8.GetBytes(decoded))}\n");
    }
}

void WritePackets(StreamWriter writer)
{
    // The five literals `GroupsModule.CreateGroup` sends, verbatim from the
    // C#. The level text is `String.Format`'s at 987 over `m_levelGroupCreate`,
    // whose field initialiser is 0 (57) and whose configured value `Initialise`
    // reads at 89; both the shipped zero and a raised five are recorded, because
    // the row closes on the text and not on the number. The funds text (999) is
    // recorded although `SampleMoneyModule.GroupCreationCharge` is the constant
    // 0 (115-118) and `AmountCovered` the constant true (792-795), so the branch
    // cannot run at the pin: the row names it, and a recording of it costs
    // nothing. The last is the service's own reason, the fifth message (1019) —
    // the local connector's SQLite store answers "A group with that name already
    // exists" (`fixtures/groups/service.json`'s `putgroup add duplicate name`
    // step), a different string from the module's own at 974, and the remote
    // connector forwards Robust's text unchanged
    // (`GroupsServiceRemoteConnectorModule.cs` 152-166), so this is the shape a
    // grid reason takes.
    const string duplicateName = "A group with the same name already exists.";
    const string successMessage = "Group created successfully";
    const string funds = "Insufficient funds to create a group.";
    const string serviceReason = "A group with that name already exists";
    static string level(int required) =>
        $"Insufficient permissions to create a group. Requires level {required}";

    UUID agent = UUID.Parse("11111111-2222-3333-4444-555555555555");
    UUID session = UUID.Parse("66666666-7777-8888-9999-aaaaaaaaaaaa");
    UUID created = UUID.Parse("12345678-1234-5678-1234-567812345678");
    UUID insignia = UUID.Parse("9e8d7c6b-5a49-4837-2615-04f3e2d1c0b9");

    // The (339) as `HandleCreateGroupRequest` receives it: the agent data the
    // packet carries and the `valid_packet_ids` check requires to agree with it,
    // then the eight `GroupData` fields in the template's order (7477-7491).
    // `Name` is `Variable 1` and `Charter` `Variable 2`, so each is written
    // through the one-argument overload exactly as the viewer wrote it.
    CreateGroupRequestPacket request = new();
    request.AgentData.AgentID = agent;
    request.AgentData.SessionID = session;
    request.GroupData.Name = Utils.StringToBytes("Test Group");
    request.GroupData.Charter = Utils.StringToBytes("A charter for the group");
    request.GroupData.ShowInList = true;
    request.GroupData.InsigniaID = insignia;
    request.GroupData.MembershipFee = 250;
    request.GroupData.OpenEnrollment = true;
    request.GroupData.AllowPublish = false;
    request.GroupData.MaturePublish = false;
    Packet(writer, "create-request-basic", request,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("name", Hex("Test Group")),
        ("charter", Hex("A charter for the group")),
        ("showinlist", "1"),
        ("insignia", insignia.ToString()),
        ("fee", "250"),
        ("openenrollment", "1"),
        ("allowpublish", "0"),
        ("maturepublish", "0"));

    // The two empty text fields, the shape a viewer's blank name reaches.
    request = new();
    request.AgentData.AgentID = agent;
    request.AgentData.SessionID = session;
    request.GroupData.Name = Utils.StringToBytes("");
    request.GroupData.Charter = Utils.StringToBytes("");
    request.GroupData.ShowInList = false;
    request.GroupData.InsigniaID = UUID.Zero;
    request.GroupData.MembershipFee = 0;
    request.GroupData.OpenEnrollment = false;
    request.GroupData.AllowPublish = false;
    request.GroupData.MaturePublish = false;
    Packet(writer, "create-request-empty-texts", request,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("name", Hex("")),
        ("charter", Hex("")),
        ("showinlist", "0"),
        ("insignia", UUID.Zero.ToString()),
        ("fee", "0"),
        ("openenrollment", "0"),
        ("allowpublish", "0"),
        ("maturepublish", "0"));

    // Multi-byte text in both fields. `Name` is `Variable 1` and `Charter`
    // `Variable 2`, and both count **bytes**, not characters: the five-character
    // name goes out as eight counted bytes once `StringToBytes` has terminated
    // it, and the charter's count is a little-endian u16 over its byte length.
    // A reader that counted characters would be short on both. The interior NUL
    // is the case after this one, and it cannot be written through
    // `StringToBytes`.
    request = new();
    request.AgentData.AgentID = agent;
    request.AgentData.SessionID = session;
    request.GroupData.Name = Utils.StringToBytes("Grüße");
    request.GroupData.Charter = Utils.StringToBytes("Ünicode çharter");
    request.GroupData.ShowInList = true;
    request.GroupData.InsigniaID = insignia;
    request.GroupData.MembershipFee = -1;
    request.GroupData.OpenEnrollment = false;
    request.GroupData.AllowPublish = true;
    request.GroupData.MaturePublish = true;
    Packet(writer, "create-request-utf8-texts", request,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("name", Hex("Grüße")),
        ("charter", Hex("Ünicode çharter")),
        ("showinlist", "1"),
        ("insignia", insignia.ToString()),
        ("fee", "-1"),
        ("openenrollment", "0"),
        ("allowpublish", "1"),
        ("maturepublish", "1"));

    // The (339) whose two text fields carry an interior NUL, the shape a paste
    // from a text field reaches. `Utils.StringToBytes` cannot write one — it
    // terminates the string and zero-fills past it — so both fields' bytes are
    // assigned directly, text plus its one terminator, and the assembly's
    // `ToBytes()` counts and writes them as it does any `Variable` field.
    // `HandleCreateGroupRequest` decodes both with `Utils.BytesToString`
    // (12078-12079), which drops one trailing NUL and keeps everything before
    // it, so the name reaches the module as `Test`, NUL, `Group` and the charter
    // as `A`, NUL, `charter` — and not as the two characters before the first
    // NUL, which is what `Util.CleanString`'s cut and therefore
    // `ferroan_protocol::field_str` would answer. The `bs embedded-nul` rows
    // carry the same rule at the decoder alone; these two cases put it on the
    // wire, so a reader that took the wrong decoder reddens here and not only
    // in a unit test of the decoder.
    request = new();
    request.AgentData.AgentID = agent;
    request.AgentData.SessionID = session;
    request.GroupData.Name = Encoding.UTF8.GetBytes("Test\0Group\0");
    request.GroupData.Charter = Encoding.UTF8.GetBytes("A\0charter\0");
    request.GroupData.ShowInList = true;
    request.GroupData.InsigniaID = insignia;
    request.GroupData.MembershipFee = 250;
    request.GroupData.OpenEnrollment = true;
    request.GroupData.AllowPublish = false;
    request.GroupData.MaturePublish = false;
    Packet(writer, "create-request-interior-nul", request,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("name", Hex("Test\0Group")),
        ("charter", Hex("A\0charter")),
        ("showinlist", "1"),
        ("insignia", insignia.ToString()),
        ("fee", "250"),
        ("openenrollment", "1"),
        ("allowpublish", "0"),
        ("maturepublish", "0"));

    // The (341) `UpdateGroupInfo`, the seven `GroupData` fields (7524-7533)
    // with the `GroupID` where the (339) carries the `Name`.
    UpdateGroupInfoPacket update = new();
    update.AgentData.AgentID = agent;
    update.AgentData.SessionID = session;
    update.GroupData.GroupID = created;
    update.GroupData.Charter = Utils.StringToBytes("An updated charter");
    update.GroupData.ShowInList = false;
    update.GroupData.InsigniaID = insignia;
    update.GroupData.MembershipFee = 0;
    update.GroupData.OpenEnrollment = true;
    update.GroupData.AllowPublish = true;
    update.GroupData.MaturePublish = false;
    Packet(writer, "update-request-basic", update,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("groupid", created.ToString()),
        ("charter", Hex("An updated charter")),
        ("showinlist", "0"),
        ("insignia", insignia.ToString()),
        ("fee", "0"),
        ("openenrollment", "1"),
        ("allowpublish", "1"),
        ("maturepublish", "0"));

    update = new();
    update.AgentData.AgentID = agent;
    update.AgentData.SessionID = session;
    update.GroupData.GroupID = created;
    update.GroupData.Charter = Utils.StringToBytes("");
    update.GroupData.ShowInList = true;
    update.GroupData.InsigniaID = UUID.Zero;
    update.GroupData.MembershipFee = 1000;
    update.GroupData.OpenEnrollment = false;
    update.GroupData.AllowPublish = false;
    update.GroupData.MaturePublish = true;
    Packet(writer, "update-request-empty-charter", update,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("groupid", created.ToString()),
        ("charter", Hex("")),
        ("showinlist", "1"),
        ("insignia", UUID.Zero.ToString()),
        ("fee", "1000"),
        ("openenrollment", "0"),
        ("allowpublish", "0"),
        ("maturepublish", "1"));

    // The (341) whose charter carries an interior NUL, assigned directly for
    // the reason the (339) case above gives. `HandleUpdateGroupInfo` reads the
    // one text field at 12096 with the same `Utils.BytesToString`, so the
    // charter reaches `GroupsModule.UpdateGroupInfo` as `A`, NUL, `charter`.
    update = new();
    update.AgentData.AgentID = agent;
    update.AgentData.SessionID = session;
    update.GroupData.GroupID = created;
    update.GroupData.Charter = Encoding.UTF8.GetBytes("A\0charter\0");
    update.GroupData.ShowInList = false;
    update.GroupData.InsigniaID = insignia;
    update.GroupData.MembershipFee = 0;
    update.GroupData.OpenEnrollment = true;
    update.GroupData.AllowPublish = true;
    update.GroupData.MaturePublish = false;
    Packet(writer, "update-request-interior-nul", update,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("groupid", created.ToString()),
        ("charter", Hex("A\0charter")),
        ("showinlist", "0"),
        ("insignia", insignia.ToString()),
        ("fee", "0"),
        ("openenrollment", "1"),
        ("allowpublish", "1"),
        ("maturepublish", "0"));

    // The (370) `SetGroupAcceptNotices`, both blocks present: `Data` carries
    // the group and the accept flag, `NewData` the profile flag (8103-8118).
    SetGroupAcceptNoticesPacket notices = new();
    notices.AgentData.AgentID = agent;
    notices.AgentData.SessionID = session;
    notices.Data.GroupID = created;
    notices.Data.AcceptNotices = true;
    notices.NewData.ListInProfile = true;
    Packet(writer, "accept-notices-on", notices,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("groupid", created.ToString()),
        ("acceptnotices", "1"),
        ("listinprofile", "1"));

    notices = new();
    notices.AgentData.AgentID = agent;
    notices.AgentData.SessionID = session;
    notices.Data.GroupID = created;
    notices.Data.AcceptNotices = false;
    notices.NewData.ListInProfile = false;
    Packet(writer, "accept-notices-off", notices,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("groupid", created.ToString()),
        ("acceptnotices", "0"),
        ("listinprofile", "0"));

    // The two flags disagreeing. The cases above carry them equal, so a reader
    // that swapped the template's two BOOL fields — `AcceptNotices` at 8112 and
    // `ListInProfile` at 8116 — would answer the same bytes for every one of
    // them and no test would notice. This is the case that tells the two apart.
    notices = new();
    notices.AgentData.AgentID = agent;
    notices.AgentData.SessionID = session;
    notices.Data.GroupID = created;
    notices.Data.AcceptNotices = true;
    notices.NewData.ListInProfile = false;
    Packet(writer, "accept-notices-on-list-off", notices,
        ("agentid", agent.ToString()),
        ("sessionid", session.ToString()),
        ("groupid", created.ToString()),
        ("acceptnotices", "1"),
        ("listinprofile", "0"));

    // The five (340) replies, each field assigned exactly as
    // `SendCreateGroupReply` (4469-4481) assigns it: the requester's own agent
    // id, the group id or the zero, the success flag and the message through
    // the one-argument overload. The refusal cases carry `UUID.Zero` because
    // 974, 987, 999 and 1019 all pass it.
    Reply(writer, "reply-created", agent, created, true, successMessage);
    Reply(writer, "reply-duplicate-name", agent, UUID.Zero, false, duplicateName);
    Reply(writer, "reply-level-zero", agent, UUID.Zero, false, level(0));
    Reply(writer, "reply-level-five", agent, UUID.Zero, false, level(5));
    Reply(writer, "reply-insufficient-funds", agent, UUID.Zero, false, funds);
    Reply(writer, "reply-service-reason", agent, UUID.Zero, false, serviceReason);

    // The empty message: the one-argument overload answers an empty array, so
    // the field carries a length byte of zero and no content. A refusal whose
    // reason the service left empty reaches this shape: `GroupsService.CreateGroup`
    // initialises `reason` at 172 and its `StoreGroup` failure returns the zero id
    // at 197-198 without writing one.
    Reply(writer, "reply-empty-message", agent, UUID.Zero, false, "");

    // And the 300-character message, the shape TB298 records inside a real
    // packet: the array is the whole input's UTF-8 length plus one under a
    // `Variable 1` count byte, so the count is 45 and the packet desynchronizes
    // past 255. Recorded, not ported — Ferroan cuts under
    // `client.group-reply-bytes` and its test holds the two answers side by
    // side, the assembly's and its own.
    string longMessage = new('x', 300);
    Reply(writer, "reply-message-past-the-field", agent, created, true, longMessage);

    // The (135) `SendAgentAlertMessage(reason, false)` the false update return
    // raises (957). Both connectors leave `reason` empty, so the slash rule at
    // 3232-3243 prepends its "/" to the empty string and the field carries
    // "/". The rule itself is recorded whole in `fixtures/alert-bytes`; this
    // case is the packet it lands in.
    AgentAlertMessagePacket alert = new();
    alert.AgentData.AgentID = agent;
    alert.AlertData.Modal = false;
    alert.AlertData.Message = Utils.StringToBytes("/", 255);
    Packet(writer, "alert-update-reason", alert,
        ("agentid", agent.ToString()),
        ("modal", "0"),
        ("message", Hex("/")));
}

/// One (340) reply, the four assignments `SendCreateGroupReply` makes and
/// nothing else. The recorded `in=` line carries the message text so a
/// comparison cannot be matched to the wrong case.
void Reply(StreamWriter writer, string name, UUID agent, UUID group, bool success, string message)
{
    CreateGroupReplyPacket reply = new();
    reply.AgentData.AgentID = agent;
    reply.ReplyData.GroupID = group;
    reply.ReplyData.Success = success;
    reply.ReplyData.Message = Utils.StringToBytes(message);
    Packet(writer, name, reply,
        ("agentid", agent.ToString()),
        ("groupid", group.ToString()),
        ("success", success ? "1" : "0"),
        ("message", Hex(message)));
}

void Packet(StreamWriter writer, string name, Packet packet, params (string Key, string Value)[] inputs)
{
    writer.Write($"pkt {name}\n");
    writer.Write($"in {string.Join(' ', inputs.Select(input => $"{input.Key}={input.Value}"))}\n");
    writer.Write($"out {Convert.ToHexString(packet.ToBytes())}\n");
}

static string Hex(string text) => Convert.ToHexString(Encoding.UTF8.GetBytes(text));

static string Out(byte[] bytes) => bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);