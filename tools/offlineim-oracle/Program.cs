// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// One IOfflineIMData call against a database Tranquillity already migrated,
// or the POST /offlineim sequence through the pinned Robust connector.
// stdout of a store call is one JSON object. The connection string stays in
// the environment and is not printed.

using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Data;

if (args.Length == 5 && args[0] == "service"
    && ushort.TryParse(args[3], out var port) && port != 0)
{
    try
    {
        return ServiceCases.Run(args[1], args[2], port, args[4]);
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
}

// The two OpenMetaverse conversions OfflineIMDataUtils makes on a BinaryBucket
// and a Position are not documented at the pin, so they are probed rather than
// assumed. Neither needs a database. `hex` reads a JSON array of strings and
// writes what HexStringToBytes(s, true) returns for each; `out` reads the same
// array and writes what BytesToHexString and Vector3.Parse(s).ToString() make
// of it. tools/offlineim-oracle/README.md records the commands and the results
// the Rust conversions in message.rs were written from.
if (args.Length == 1 && args[0] is "hex" or "out")
{
    bool bucket = args[0] == "hex";
    try
    {
        string text = ReadBounded("json");
        JsonNode node = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
        var array = new JsonArray();
        if (node is not JsonArray inputs)
            throw new InvalidOperationException("json is not an array");
        foreach (JsonNode input in inputs)
        {
            string value = input?.GetValue<string>() ?? "";
            var entry = new JsonObject { ["input"] = value };
            try
            {
                byte[] bytes = Utils.HexStringToBytes(value, true);
                if (bucket)
                    entry["bytes"] = Convert.ToHexString(bytes);
                else
                {
                    entry["bucket"] = Utils.BytesToHexString(bytes, bytes.Length, null);
                    entry["position"] = Vector3.Parse(value).ToString();
                }
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        Write(new JsonObject { [args[0]] = array });
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
    return 0;
}

// What the pinned serializer writes for one message text, so the escaping of
// the characters XML treats awkwardly is read off the writer rather than
// guessed. stdin is the text, stdout is the whole document in hex.
if (args.Length == 1 && args[0] == "xml")
{
    try
    {
        string text = ReadBounded("text");
        Console.WriteLine(Convert.ToHexStringLower(
            OpenSim.Framework.Util.UTF8NoBomEncoding.GetBytes(ServiceCases.Xml(text))));
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
    return 0;
}

// What the pinned serializer writes for an all-default GridInstantMessage.
// No store step reaches that document — a store always names its recipient —
// so the port's default encoder is checked against this capture: stdout is
// the whole document in hex, and no input is read.
if (args.Length == 1 && args[0] == "xml-default")
{
    try
    {
        Console.WriteLine(Convert.ToHexStringLower(
            OpenSim.Framework.Util.UTF8NoBomEncoding.GetBytes(ServiceCases.XmlAllDefault())));
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
    return 0;
}

if (args.Length != 1 || args[0] is not ("get" or "store" or "count" or "deleteold"))
{
    Console.Error.WriteLine(
        "usage: OfflineIMOracle get|store|count|deleteold|hex|out|xml|xml-default, or "
        + "service generate|verify <pin> <port> <fixture>");
    return 2;
}

string backend = Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_BACKEND") ?? "";
string ado = Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_ADO") ?? "";
string realm = Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_REALM");
if (string.IsNullOrEmpty(realm))
    realm = "im_offline";
if (backend.Length == 0 || ado.Length == 0)
{
    Console.Error.WriteLine("FERROAN_OFFLINEIM_BACKEND and FERROAN_OFFLINEIM_ADO are required");
    return 2;
}

try
{
    string text = ReadBounded("json");
    IOfflineIMData plugin = Open(backend, ado, realm);
    switch (args[0])
    {
        case "get":
            JsonNode body = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
            Write(new JsonObject { ["rows"] = Rows(plugin.Get("PrincipalID", Text(body, "principal"))) });
            break;
        case "store":
            JsonNode store = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
            Write(new JsonObject { ["stored"] = plugin.Store(ToData(store)) });
            break;
        case "count":
            JsonNode count = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
            Write(new JsonObject { ["count"] = plugin.GetCount("PrincipalID", Text(count, "principal")) });
            break;
        case "deleteold":
            plugin.DeleteOld();
            Write(new JsonObject { ["deleted_old"] = true });
            break;
        default:
            Console.Error.WriteLine("unknown offline IM operation");
            return 2;
    }
}
catch (Exception error)
{
    Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
    return 1;
}

return 0;

static IOfflineIMData Open(string backend, string ado, string realm) => backend switch
{
    "sqlite" => new OpenSim.Data.SQLite.SQLiteOfflineIMData(ado, realm),
    "mysql" => new OpenSim.Data.MySQL.MySQLOfflineIMData(ado, realm),
    "postgres" => new OpenSim.Data.PGSQL.PGSQLOfflineIMData(ado, realm),
    _ => throw new InvalidOperationException("backend must be sqlite, mysql or postgres"),
};

static JsonArray Rows(OfflineIMData[] rows)
{
    var array = new JsonArray();
    if (rows == null)
        return array;
    foreach (OfflineIMData row in rows)
    {
        var data = new JsonObject();
        if (row.Data != null)
        {
            foreach (KeyValuePair<string, string> pair in row.Data)
                data[pair.Key] = pair.Value ?? "";
        }
        array.Add(new JsonObject
        {
            ["principal"] = row.PrincipalID.ToString(),
            ["from"] = row.FromID.ToString(),
            ["data"] = data,
        });
    }
    return array;
}

static OfflineIMData ToData(JsonNode body)
{
    var data = new Dictionary<string, string>();
    if (body["data"] is JsonObject fields)
    {
        foreach (KeyValuePair<string, JsonNode> pair in fields)
            data[pair.Key] = pair.Value == null ? "" : pair.Value.GetValue<string>();
    }
    return new OfflineIMData
    {
        PrincipalID = UUID.Parse(Text(body, "principal")),
        FromID = UUID.Parse(Text(body, "from")),
        Data = data,
    };
}

static string Text(JsonNode body, string name)
{
    var value = body[name] ?? throw new InvalidOperationException("missing " + name);
    if (value is not JsonValue)
        throw new InvalidOperationException(name + " is not a string");
    return value.ToString().Trim('"');
}

static void Write(JsonObject obj) =>
    Console.WriteLine(obj.ToJsonString(new JsonSerializerOptions { WriteIndented = false }));

static string Scrub(string text)
{
    var lower = text.ToLowerInvariant();
    int at = lower.IndexOf("password", StringComparison.Ordinal);
    return at < 0 ? text : text[..at] + "password=redacted";
}

// The 1 MiB refusal at each read site is only a bound if it runs before the
// allocation it caps, and `Console.In.ReadToEnd()` buffers the whole of stdin
// first, so a body past the bound is fully allocated before the refusal
// arrives. Reading the pipe in fixed pieces is what makes the bound bite. This
// is the shape `tools/profiles-oracle/Program.cs` `ReadProbeBody` records, for
// the reason that file gives: the pieces come from `Console.In` itself, so the
// encoding and the decoder state are the ones `ReadToEnd` had, and so is the
// predicate — more than 1 MiB counted in characters — which is why no recorded
// fixture moves. `what` keeps each site's own refusal text.
static string ReadBounded(string what)
{
    const int limit = 1024 * 1024;
    var buffer = new char[limit + 1];
    int read = 0;
    while (read < buffer.Length)
    {
        int got = Console.In.ReadBlock(buffer, read, buffer.Length - read);
        if (got == 0)
            break;
        read += got;
    }
    if (read > limit)
        throw new InvalidOperationException($"{what} is larger than 1 MiB");
    return new string(buffer, 0, read);
}
