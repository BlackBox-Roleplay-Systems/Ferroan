// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Calls Tranquillity's ServerUtils and writes the strings it returns.
// tools/http-oracle does not copy that C# source.

using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Server.Base;

namespace Ferroan.HttpOracle;

static class Program
{
    const string FormatLine = "format 1";

    static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NewLine = "\n"
    };

    static int Main(string[] args)
    {
        if (args.Length != 4
            || args[2] != "--revision"
            || (args[0] != "generate" && args[0] != "verify" && args[0] != "status-generate" && args[0] != "status-verify" && args[0] != "auth-generate" && args[0] != "auth-verify" && args[0] != "estate-generate" && args[0] != "estate-verify" && args[0] != "map-generate" && args[0] != "map-verify" && args[0] != "move-reply-generate" && args[0] != "move-reply-verify"))
        {
            Console.Error.WriteLine("usage: HttpOracle generate|verify|status-generate|status-verify|auth-generate|auth-verify|estate-generate|estate-verify|map-generate|map-verify|move-reply-generate|move-reply-verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        string revision = args[3];
        if (revision.Length != 40 || revision.Any(ch => !Uri.IsHexDigit(ch)))
        {
            Console.Error.WriteLine("revision must be 40 hex characters");
            return 1;
        }
        try
        {
            if (args[0].StartsWith("auth-", StringComparison.Ordinal))
            {
                AuthCases.Run(directory, revision, args[0] == "auth-generate");
                return 0;
            }
            if (args[0].StartsWith("estate-", StringComparison.Ordinal))
            {
                EstateCases.Run(directory, revision, args[0] == "estate-generate");
                // The estate handler's two home methods end at a pre-start
                // whose flag byte is the pin's `ViaLocation`; that value is
                // measured here beside the handler's answers (Q663).
                TeleportFlagValues.Run(directory, revision, args[0] == "estate-generate");
                return 0;
            }
            if (args[0].StartsWith("map-", StringComparison.Ordinal))
            {
                // The region's map upload (Q675, P5.59): what the pin's real
                // MapImageServicesConnector posts to <uri>/map and what it makes
                // of the answer.
                MapCases.Run(directory, revision, args[0] == "map-generate");
                // And the row's acceptance fetch: the pin's own map image
                // service taking a tile Ferroan's production worker drew and
                // posting it, and handing it back.
                MapServiceCases.Run(directory, revision, args[0] == "map-generate");
                return 0;
            }
            if (args[0].StartsWith("status-", StringComparison.Ordinal))
            {
                StatusCases.Run(directory, revision, args[0] == "status-generate");
                return 0;
            }
            if (args[0].StartsWith("move-reply-", StringComparison.Ordinal))
            {
                // The region's move and its read-backs through the pin's own
                // inventory connector, over a responder that injects one reply
                // (Q854): what `MoveItems` does when the service answers a
                // document the reader cannot parse, beside what `GetItem` does
                // with the same document.
                MoveReplyCases.Run(directory, revision, args[0] == "move-reply-generate");
                return 0;
            }
            if (args[0] == "generate")
                Generate(directory, revision);
            else
                Verify(directory, revision);
        }
        catch (Exception exception)
        {
            Console.Error.WriteLine(exception);
            return 1;
        }
        return 0;
    }

    static void Generate(string directory, string revision)
    {
        string scratch = directory + ".partial";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        WriteTree(scratch, revision);
        Publish(scratch, directory);
        Console.WriteLine("generate: " + Cases.Build().Count + " http cases");
    }

    static void Verify(string directory, string revision)
    {
        string scratch = directory + ".verify";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        WriteTree(scratch, revision);
        CompareTrees(scratch, directory);
        Directory.Delete(scratch, true);
        Console.WriteLine("verify: " + Cases.Build().Count + " http cases match ServerUtils");
    }

    static void WriteTree(string directory, string revision)
    {
        List<string> manifest = [FormatLine, "revision " + revision, "source ServerUtils.cs", ""];
        foreach (Case item in Cases.Build())
        {
            manifest.Add(item.Id);
            string first = Execute(item);
            string second = Execute(item);
            if (first != second)
                throw new InvalidOperationException(item.Id + " differed between two calls");
            File.WriteAllText(Path.Combine(directory, item.Id + ".json"), first, Utf8());
        }
        File.WriteAllText(Path.Combine(directory, "manifest.txt"), string.Join("\n", manifest) + "\n", Utf8());
    }

    static string Execute(Case item)
    {
        JsonObject doc = new()
        {
            ["kind"] = item.Kind
        };
        try
        {
            if (item.Kind is "query-parse" or "xml-parse")
            {
                doc["input"] = item.Raw;
                if (item.Kind == "query-parse")
                {
                    Dictionary<string, object> parsed = ServerUtils.ParseQueryString(item.Raw);
                    doc["parsed"] = DescribeMap(parsed);
                    doc["built"] = ServerUtils.BuildQueryString(parsed);
                }
                else
                {
                    doc["parsed"] = DescribeMap(ServerUtils.ParseXmlResponse(item.Raw));
                }
            }
            else if (item.Kind == "query-build")
            {
                doc["input"] = DescribeMap(item.Value);
                doc["built"] = ServerUtils.BuildQueryString(item.Value);
            }
            else if (item.Kind == "xml-build")
            {
                doc["input"] = DescribeMap(item.Value);
                string xml = ServerUtils.BuildXmlResponse(item.Value);
                doc["built"] = xml;
                doc["parsed"] = DescribeMap(ServerUtils.ParseXmlResponse(xml));
            }
            else if (item.Kind == "xml-stream-parse")
            {
                // Q854. Both overloads over the same bytes. The `string` one
                // (509-526) catches at 520 and returns `[]` at 525; the `Stream`
                // one (537-545) has nothing to catch with, so its reading is
                // recorded beside the other's rather than folded into it.
                doc["input"] = item.Raw;
                doc["string_parsed"] = DescribeMap(ServerUtils.ParseXmlResponse(item.Raw));
                try
                {
                    using MemoryStream stream = new(Encoding.UTF8.GetBytes(item.Raw));
                    doc["stream_parsed"] = DescribeMap(ServerUtils.ParseXmlResponse(stream));
                }
                catch (Exception exception)
                {
                    doc["stream_error"] = exception.GetType().Name;
                }
            }
            else
            {
                throw new InvalidOperationException("unknown kind " + item.Kind);
            }
        }
        catch (Exception exception)
        {
            doc["error"] = exception.GetType().Name;
        }
        return JsonSerializer.Serialize(doc, JsonOptions) + "\n";
    }

    static JsonObject DescribeMap(Dictionary<string, object> map)
    {
        JsonObject obj = [];
        foreach (KeyValuePair<string, object> pair in map)
            obj[pair.Key] = Describe(pair.Value);
        return obj;
    }

    static JsonObject Describe(object value)
    {
        switch (value)
        {
            case null:
                return new JsonObject { ["t"] = "null" };
            case string text:
                return new JsonObject { ["t"] = "str", ["v"] = text };
            case bool flag:
                return new JsonObject { ["t"] = "bool", ["v"] = flag };
            case int number:
                return new JsonObject { ["t"] = "int", ["v"] = number };
            case UUID uuid:
                return new JsonObject { ["t"] = "uuid", ["v"] = uuid.ToString() };
            case List<string> list:
                JsonArray items = [];
                foreach (string item in list)
                    items.Add(item);
                return new JsonObject { ["t"] = "list", ["v"] = items };
            case Dictionary<string, object> map:
                return new JsonObject { ["t"] = "map", ["v"] = DescribeMap(map) };
            default:
                throw new InvalidOperationException("unexpected " + value.GetType().FullName);
        }
    }

    static void Publish(string scratch, string directory)
    {
        if (Directory.Exists(directory))
            Directory.Delete(directory, true);
        Directory.Move(scratch, directory);
    }

    static void CompareTrees(string scratch, string directory)
    {
        foreach (string produced in Directory.GetFiles(scratch))
        {
            string name = Path.GetFileName(produced);
            string committed = Path.Combine(directory, name);
            if (!File.Exists(committed))
                throw new InvalidOperationException("missing committed file " + name);
            byte[] left = File.ReadAllBytes(produced);
            byte[] right = File.ReadAllBytes(committed);
            if (!left.AsSpan().SequenceEqual(right))
                throw new InvalidOperationException(name + " does not match ServerUtils");
        }
        foreach (string committed in Directory.GetFiles(directory))
        {
            string name = Path.GetFileName(committed);
            if (!File.Exists(Path.Combine(scratch, name)))
                throw new InvalidOperationException("unexpected committed file " + name);
        }
    }

    static UTF8Encoding Utf8() => new(encoderShouldEmitUTF8Identifier: false);
}
