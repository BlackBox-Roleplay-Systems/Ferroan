// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Serializes AssetBase, AssetMetadata and the small XML values the asset
// handlers return, using Tranquillity's ServerUtils.SerializeResult.
// The C# types are not copied into this repository.

using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Xml;
using System.Xml.Serialization;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Server.Base;

namespace Ferroan.AssetOracle;

static class Program
{
    static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NewLine = "\n"
    };

    static int Main(string[] args)
    {
        if (args.Length > 0 && (args[0] == "db" || args[0] == "xdb" || args[0] == "fdb" || args[0] == "ffile"))
        {
            try
            {
                if (args[0] == "db")
                    return DbMode.Run(args);
                if (args[0] == "xdb")
                    return XdbMode.Run(args);
                if (args[0] == "fdb")
                    return FdbMode.Run(args);
                return FfileMode.Run(args);
            }
            catch (Exception exception)
            {
                Console.Error.WriteLine(DbMode.Scrub(exception.ToString()));
                return 1;
            }
        }

        if (args.Length != 4 || (args[0] != "generate" && args[0] != "verify") || args[2] != "--revision")
        {
            Console.Error.WriteLine("usage: AssetOracle generate|verify <directory> --revision <40 hex>");
            Console.Error.WriteLine("       AssetOracle db put|get|exists|delete|metadata");
            Console.Error.WriteLine("       AssetOracle xdb put|get|exists|delete|metadata");
            Console.Error.WriteLine("       AssetOracle fdb put|get|exists|delete|count|import");
            Console.Error.WriteLine("       AssetOracle ffile path|read|write|plain");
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

    // Committed files in the fixture directory that this generator does not
    // write. Generate carries them over; verify requires each one and refuses
    // any other file the generator did not write. README.md and .gitattributes
    // are documentation; the attributes file keeps the XML as binary so a raw
    // CR in element text survives checkout. pin10-xasset-race.json is the
    // MySQLXAssetData race response that `xdb exists` recorded at Pin10 (Q395);
    // pin8-xasset-race.json is the Pin8 response with the TB58 bug (QR18).
    static readonly string[] Carried = { "README.md", ".gitattributes", "pin8-xasset-race.json", "pin10-xasset-race.json" };

    static void Generate(string directory, string revision)
    {
        string scratch = directory + ".partial";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        int count = WriteTree(scratch, revision);
        if (Directory.Exists(directory))
        {
            foreach (string name in Carried)
            {
                string source = Path.Combine(directory, name);
                if (File.Exists(source))
                    File.Copy(source, Path.Combine(scratch, name));
            }
            Directory.Delete(directory, true);
        }
        Directory.Move(scratch, directory);
        Console.WriteLine("generate: " + count + " asset xml documents");
    }

    static void Verify(string directory, string revision)
    {
        string scratch = directory + ".verify";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        try
        {
            int count = WriteTree(scratch, revision);
            CompareBothWays(scratch, directory);
            RequireRejectedWithout(scratch, directory, "pin8-xasset-race.json");
            RequireRejectedWithout(scratch, directory, "pin10-xasset-race.json");
            RequireRejectedWithout(scratch, directory, "manifest.json");
            Console.WriteLine("verify: " + count + " asset xml documents match ServerUtils");
        }
        finally
        {
            if (Directory.Exists(scratch))
                Directory.Delete(scratch, true);
        }
    }

    // Generated files must match the committed ones, every carried file must
    // be committed, and the committed tree holds nothing else.
    static void CompareBothWays(string generated, string committed)
    {
        CompareTrees(generated, committed);
        foreach (string name in Carried)
        {
            if (!File.Exists(Path.Combine(committed, name)))
                throw new InvalidOperationException("missing carried " + name);
        }
        foreach (string path in Directory.GetFiles(committed, "*", SearchOption.AllDirectories))
        {
            string relative = Path.GetRelativePath(committed, path);
            if (Array.IndexOf(Carried, relative) >= 0)
                continue;
            if (!File.Exists(Path.Combine(generated, relative)))
                throw new InvalidOperationException("not generated and not carried: " + relative);
        }
    }

    // The compare must refuse a committed tree with one file taken away.
    static void RequireRejectedWithout(string generated, string committed, string relative)
    {
        string copy = committed + ".without";
        if (Directory.Exists(copy))
            Directory.Delete(copy, true);
        try
        {
            CopyTree(committed, copy);
            File.Delete(Path.Combine(copy, relative));
            try
            {
                CompareBothWays(generated, copy);
            }
            catch (InvalidOperationException rejected) when (rejected.Message.EndsWith(relative, StringComparison.Ordinal))
            {
                return;
            }
            throw new InvalidOperationException("verify accepted a tree without " + relative);
        }
        finally
        {
            if (Directory.Exists(copy))
                Directory.Delete(copy, true);
        }
    }

    static void CopyTree(string source, string destination)
    {
        foreach (string path in Directory.GetFiles(source, "*", SearchOption.AllDirectories))
        {
            string target = Path.Combine(destination, Path.GetRelativePath(source, path));
            Directory.CreateDirectory(Path.GetDirectoryName(target));
            File.Copy(path, target);
        }
    }

    static int WriteTree(string directory, string revision)
    {
        JsonArray cases = new();
        foreach (Sample sample in Samples())
        {
            AssetBase asset = sample.Build();
            byte[] assetXml = Serialize(new XmlSerializer(typeof(AssetBase)), asset);
            byte[] metaXml = Serialize(new XmlSerializer(typeof(AssetMetadata)), asset.Metadata);
            CheckRoundTrip(asset, assetXml, metaXml);
            Write(directory, "asset/" + sample.Id + ".xml", assetXml);
            Write(directory, "metadata/" + sample.Id + ".xml", metaXml);
            cases.Add(sample.Node("asset", "asset/" + sample.Id + ".xml"));
            cases.Add(sample.Node("metadata", "metadata/" + sample.Id + ".xml"));
        }

        Write(directory, "scalar/bool-true.xml", Serialize(new XmlSerializer(typeof(bool)), true));
        Write(directory, "scalar/bool-false.xml", Serialize(new XmlSerializer(typeof(bool)), false));
        string id = "00112233-4455-6677-8899-aabbccddeeff";
        Write(directory, "scalar/string-id.xml", Serialize(new XmlSerializer(typeof(string)), id));
        bool[] flags = { true, false, true };
        Write(directory, "scalar/bools.xml", Serialize(new XmlSerializer(typeof(bool[])), flags));
        string[] ids = { id, UUID.Zero.ToString() };
        Write(directory, "scalar/ids.xml", Serialize(new XmlSerializer(typeof(string[])), ids));
        Write(directory, "scalar/bools-empty.xml", Serialize(new XmlSerializer(typeof(bool[])), Array.Empty<bool>()));
        Write(directory, "scalar/ids-empty.xml", Serialize(new XmlSerializer(typeof(string[])), Array.Empty<string>()));
        cases.Add(Scalar("bool-true", "scalar/bool-true.xml"));
        cases.Add(Scalar("bool-false", "scalar/bool-false.xml"));
        cases.Add(Scalar("string-id", "scalar/string-id.xml"));
        cases.Add(Scalar("bools", "scalar/bools.xml"));
        cases.Add(Scalar("ids", "scalar/ids.xml"));
        cases.Add(Scalar("bools-empty", "scalar/bools-empty.xml"));
        cases.Add(Scalar("ids-empty", "scalar/ids-empty.xml"));

        JsonObject types = new();
        foreach (sbyte type in ContentTypes())
            types[type.ToString()] = SLUtil.SLAssetTypeToContentType(type);
        File.WriteAllText(
            Path.Combine(directory, "content-types.json"),
            types.ToJsonString(JsonOptions) + "\n");

        JsonObject manifest = new()
        {
            ["format"] = 1,
            ["tranquillity"] = revision,
            ["cases"] = cases
        };
        File.WriteAllText(Path.Combine(directory, "manifest.json"), manifest.ToJsonString(JsonOptions) + "\n");
        // TB1: flags 8 is not a named AssetFlags bit, and 9 mixes Maptile with
        // that bit. Each record is FromStored then the AssetServerGetHandler
        // document, not a manifest case.
        WriteFlagProbe(
            directory,
            revision,
            "unnamed-flags",
            "33333333-4444-5555-6666-777777777777",
            8);
        WriteFlagProbe(
            directory,
            revision,
            "mixed-flags",
            "33333333-4444-5555-6666-777777777778",
            9);
        WriteStoreReplies(directory, revision);
        PilotMode.Write(directory, revision);
        return cases.Count;
    }

    /// <summary>
    /// The store replies <c>AssetServicesConnector.Store</c> reads at 355, each
    /// written the way a service writes it and each read back through the pin's
    /// own reader at <c>WebUtil.cs</c> 1674 and 1712 —
    /// <c>XmlSerializer(typeof(string)).Deserialize</c> over the response stream,
    /// which is what <c>MakeRequest&lt;AssetBase, string&gt;</c> runs. The
    /// recorded answer is what that reader returned on the runtime this host
    /// carries, so <c>store-replies.json</c> is a capture and not Ferroan's
    /// reading of itself.
    /// </summary>
    /// <remarks>
    /// Q911's review marks two of these FIX: a replacement UUID serialized as a
    /// UTF-16 string document, which the decoder refused for want of UTF-8 and
    /// the reference answered with the replacement, and a UTF-8 <c>&lt;string
    /// &gt;</c> marked <c>xsi:nil="true"</c> and carrying a UUID, from which the
    /// reference answered null and the decoder assigned the UUID. The rest pin
    /// the rules those two sit in — which of the byte-order mark, the
    /// declaration's name and the bytes decides the encoding, and what a nil
    /// element still has to be — and the four the reference reads and Ferroan
    /// refuses are recorded here so the divergence is a fixture and not a claim.
    /// </remarks>
    static void WriteStoreReplies(string directory, string revision)
    {
        const string Xsi = "http://www.w3.org/2001/XMLSchema-instance";
        const string Id = "00112233-4455-6677-8899-aabbccddeeff";
        const string Replacement = "00000000-0000-0000-0000-000009110dea";
        // Util.UTF8, the encoding ServerUtils.SerializeResult writes with.
        Encoding utf8 = new UTF8Encoding(true);

        JsonArray cases = new();

        // The pin's writer over its own encoding, which is the document
        // scalar/string-id.xml already records, and over the two UTF-16 orders.
        AddReply(cases, "utf8-writer", SerializeResult(new XmlSerializer(typeof(string)), Id, utf8));
        AddReply(
            cases,
            "utf16le-writer-replacement",
            SerializeResult(new XmlSerializer(typeof(string)), Replacement, Encoding.Unicode));
        AddReply(
            cases,
            "utf16be-writer",
            SerializeResult(new XmlSerializer(typeof(string)), Id, Encoding.BigEndianUnicode));

        // The review's 186 bytes: the declaration and document in UTF-16LE with
        // no mark, which is what Encoding.Unicode.GetBytes writes and the only
        // thing that can decide the order.
        AddReply(
            cases,
            "utf16le-declaration-no-mark",
            Encoding.Unicode.GetBytes(Declaration("utf-16") + $"<string>{Id}</string>"));
        // The same 186 bytes carrying the replacement id, which is the body the
        // review serialized and says the reference answered with. Both ids are
        // 36 characters, so both documents are the length the review names.
        AddReply(
            cases,
            "utf16le-declaration-no-mark-replacement",
            Encoding.Unicode.GetBytes(Declaration("utf-16") + $"<string>{Replacement}</string>"));
        // The same document under a mark, in both orders.
        AddReply(
            cases,
            "utf16le-bom-no-declaration",
            Concat(Encoding.Unicode.GetPreamble(), Encoding.Unicode.GetBytes($"<string>{Id}</string>")));
        AddReply(
            cases,
            "utf16be-bom-no-declaration",
            Concat(
                Encoding.BigEndianUnicode.GetPreamble(),
                Encoding.BigEndianUnicode.GetBytes($"<string>{Id}</string>")));
        // No mark and no declaration, so the bytes alone decide.
        AddReply(cases, "utf16le-no-mark-no-declaration", Encoding.Unicode.GetBytes($"<string>{Id}</string>"));
        AddReply(
            cases,
            "utf16be-no-mark-no-declaration",
            Encoding.BigEndianUnicode.GetBytes($"<string>{Id}</string>"));
        // The two .NET names for the little-endian order over no mark and no
        // other evidence, and a non-ASCII character over the big-endian order's
        // bytes, so the decode is checked and not only the structure.
        AddReply(
            cases,
            "unicode-declaration-no-mark",
            Encoding.Unicode.GetBytes(Declaration("unicode") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "utf16be-no-mark-nonascii",
            Encoding.BigEndianUnicode.GetBytes($"<string>a{Id}\u00e9</string>"));

        // A mark over the other order's bytes, and a declaration over the other
        // order's bytes. Each is an error in the reference.
        AddReply(
            cases,
            "utf8-bom-over-utf16",
            Concat(utf8.GetPreamble(), Encoding.Unicode.GetBytes($"<string>{Id}</string>")));
        AddReply(
            cases,
            "utf16le-bom-over-utf8",
            Concat(Encoding.Unicode.GetPreamble(), Encoding.UTF8.GetBytes($"<string>{Id}</string>")));
        AddReply(
            cases,
            "utf16-declaration-over-utf8-bytes",
            Encoding.UTF8.GetBytes(Declaration("utf-16") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "utf16le-declaration-over-be-bytes",
            Encoding.BigEndianUnicode.GetBytes(Declaration("utf-16le") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "utf16be-declaration-over-le-bytes",
            Encoding.Unicode.GetBytes(Declaration("utf-16be") + $"<string>{Id}</string>"));
        // .NET's own names for the two UTF-16 orders, each over the other one's
        // bytes: `unicode` is little endian and `unicodefffe` big.
        AddReply(
            cases,
            "unicode-declaration-over-be-bytes",
            Encoding.BigEndianUnicode.GetBytes(Declaration("unicode") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "unicodefffe-declaration-over-le-bytes",
            Encoding.Unicode.GetBytes(Declaration("unicodefffe") + $"<string>{Id}</string>"));
        // A mark and a declaration that contradict each other.
        AddReply(
            cases,
            "utf8-bom-declaration-utf16",
            Concat(utf8.GetPreamble(), Encoding.UTF8.GetBytes(Declaration("utf-16") + $"<string>{Id}</string>")));
        AddReply(
            cases,
            "utf16le-bom-declaration-utf8",
            Concat(
                Encoding.Unicode.GetPreamble(),
                Encoding.Unicode.GetBytes(Declaration("utf-8") + $"<string>{Id}</string>")));
        // The declaration's own spelling: whitespace around each `=`, single
        // quotes, and no `encoding` attribute at all.
        AddReply(
            cases,
            "declaration-spaced-equals",
            Encoding.UTF8.GetBytes("<?xml version = \"1.0\" encoding = \"utf-16\" ?>\n" + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "declaration-single-quotes",
            Encoding.UTF8.GetBytes("<?xml version='1.0' encoding='utf-8'?>\n" + $"<string>{Id}</string>"));
        AddReply(cases, "declaration-no-encoding", Encoding.UTF8.GetBytes("<?xml version=\"1.0\"?>\n" + $"<string>{Id}</string>"));
        // A name that is not an encoding on this runtime, which the reference
        // throws on because the pin registers no code-page provider.
        AddReply(
            cases,
            "windows-1252-declaration",
            Encoding.UTF8.GetBytes(Declaration("windows-1252") + $"<string>{Id}</string>"));

        // The names the reference resolves and Ferroan does not. UTF-32 is
        // witnessed under a mark and under a declaration. The four single-byte
        // names are each witnessed twice, and the second row is the one that
        // matters: an ASCII-only body is valid UTF-8, so the reference reading it
        // in the name it declares and Ferroan refusing it are both answers about
        // the *name*. The high-byte rows are the shape a real reply would take, and
        // the two of them diverge differently, which the bytes recorded beside them
        // show: `iso-8859-1` keeps the 0xE9, so its body is 99 bytes and not UTF-8
        // and this decoder refuses the bytes before it ever reaches the name, while
        // `us-ascii` cannot encode the 0xE9 and writes `?` for it, so its body is
        // 97 bytes of valid ASCII and the refusal there is on the name alone.
        AddReply(
            cases,
            "utf32-mark",
            Concat(Encoding.UTF32.GetPreamble(), Encoding.UTF32.GetBytes(Declaration("utf-32") + $"<string>{Id}</string>")));
        AddReply(
            cases,
            "utf32-declaration-no-mark",
            Encoding.UTF32.GetBytes(Declaration("utf-32") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "us-ascii-declaration",
            Encoding.UTF8.GetBytes(Declaration("us-ascii") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "ascii-declaration",
            Encoding.UTF8.GetBytes(Declaration("ascii") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "iso-8859-1-declaration",
            Encoding.UTF8.GetBytes(Declaration("iso-8859-1") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "latin1-declaration",
            Encoding.UTF8.GetBytes(Declaration("latin1") + $"<string>{Id}</string>"));
        AddReply(
            cases,
            "iso-8859-1-high-byte",
            Encoding.GetEncoding("iso-8859-1").GetBytes(Declaration("iso-8859-1") + $"<string>a{Id}\u00e9</string>"));
        AddReply(
            cases,
            "us-ascii-high-byte",
            Encoding.GetEncoding("us-ascii").GetBytes(Declaration("us-ascii") + $"<string>a{Id}\u00e9</string>"));

        // --- FIX 2: xsi:nil --------------------------------------------------

        // What the pin's writer writes for a null string, in UTF-8 and in
        // UTF-16LE. The prefix is generated, so the resolution has to key on the
        // namespace URI and not on `xsi`.
        AddReply(cases, "nil-writer-utf8", SerializeResult(new XmlSerializer(typeof(string)), null, utf8));
        AddReply(
            cases,
            "nil-writer-utf16le",
            SerializeResult(new XmlSerializer(typeof(string)), null, Encoding.Unicode));
        // The review's second probe: a UTF-8 `<string>` marked nil and carrying
        // the recorded id, which the reference answers null from.
        AddReply(cases, "nil-declared-true", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\">{Id}</string>");
        // The replacement id, which is the one the landmark rig serves and the
        // one an item must not be moved onto.
        AddReply(
            cases,
            "nil-replacement",
            $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\">{Replacement}</string>");
        // The value rule: `1` is nil, `0` and `false` are not, and the value is
        // trimmed of XML whitespace before it is compared.
        AddReply(cases, "nil-declared-1", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"1\">{Id}</string>");
        AddReply(cases, "nil-declared-false", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"false\">{Id}</string>");
        AddReply(cases, "nil-declared-zero", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"0\">{Id}</string>");
        AddReply(cases, "nil-declared-padded-true", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\" true \">{Id}</string>");
        AddReply(cases, "nil-declared-padded-false", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\" false \">{Id}</string>");
        // What is not nil: an uppercase `TRUE`, an empty value and `yes`, all of
        // which the reference throws on.
        AddReply(cases, "nil-declared-true-uppercase", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"TRUE\">{Id}</string>");
        AddReply(cases, "nil-declared-empty", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"\">{Id}</string>");
        AddReply(cases, "nil-declared-yes", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"yes\">{Id}</string>");
        // A prefix that names some other namespace, an undeclared prefix, and an
        // unprefixed `nil` in no namespace. These are not one shape. `urn:wrong` is
        // declared, so the reference resolves the prefix, finds it is not the
        // serializer's namespace, ignores the attribute and answers the content; an
        // unprefixed `nil` is ignored the same way. An undeclared `xsi` is a
        // different matter: the document is not well-formed, the reference throws,
        // and the fixture records `threw: true` with an `InvalidOperationException`
        // beside it. Ferroan answers `None` on all three — for the undeclared
        // prefix through the same rule that refuses any prefix that does not
        // resolve to the serializer's namespace — so the first two are divergences
        // and the third is an agreement the two reach by different roads.
        AddReply(cases, "nil-wrong-namespace", $"<string xmlns:xsi=\"urn:wrong\" xsi:nil=\"true\">{Id}</string>");
        AddReply(cases, "nil-undeclared-prefix", $"<string xsi:nil=\"true\">{Id}</string>");
        AddReply(cases, "nil-unprefixed-no-namespace", $"<string nil=\"true\">{Id}</string>");
        // A nil element is still a document: a child element and a comment inside
        // one are discarded, and a truncated end tag or trailing content throws.
        AddReply(cases, "nil-with-child", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\"><a>x</a></string>");
        AddReply(cases, "nil-with-comment", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\"><!-- c -->{Id}</string>");
        AddReply(cases, "nil-self-closed", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\"/>");
        AddReply(cases, "nil-self-closed-truncated", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\">{Id}</stri");
        AddReply(cases, "nil-self-closed-trailing", $"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\"/>trailing");
        // Two `nil` attributes in two namespaces. The reference answers from the
        // xsi one whichever order they are written in, and this decoder reads the
        // first it finds, so this order — the xsi one first, as the pin's writer
        // emits it — is the one the two agree on.
        AddReply(
            cases,
            "nil-twice",
            $"<string xmlns:xsi=\"{Xsi}\" xmlns:f=\"urn:f\" xsi:nil=\"true\" f:nil=\"true\">{Id}</string>");
        // Nil in UTF-16, under the writer's own shape and under a hand-built one
        // carrying an id.
        AddReply(
            cases,
            "nil-utf16le-with-id",
            Concat(
                Encoding.Unicode.GetPreamble(),
                Encoding.Unicode.GetBytes($"<string xmlns:xsi=\"{Xsi}\" xsi:nil=\"true\">{Id}</string>")));

        // No runtime in the record: verify compares this tree byte for byte, so a
        // host detail here would fail it on every .NET patch. The runtime the
        // answers came from is recorded in docs/found/Q911.md instead.
        JsonObject document = new()
        {
            ["format"] = 1,
            ["tranquillity"] = revision,
            ["reader"] = "WebUtil.cs 1674 and 1712: XmlSerializer(typeof(string)).Deserialize",
            ["cases"] = cases
        };
        File.WriteAllText(
            Path.Combine(directory, "store-replies.json"),
            document.ToJsonString(JsonOptions) + "\n");
    }

    /// <summary>
    /// One recorded reply: the body as hex, then the answer the pin's reader
    /// returned. Every key is a plain JSON value and <c>value</c> is never null,
    /// so a reader takes one shape and not two: <c>threw</c> false with
    /// <c>is_null</c> false carries the string in <c>value</c>; <c>threw</c>
    /// false with <c>is_null</c> true is the serializer's null result; and
    /// <c>threw</c> true carries <c>exception_type</c>. Only <c>FullName</c> for
    /// the exception, because the message can name a generated assembly path.
    /// </summary>
    static void AddReply(JsonArray cases, string name, byte[] body)
    {
        string value = "";
        string exceptionType = "";
        bool threw = false;
        try
        {
            value = ReadStoreReply(body);
        }
        catch (Exception exception)
        {
            threw = true;
            exceptionType = exception.GetType().FullName ?? "";
        }

        cases.Add(new JsonObject
        {
            ["name"] = name,
            ["bytes_hex"] = Convert.ToHexString(body),
            ["threw"] = threw,
            ["is_null"] = !threw && value is null,
            ["value"] = value ?? "",
            ["exception_type"] = exceptionType
        });
    }

    /// <summary>
    /// A body written as text: UTF-8 with no byte-order mark, which is what
    /// <c>Encoding.UTF8</c> writes and what a hand-built document in the pin's
    /// handler shape looks like on the wire.
    /// </summary>
    static void AddReply(JsonArray cases, string name, string text) =>
        AddReply(cases, name, Encoding.UTF8.GetBytes(text));

    /// <c>WebUtil.cs</c> 1674 and 1712: the deserializer
    /// <c>AssetServicesConnector.cs</c> 355's
    /// <c>MakeRequest&lt;AssetBase, string&gt;</c> runs over the response stream.
    static string ReadStoreReply(byte[] body)
    {
        XmlSerializer deserializer = new(typeof(string));
        using MemoryStream stream = new(body);
        return (string)deserializer.Deserialize(stream);
    }

    /// <c>ServerUtils.cs</c> 163-176 with the encoding the case names, because
    /// the pin's own writer takes <c>Util.UTF8</c> as a constant and a reply in
    /// another encoding can only come from a server that is not this one.
    static byte[] SerializeResult(XmlSerializer serializer, object value, Encoding encoding)
    {
        MemoryStream stream = new();
        XmlTextWriter writer = new(stream, encoding) { Formatting = Formatting.Indented };
        serializer.Serialize(writer, value);
        writer.Flush();
        writer.Dispose();
        return stream.ToArray();
    }

    static string Declaration(string encoding) => $"<?xml version=\"1.0\" encoding=\"{encoding}\"?>\n";

    static byte[] Concat(byte[] first, byte[] second)
    {
        byte[] all = new byte[first.Length + second.Length];
        Buffer.BlockCopy(first, 0, all, 0, first.Length);
        Buffer.BlockCopy(second, 0, all, first.Length, second.Length);
        return all;
    }

    /// <summary>
    /// What <c>AssetServerGetHandler</c> returns for a stored row: the store
    /// masks with <c>StoredAssetFlags.FromStored</c>, then
    /// <c>ServerUtils.SerializeResult</c> writes the asset document.
    /// </summary>
    static void WriteFlagProbe(string directory, string revision, string id, string uuid, int flags)
    {
        AssetBase asset = new AssetBase(new UUID(uuid), id, 0, "creator")
        {
            Description = "",
            Local = false,
            Temporary = false,
            Data = Array.Empty<byte>()
        };
        asset.Flags = StoredAssetFlags.FromStored(flags, asset.ID.ToString());
        bool threw = false;
        string exceptionType = "";
        try
        {
            byte[] xml = Serialize(new XmlSerializer(typeof(AssetBase)), asset);
            Write(directory, "asset/" + id + ".xml", xml);
        }
        catch (Exception exception)
        {
            threw = true;
            // FullName only. The message can name a generated assembly path.
            exceptionType = exception.GetType().FullName ?? "";
        }

        JsonObject record = new()
        {
            ["id"] = id,
            ["tranquillity"] = revision,
            ["flags"] = flags,
            ["known_flags"] = (int)asset.Flags,
            ["threw"] = threw,
            ["exception_type"] = exceptionType
        };
        File.WriteAllText(
            Path.Combine(directory, id + ".json"),
            record.ToJsonString(JsonOptions) + "\n");
    }

    static void CheckRoundTrip(AssetBase asset, byte[] assetXml, byte[] metaXml)
    {
        AssetBase back = (AssetBase)new XmlSerializer(typeof(AssetBase)).Deserialize(new MemoryStream(assetXml));
        if (back == null || back.ID != asset.ID || back.Name != asset.Name || back.Type != asset.Type)
            throw new InvalidOperationException("asset xml did not round-trip " + asset.ID);
        if (back.Data == null || asset.Data == null || !back.Data.AsSpan().SequenceEqual(asset.Data))
            throw new InvalidOperationException("asset data did not round-trip " + asset.ID);
        AssetMetadata meta = (AssetMetadata)new XmlSerializer(typeof(AssetMetadata)).Deserialize(new MemoryStream(metaXml));
        if (meta == null || meta.ID != asset.Metadata.ID || meta.Type != asset.Metadata.Type)
            throw new InvalidOperationException("metadata xml did not round-trip " + asset.ID);
    }

    static byte[] Serialize(XmlSerializer serializer, object value)
    {
        return ServerUtils.SerializeResult(serializer, value);
    }

    static void Write(string directory, string relative, byte[] bytes)
    {
        string path = Path.Combine(directory, relative.Replace('/', Path.DirectorySeparatorChar));
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllBytes(path, bytes);
    }

    static JsonObject Scalar(string id, string file)
    {
        return new JsonObject
        {
            ["id"] = id,
            ["kind"] = "scalar",
            ["file"] = file
        };
    }

    static void CompareTrees(string left, string right)
    {
        foreach (string path in Directory.GetFiles(left, "*", SearchOption.AllDirectories))
        {
            string relative = Path.GetRelativePath(left, path);
            string other = Path.Combine(right, relative);
            if (!File.Exists(other))
                throw new InvalidOperationException("missing " + relative);
            byte[] a = File.ReadAllBytes(path);
            byte[] b = File.ReadAllBytes(other);
            if (!a.AsSpan().SequenceEqual(b))
                throw new InvalidOperationException("bytes differ for " + relative);
        }
    }

    static IEnumerable<sbyte> ContentTypes()
    {
        sbyte[] values =
        {
            -2, -1, 0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 13, 17, 18, 19, 20, 21, 22, 24, 25, 49, 57, 99
        };
        return values;
    }

    static IEnumerable<Sample> Samples()
    {
        yield return new Sample(
            "texture",
            "00112233-4455-6677-8899-aabbccddeeff",
            "Wood",
            "a plank",
            0,
            false,
            false,
            "creator",
            0,
            Encoding.ASCII.GetBytes("hello"));
        yield return new Sample(
            "escaped",
            "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "a & b <c>",
            "line\ntwo",
            7,
            true,
            true,
            "00000000-0000-0000-0000-000000000000",
            1,
            new byte[] { 0, 1, 255 });
        byte[] longData = new byte[200];
        for (int i = 0; i < longData.Length; i++)
            longData[i] = (byte)i;
        yield return new Sample(
            "long-data",
            "11111111-2222-3333-4444-555555555555",
            new string('n', 80),
            new string('d', 80),
            6,
            false,
            false,
            "maker",
            3,
            longData);
        yield return new Sample(
            "all-flags",
            "22222222-3333-4444-5555-666666666666",
            "all",
            "d",
            0,
            false,
            false,
            "creator",
            7,
            Encoding.ASCII.GetBytes("x"));
        yield return new Sample(
            "empty",
            "44444444-5555-6666-7777-888888888888",
            "empty",
            "",
            -1,
            false,
            false,
            "",
            0,
            Array.Empty<byte>());
        yield return new Sample(
            "controls",
            "55555555-6666-7777-8888-999999999999",
            "say \"hi\"",
            "a\r\nb\t<",
            7,
            false,
            false,
            "creator",
            4,
            new byte[] { 0x20 });
    }

    sealed class Sample
    {
        public string Id;
        public string Uuid;
        public string Name;
        public string Description;
        public sbyte Type;
        public bool Local;
        public bool Temporary;
        public string CreatorId;
        public int Flags;
        public byte[] Data;

        public Sample(
            string id, string uuid, string name, string description, sbyte type,
            bool local, bool temporary, string creatorId, int flags, byte[] data)
        {
            Id = id;
            Uuid = uuid;
            Name = name;
            Description = description;
            Type = type;
            Local = local;
            Temporary = temporary;
            CreatorId = creatorId;
            Flags = flags;
            Data = data;
        }

        public AssetBase Build()
        {
            AssetBase asset = new AssetBase(new UUID(Uuid), Name, Type, CreatorId)
            {
                Description = Description,
                Local = Local,
                Temporary = Temporary,
                Flags = (AssetFlags)Flags,
                Data = Data
            };
            return asset;
        }

        public JsonObject Node(string kind, string file)
        {
            return new JsonObject
            {
                ["id"] = kind + "/" + Id,
                ["kind"] = kind,
                ["file"] = file,
                ["uuid"] = Uuid,
                ["name"] = Name,
                ["description"] = Description,
                ["type"] = Type,
                ["local"] = Local,
                ["temporary"] = Temporary,
                ["creator_id"] = CreatorId,
                ["flags"] = Flags,
                ["data_hex"] = Convert.ToHexString(Data).ToLowerInvariant()
            };
        }
    }
}
