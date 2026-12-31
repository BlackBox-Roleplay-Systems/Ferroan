// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q756 (P5.23j): the Hypergrid groups connector's arrival decision table.
//
// The row names Addons/OpenSim.Addons.Groups/Hypergrid/GroupsServiceHGConnectorModule.cs
// 86–88 and 162–179 and Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs
// GetMessages 99–117 at OpenSim-NGC/OpenSim-Tranquillity
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10). This oracle records what
// the handler at 165–179 decides for each gate combination and fetch answer,
// and what the fetch at 99–117 consumes.
//
// The module class is not executed: OnCompleteMovementToRegion reads a
// ScenePresence off a live client's SceneAgent, the scene's
// AuthenticateHandler and two module handles, so running it needs a whole
// region. The transcription below follows the pin's lines in the pin's order,
// the stance tools/instant-message-oracle takes for MessageTransferModule's
// outbound send, which reaches PresenceService, GridService and a worker
// thread; that fixture executes the module's inbound handler and transcribes
// the send for this reason and no other. The constants it transcribes are
// cited, not read: Constants.TeleportFlags.ViaHGLogin is 1 << 30
// (Source/OpenSim.Framework/Constants.cs 152) and the connector's Name is
// "Groups HG Service Connector" (86–88).
//
// The risk that carries, stated rather than left to the reader: the Rust port
// and this transcription are one reading of 165–179, so a misreading of those
// lines passes both sides. The digest records that the two agree and that the
// table covers every condition the row names, not that the reading is the
// pin's. The departure from D13's letter — an oracle must run OpenMetaverse,
// Nini or Tranquillity C# code to produce the expected result — is booked as
// D261 (docs/DECISIONS.md). What would settle it is the row's own closing,
// a two-grid live setup against C#, which needs the second grid P1.14a has
// not landed; building the pin's connector instead needs a whole region
// (ScenePresence, IClientAPI, the scene's AuthenticateHandler, the module
// loader). docs/found/Q756.md records both, and the fetch described below is
// the pin's compiled code, not a reading.
//
// The fetch's own behaviour — the stored set decoded, then the rows deleted,
// and no delete when the set is empty — is the pin's real code, recorded by
// tools/offlineim-oracle in fixtures/offlineim/service.json against the
// compiled OfflineIMService and the three im_offline stores. This oracle
// records the contract the connector relies on: the delete runs exactly when
// the fetch returned a set (104–105 answers before the delete on no rows,
// 116–117 deletes after them), and a closed gate never reaches the fetch, so
// it never consumes the stored set.
//
// The program regenerates only: each run writes
// fixtures/hg-arrival/{digest.json,literals.json} from cases.json, and there is
// no compare mode — every run rewrites the two files whether or not the
// recording still matches. The comparison lives in
// crates/ferroan-region/tests/hg_arrival_fixtures.rs, which rebuilds each line
// from the region's handler and checks both files, so that is what a changed
// case or a changed handler has to pass. Run it on .NET 10.0.14 from the
// repository root; `dotnet run` will not do, because the installed SDK
// (10.0.114) rolls the runtime forward to 10.0.15 and the check below refuses
// it:
//
//   dotnet build tools/hg-arrival-oracle
//   dotnet exec --fx-version 10.0.14 .scratch/hg-arrival-oracle/Debug/HgArrivalOracle.dll \
//     fixtures/hg-arrival/cases.json \
//     fixtures/hg-arrival/digest.json \
//     fixtures/hg-arrival/literals.json

using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

if (args.Length < 3)
{
    Console.Error.WriteLine("usage: HgArrivalOracle cases.json digest.json literals.json");
    return 1;
}

var description = System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.14", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

// Constants.cs 152: ViaHGLogin = 1 << 30. The handler tests the bit, not the
// word: (aCircuit.teleportFlags & (uint)Constants.TeleportFlags.ViaHGLogin) != 0.
const uint ViaHgLogin = 1u << 30;

JsonDocument document;
try
{
    document = JsonDocument.Parse(File.ReadAllText(args[0]));
}
catch (Exception ex)
{
    Console.Error.WriteLine(ex.Message);
    return 1;
}

if (document.RootElement.ValueKind != JsonValueKind.Array || document.RootElement.GetArrayLength() == 0)
{
    Console.Error.WriteLine("no cases");
    return 1;
}

var canonical = new StringBuilder();
var lines = new List<(string Id, string Line)>();
foreach (var item in document.RootElement.EnumerateArray())
{
    string id = item.GetProperty("id").GetString();
    string line = Arrive(item);
    lines.Add((id, line));
    canonical.Append(line);
    canonical.Append('\n');
}

string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(canonical.ToString()))).ToLowerInvariant();
var digestJson = new Dictionary<string, object>
{
    ["runtime"] = "10.0.14",
    ["pin"] = "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
    ["module"] = "Addons/OpenSim.Addons.Groups/Hypergrid/GroupsServiceHGConnectorModule.cs 162-179",
    ["fetch"] = "Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs 99-117",
    ["via_hg_login"] = ViaHgLogin.ToString(CultureInfo.InvariantCulture),
    ["cases"] = lines.Count,
    ["digest"] = digest,
};
// The lines a reader quotes: the order case, the three gate refusals the row
// names first, and the two answers that forward nothing on an open gate.
var literalIds = new HashSet<string>
{
    "open-two", "npc", "null-circuit", "other-bit", "open-null-list", "open-empty-list",
    "closed-with-set", "bit-and-via-login",
};
var literalCases = new List<object>();
foreach (var row in lines)
{
    if (literalIds.Contains(row.Id))
        literalCases.Add(new Dictionary<string, string> { ["id"] = row.Id, ["line"] = row.Line });
}
var literalJson = new Dictionary<string, object> { ["cases"] = literalCases };
var options = new JsonSerializerOptions { WriteIndented = true };
File.WriteAllText(args[1], JsonSerializer.Serialize(digestJson, options) + "\n");
File.WriteAllText(args[2], JsonSerializer.Serialize(literalJson, options) + "\n");
Console.WriteLine(digest);
Console.WriteLine("cases " + lines.Count.ToString(CultureInfo.InvariantCulture));
return 0;

/// One case: the handler at 165–179 over the case's gates and fetch answer.
///
/// The transcription keeps the pin's order and its short-circuit: the `if` at
/// 172–173 wraps the GetMessages call at 175, so a closed gate never fetches
/// and never consumes the stored set (the pin's delete at OfflineIMService.cs
/// 116–117 runs inside the fetch). 176's count test answers the same loop zero
/// times for an empty list, so it carries no behaviour of its own.
static string Arrive(JsonElement item)
{
    string id = item.GetProperty("id").GetString();

    // 167: if (client.SceneAgent is ScenePresence sp)
    bool sceneAgent = Bool(item, "scene_agent");
    // 169: if (sp.PresenceType != PresenceType.Npc)
    bool npc = Bool(item, "npc");
    // 171: AgentCircuitData aCircuit = ...GetAgentCircuitData(client.AgentId);
    JsonElement circuit = item.GetProperty("circuit");
    bool hasCircuit = circuit.ValueKind != JsonValueKind.Null;
    uint flags = hasCircuit ? circuit.GetProperty("teleport_flags").GetUInt32() : 0;
    // 173: m_OfflineIM != null && m_Messaging != null
    bool offlineIm = Bool(item, "offline_im");
    bool messaging = Bool(item, "messaging");

    bool fetched = sceneAgent
        && !npc
        && hasCircuit
        && (flags & ViaHgLogin) != 0
        && offlineIm
        && messaging;

    // 175: List<GridInstantMessage> ims = m_OfflineIM.GetMessages(aCircuit.AgentID);
    // The answer is the case's, shaped by the pin's service: `null` is the
    // interface's null answer, an empty list the stock service's answer for a
    // principal with no rows (OfflineIMService.cs 104–105), and a set the rows
    // it holds decoded (107–114). The service then deletes them (116–117).
    JsonElement answer = item.GetProperty("answer");
    bool nullAnswer = answer.ValueKind == JsonValueKind.Null;
    var messages = new List<JsonElement>();
    if (!nullAnswer)
    {
        foreach (var element in answer.GetProperty("messages").EnumerateArray())
            messages.Add(element);
    }

    // The delete runs exactly when the fetch returned a set: 104–105 answers
    // before the delete when the store holds nothing, and a closed gate never
    // reaches the fetch.
    bool consumed = fetched && messages.Count > 0;

    // 176–178: if (ims != null && ims.Count > 0)
    //     foreach (GridInstantMessage im in ims)
    //         m_Messaging.SendInstantMessage(im, delegate(bool success) { });
    var forwarded = new List<string>();
    if (fetched && messages.Count > 0)
    {
        foreach (var message in messages)
            forwarded.Add(Message(message));
    }

    string answerWord = nullAnswer
        ? "null"
        : messages.Count == 0 ? "empty" : "set:" + messages.Count.ToString(CultureInfo.InvariantCulture);
    var line = new StringBuilder();
    line.Append("ARRIVAL ").Append(id)
        .Append(" scene=").Append(YesNo(sceneAgent))
        .Append(" npc=").Append(YesNo(npc))
        .Append(" circuit=").Append(hasCircuit ? flags.ToString(CultureInfo.InvariantCulture) : "none")
        .Append(" offline=").Append(YesNo(offlineIm))
        .Append(" messaging=").Append(YesNo(messaging))
        .Append(" answer=").Append(answerWord)
        .Append(" fetched=").Append(YesNo(fetched))
        .Append(" consumed=").Append(YesNo(consumed))
        .Append(" forwarded=").Append(forwarded.Count.ToString(CultureInfo.InvariantCulture));
    foreach (string sent in forwarded)
        line.Append(' ').Append(sent);
    return line.ToString();
}

/// One stored message as the handler passes it to SendInstantMessage: the
/// fields the GridInstantMessage carries and the row's stored text decodes
/// into. The pin's callback ignores the send's result, so no result is
/// recorded; the routing itself is MessageTransferModule's, recorded by
/// tools/instant-message-oracle.
static string Message(JsonElement message)
{
    string from = Guid.Parse(message.GetProperty("from").GetString()).ToString();
    string to = Guid.Parse(message.GetProperty("to").GetString()).ToString();
    byte dialog = message.GetProperty("dialog").GetByte();
    byte offline = message.GetProperty("offline").GetByte();
    string text = message.GetProperty("message").GetString();
    return "(" + from + "," + to + ","
        + dialog.ToString(CultureInfo.InvariantCulture) + ","
        + offline.ToString(CultureInfo.InvariantCulture) + ","
        + text + ")";
}

static bool Bool(JsonElement item, string name)
{
    return item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.True;
}

static string YesNo(bool value) => value ? "yes" : "no";