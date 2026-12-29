// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The hypergrid linker's operator surface at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the five `AddCommand`
// registrations `HypergridLinker.cs` 116–131 makes, the four commands they
// reach (`HandleShow` 516–545, `RunCommand` 547–560, `RunLinkRegionCommand`
// 562–578, `RunHGCommand` 580–690), the unlink they call (`TryUnlinkRegion`
// 418–445, `RemoveHyperlinkRegion` 502–505) and the XML link file
// (`LoadXmlLinkFile` 692–737, `ReadLinkFromConfig` 740–776).
//
// What this records, and why each part is here rather than argued:
//
// * The five registrations verbatim, in registration order, and the four
//   commands the pin's `CommandConsole` resolves them to. The two `link-region`
//   registrations collapse into one `CommandInfo` under the rule at
//   `CommandConsole.cs` 290–323, which `Collapse` restates and applies. A port
//   that kept both help texts, or that answered a fifth command, fails here.
//
// * The console output of every argument form and every refusal, with the
//   exception's **type name and message** where a handler throws. The pin's
//   dispatcher carries no catch around a handler (`CommandConsole.cs`
//   487–493), so the escape is the pin's own shape; the message is .NET's text
//   and `RunHGCommand` 653 splices `e.Message` into a line the console shows,
//   so a port that re-worded it fails here.
//
// * The raw request body bytes of every inbound `link_region` call, as
//   lower-case hex. This is the one observation the Rust side cannot infer, and
//   the reason is a three-step accident worth writing down because the bytes
//   record two different bodies for it. `RunLinkRegionCommand` 570–571 leaves
//   `remoteName` **null** for the three-word `http…` form; `TryCreateLinkImpl`
//   319 tests `remoteRegionName != string.Empty`, which a null passes, so the
//   assignment overwrites `GridRegion`'s `m_regionName = String.Empty` default
//   (`IGridService.cs` 198) with null; and
//   `OpenSim.Services.Connectors/Hypergrid/GatekeeperServiceConnector.cs` 84 puts
//   whatever `RegionName` then holds straight into the request's hashtable with
//   no null test of its own. The serializer writes a null as a bare `<value />`
//   and an empty string as `<value><string /></value>`, so the null form and the
//   empty form — which is what every link-file section and the deprecated
//   four-word command send — are two different byte sequences under one member
//   name. Whether the pin means to is not argued here; the bytes are recorded.
//
// * The XML link file as Nini reads it. `LoadXmlLinkFile` 697 opens the
//   argument with `XmlReader.Create` and hands the reader to
//   `XmlConfigSource`, so every file here goes through that same call and its
//   sections' names and the seven keys `ReadLinkFromConfig` reads are recorded
//   with the value Nini answered. A port that checked its own idea of the XML
//   shape would pass against a file Nini reads differently.
//
// Two things are deliberately not recorded. The map tile directory: the
// constructor's `Directory.CreateDirectory` (103–114) would write into the run
// directory, and `GetMapImage` never reaches the disk because no `AssetService`
// is configured (`GatekeeperServiceConnector.cs` 163–167), so
// `MapTileDirectory` is set empty and the call at 107 is never reached. And the
// allocated port: it appears in the gatekeeper URI, in the `host:port` command
// words and in the file texts the run writes, and every one of them is replaced
// by the `@@PORT@@` token before it reaches the fixture, so a regeneration on
// another host writes the same bytes.
//
// The run reaches no grid but its own loopback. The stub gatekeeper is a
// `BaseHttpServer` on 127.0.0.1; this grid's own configured gatekeeper is
// 127.0.0.2 on the same port, a different host under `OSHHTPHost.Equals`
// (`GridInfo.cs` 338–345), which is what answers `IsLocalGrid` false at
// `HypergridLinker.cs` 327 and lets the links below happen at all. The same
// host is also aimed at deliberately, in one step, so the same-grid refusal is
// recorded rather than merely avoided.
//
// Two departures from the obvious construction, both forced by the pin and both
// asserted rather than assumed. The linker is **not** built by this file:
// `GridService.cs` 140 constructs one itself under `if (m_RootInstance == null)`
// when `[GridService] HypergridLinker` is true, and building a second one would
// register the five commands a second time on a console that does not
// deduplicate, so the run lets the pin's own wiring do it and asserts the shape
// of what came back — eleven registrations, the last five of them the linker's,
// none of them shared. And `[GridService] ConnectionString` is not `"!static"`,
// for the reason written beside that line below.

#nullable enable

using System.Collections;
using System.Globalization;
using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using System.Xml;
using Nini.Config;
using Nwc.XmlRpc;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Services.Interfaces;

/// The linker's console, request-body and link-file recording, written to or
/// checked against `fixtures/grid/linker.json`.
static class LinkerMode
{
    /// This grid's own gatekeeper host. Nothing listens on it and nothing need:
    /// `GridInfo.cs` 397 only resolves the host (`Util.GetHostFromDNS` answers a
    /// literal address without a lookup) and `IsLocalGrid` compares the host and
    /// port the URI parses to.
    const string OwnHost = "127.0.0.2";

    /// The stub gatekeeper's host, and the one it listens on.
    const string StubHost = "127.0.0.1";

    /// The token the run's allocated port is written as in the fixture.
    const string PortToken = "@@PORT@@";

    /// The token the link files' temporary directory is written as, for the same
    /// reason in the `cmd` arrays that name a file.
    const string TempToken = "@temp@@";

    /// The name the link files are written under, inside the system temporary
    /// directory. Fixed, and removed when the run ends.
    const string TempName = "ferroan-grid-linker-oracle";

    /// The seven keys `ReadLinkFromConfig` reads (748–753 and 771), each with
    /// the default the pin passes to `GetString`. The order is the pin's: the
    /// six conversions run in this order, and the throw at 748 for `xloc` is the
    /// one that stops a file, before `localName` is ever read.
    static readonly (string Key, string Default)[] LinkKeys =
    [
        ("xloc", "0"),
        ("yloc", "0"),
        ("externalPort", "0"),
        ("externalHostName", ""),
        ("real-xloc", "0"),
        ("real-yloc", "0"),
        ("localName", ""),
    ];

    public static int Run(string action, string pin, uint port, string path)
    {
        // Resolved before the current directory moves below, so a fixture named
        // relative to the caller's directory is written where the caller meant
        // and not into the build output. `xtask` passes an absolute path; this
        // is for the hand run.
        string fixture = Path.IsPathRooted(path)
            ? path
            : Path.GetFullPath(path, Environment.CurrentDirectory);

        // As in `ServiceMode.Run`: `ServiceBase.LoadPlugin` resolves the
        // `StorageProvider` with `Assembly.LoadFrom`, which reads a bare name
        // against the current directory.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

        string ownUri = "http://" + OwnHost + ':' + port + "/";
        string stubUri = "http://" + StubHost + ':' + port + "/";
        string tempDir = Path.Combine(Path.GetTempPath(), TempName);
        Directory.CreateDirectory(tempDir);

        var config = new IniConfigSource();
        IConfig grid = config.AddConfig("GridService");
        grid.Set("LocalServiceModule", "OpenSim.Services.GridService.dll:GridService");
        grid.Set("StorageProvider", "OpenSim.Data.Null.dll");
        // NOT `"!static"`, which every other mode of this oracle uses and which
        // would be the natural choice here: `NullRegionData`'s constructor
        // (`NullRegionData.cs` 49–63) sets `m_useStaticInstance = false` for that
        // string and leaves the static `Instance` null, while the private
        // `Get(int regionFlags, UUID scopeID)` at 286–289 — the one every
        // `GetDefaultRegions`/`GetHyperlinks`/`GetOnlineRegions` routes through —
        // reads `if (Instance != this) return Instance.Get(regionFlags, scopeID);`
        // with none of the `m_useStaticInstance` guards its eight siblings carry.
        // Under `"!static"` that dereferences null, so `GetHyperlinks` throws
        // `NullReferenceException` and `show hyperlinks` — the headline case this
        // fixture exists for — records nothing but an exception type. A different
        // string takes the constructor's `else if (Instance == null)` branch, sets
        // `Instance = this`, and every guard then compares against itself and
        // falls through to this object's own map, which is exactly the
        // one-process-one-store behaviour `"!static"` was meant to give. The name
        // is inert: `NullRegionData` never opens anything.
        grid.Set("ConnectionString", "GridLinkerOracle");
        grid.Set("Realm", "regions");
        // The gate is this file's own 71–72, which returns before anything is
        // built when the key is absent. With it on, `GridService.cs` 140
        // constructs the linker itself, inside `if (m_RootInstance == null)` at
        // 88, and that one construction is what registers the five commands
        // below; the run does not build a second linker, which would register
        // them a second time on a console that does not deduplicate
        // (`CaptureCommands.AddCommand` only appends).
        grid.Set("HypergridLinker", "true");
        // Read at 91 and empty, so the `Directory.CreateDirectory` block at
        // 103–114 is not entered: see the header. `ScopeID` is left unset, so
        // 85–87 keeps `m_ScopeID` at `UUID.Zero` and every row this run seeds is
        // stored under the nil scope the searches ask for.
        grid.Set("MapTileDirectory", "");

        // The keys `new GridInfo(config)` (`GridInfo.cs` 372, called from
        // `HypergridLinker.cs` 93) needs. `HasHGConfig` (`GridInfo.cs` 534) is
        // set at 398 only when a gatekeeper URI is found, in the sections
        // `["Const", "Startup", "Hypergrid"]` (374–376) or in
        // `[GatekeeperService] ExternalName` (379–381) or in `[GridService]
        // Gatekeeper` (385–387); with none of them `HasHGConfig` is false and
        // 94–95 throws "missing HyperGrid configuration". The URI must resolve
        // or `GridInfo.cs` 401–405 throws "GatekeeperURI configuration error".
        // `HomeURI` is left unset, so 438–439 reuses the gatekeeper, and it
        // resolves for the same reason.
        IConfig hypergrid = config.AddConfig("Hypergrid");
        hypergrid.Set("GatekeeperURI", ownUri);
        hypergrid.Set("GridName", "Ferroan Linker Oracle");

        // The capturing console before anything that registers (`GridService.cs`
        // 92, `HypergridLinker.cs` 116).
        var console = new CaptureConsole();
        MainConsole.Instance = console;

        var steps = new List<JsonObject>();
        var stub = new StubGatekeeper(port);
        stub.Start(false, false);
        try
        {
            var service = new ProbeService(config);

            // The pin's own wiring: six commands from `GridService.cs` 94–134
            // and then the linker's five from `HypergridLinker.cs` 118–130.
            var all = console.Registrations;
            if (all.Count != 11)
                throw new InvalidOperationException(
                    "expected eleven registrations, found " + all.Count);
            var linker = all.Skip(6).ToList();
            if (linker.Any(r => r.Module != "Hypergrid" || r.Shared))
                throw new InvalidOperationException(
                    "the tail of the registration list is not the linker's");

            var recorder = new Recorder(console, stub, service, steps, tempDir, port);
            recorder.Record(all, linker);
            recorder.WriteLinkFiles();
            recorder.Commands(stubUri);
            recorder.LinkFiles();
            recorder.Mappings();
            // Before the malformed rows, not after: `NullRegionData`'s private
            // `Get(int regionFlags, UUID)` at 286–303 converts **every** row's
            // `flags` cell, so a scan taken once a row carries a missing or
            // non-numeric one records that exception and no rows at all. The
            // scan over the malformed store is `FinalSeedsAndRefusals`'s own last
            // step, so both halves of the fact are witnessed.
            recorder.Probe("the hyperlink rows the run leaves behind");
            recorder.FinalSeedsAndRefusals();

            string json = JsonSerializer.Serialize(
                new
                {
                    pin,
                    suite = "grid-linker",
                    gatekeeper = new
                    {
                        own = ScrubValue(ownUri, port),
                        stub = ScrubValue(stubUri, port),
                        host = StubHost,
                        ownHost = OwnHost,
                        portToken = PortToken,
                        tempToken = TempToken,
                        note = "The gatekeeper this grid is configured with and the stub one links to are "
                            + "the same allocated port on two loopback addresses. OSHHTPHost.Equals "
                            + "(GridInfo.cs 338-345) compares host and port, so IsLocalGrid answers false "
                            + "between them and the links below are not the same-grid refusal.",
                    },
                    config = DumpIni(config, port),
                    serviceRegistrations = all.Take(6).Select(r => r.Command).ToList(),
                    registrations = linker.Select(Describe).ToList(),
                    collapsedRegistrations = Collapse(linker),
                    steps,
                },
                new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" }) + "\n";

            if (action == "generate")
            {
                Directory.CreateDirectory(Path.GetDirectoryName(fixture)!);
                File.WriteAllText(fixture, json);
            }
            else if (File.ReadAllText(fixture) != json)
            {
                Console.Error.WriteLine("grid linker observations differ");
                return 1;
            }

            Console.WriteLine("grid linker: " + steps.Count + " steps recorded");
            return 0;
        }
        finally
        {
            stub.Stop();
            try
            {
                Directory.Delete(tempDir, true);
            }
            catch (IOException)
            {
                // A leftover temporary directory is not a verdict.
            }
        }
    }

    /// One registration, or one collapsed command, as the fixture carries it.
    /// The key names, and the order they are written in, are the sibling
    /// `consoleCommands` block in `fixtures/grid/service.json`'s, so one reader
    /// covers both fixtures; `delegates` is the one field this fixture adds, and
    /// it is `1` for every plain registration because `Collapse` is what moves
    /// the count off it.
    sealed record Entry(
        [property: JsonPropertyName("module")] string Module,
        [property: JsonPropertyName("shared")] bool Shared,
        [property: JsonPropertyName("command")] string Command,
        [property: JsonPropertyName("help")] string Help,
        [property: JsonPropertyName("longHelp")] string LongHelp,
        [property: JsonPropertyName("description")] string DescriptiveHelp,
        [property: JsonPropertyName("delegates")] int Delegates);

    // Named arguments throughout: the record's parameter order is the fixture's
    // key order, which is not the order `CaptureCommand` declares its own in,
    // and a positional call here would silently swap two strings.
    static Entry Describe(CaptureCommand registration) => new(
        Module: registration.Module,
        Shared: registration.Shared,
        Command: registration.Command,
        Help: registration.Help,
        LongHelp: registration.LongHelp,
        DescriptiveHelp: registration.DescriptiveHelp,
        Delegates: 1);

    /// The commands the pin's `CommandConsole` resolves the five registrations
    /// to, with the delegate count each ends up holding.
    ///
    /// The rule is `CommandConsole.cs` 290–323, read rather than guessed.
    /// `Parser.Parse(command)` (663) splits the command string into words; the
    /// walk at 298–312 descends one `Dictionary<string, object>` per word,
    /// creating each node it does not find, and returns at 305 when a word's
    /// node holds something that is not a dictionary. At 316 the leaf is
    /// `current[String.Empty]`:
    ///
    /// * when it is absent, 325–333 builds a `CommandInfo` from **this**
    ///   registration's module, shared flag and three help strings, and gives it
    ///   a delegate list holding **this** registration's delegate;
    /// * when it is present, 318–322 keeps the existing `CommandInfo` — its help
    ///   text is never rewritten — and adds the delegate only when
    ///   `!info.shared && !info.fn.Contains(fn)` (319). `List.Contains` compares
    ///   with `EqualityComparer<CommandDelegate>.Default`, which for a delegate
    ///   is `Delegate.Equals`: the target and the method. Two method-group
    ///   conversions of `RunCommand` on one `HypergridLinker` instance are
    ///   therefore one entry, so the second `link-region` registration at 121
    ///   adds nothing at all.
    ///
    /// Five registrations therefore answer four commands, and `link-region`'s
    /// help and long help are the first registration's (118–120), not the
    /// deprecated form's (121–123). `DescriptiveHelp` is empty for all five
    /// because the six-argument overload is the one called (118–130).
    static List<Entry> Collapse(IReadOnlyList<CaptureCommand> registrations)
    {
        var collapsed = new List<Entry>();
        var delegates = new List<List<CommandDelegate>>();
        foreach (CaptureCommand registration in registrations)
        {
            string[] words = registration.Command.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            int at = -1;
            for (var i = 0; i < collapsed.Count; i++)
            {
                if (collapsed[i].Command.Split(' ', StringSplitOptions.RemoveEmptyEntries)
                        .SequenceEqual(words))
                {
                    at = i;
                    break;
                }
            }

            if (at < 0)
            {
                collapsed.Add(Describe(registration));
                delegates.Add(new List<CommandDelegate> { registration.Handler });
                continue;
            }

            // 319: the delegate joins the existing list only when the info is
            // not shared and does not already hold it. `shared` is false for all
            // five, so the test that decides is `Contains`.
            if (!collapsed[at].Shared && !delegates[at].Contains(registration.Handler))
                delegates[at].Add(registration.Handler);
        }

        for (var i = 0; i < collapsed.Count; i++)
            collapsed[i] = collapsed[i] with { Delegates = delegates[i].Count };
        return collapsed;
    }

    /// Every (section, key, value) triple of the config in Nini's insertion
    /// order, with the run's allocated port replaced by [`PortToken`]. The
    /// `ConnectionString` is dropped for the reason `ServiceMode.DumpIni` drops
    /// it — a sibling fixture does not carry one, and this run's is an inert name
    /// rather than a credential either way.
    static JsonArray DumpIni(IConfigSource config, uint port)
    {
        var ini = new JsonArray();
        foreach (IConfig section in config.Configs)
        {
            foreach (string key in section.GetKeys())
            {
                if (key == "ConnectionString")
                    continue;
                ini.Add(new JsonArray
                {
                    JsonValue.Create(section.Name),
                    JsonValue.Create(key),
                    JsonValue.Create(ScrubValue(section.Get(key, string.Empty), port)),
                });
            }
        }
        return ini;
    }

    /// Replace the run's allocated port wherever it appears in a value: inside a
    /// URI, as a bare `host:port` command word, or as the whole value (the link
    /// file's `externalPort`).
    static string ScrubValue(string text, uint port)
    {
        string digits = port.ToString(CultureInfo.InvariantCulture);
        text = text.Replace("http://" + OwnHost + ':' + digits + '/',
            "http://" + OwnHost + ':' + PortToken + '/', StringComparison.Ordinal);
        text = text.Replace("http://" + StubHost + ':' + digits + '/',
            "http://" + StubHost + ':' + PortToken + '/', StringComparison.Ordinal);
        text = text.Replace(OwnHost + ':' + digits, OwnHost + ':' + PortToken, StringComparison.Ordinal);
        text = text.Replace(StubHost + ':' + digits, StubHost + ':' + PortToken, StringComparison.Ordinal);
        return text == digits ? PortToken : text;
    }

    /// The service with its store exposed, as `ServiceMode.ProbeService` is.
    sealed class ProbeService : OpenSim.Services.GridService.GridService
    {
        public ProbeService(IConfigSource config)
            : base(config) { }

        public IRegionData Regions => m_Database;
    }

    /// The stub remote gatekeeper. It overrides `HandleRequest` outright rather
    /// than registering an XML-RPC method, because the observation this mode
    /// exists for is the **raw request body**: the pin's own dispatch
    /// (`BaseHttpServer.cs` 1133–1196) deserialises the body and keeps only the
    /// `Hashtable`, and a registered handler would never see the bytes. The
    /// reply is written the way 1271–1286 writes one, so the pin's connector
    /// reads a document it recognises.
    sealed class StubGatekeeper : BaseHttpServer
    {
        /// The request names that make the stub answer something other than a
        /// link, so the three refusals `TryCreateLinkImpl` 366–371 and
        /// `GatekeeperServiceConnector` 101–113 make are recorded too.
        public const string NilUuidName = "Nil UUID Probe";
        public const string FaultName = "Fault Probe";

        readonly object m_lock = new();
        readonly List<byte[]> m_bodies = new();
        int m_calls;

        public StubGatekeeper(uint port)
            : base(port) => ListenIPAddress = IPAddress.Loopback;

        /// The bodies received since the last call, as lower-case hex, and the
        /// list emptied: a step records the requests it caused and nothing else.
        public List<string> Drain()
        {
            lock (m_lock)
            {
                List<string> bodies = m_bodies.ConvertAll(Convert.ToHexStringLower);
                m_bodies.Clear();
                return bodies;
            }
        }

        public override void HandleRequest(OSHttpRequest request, OSHttpResponse response)
        {
            byte[] body;
            try
            {
                using var buffer = new MemoryStream();
                request.InputStream.CopyTo(buffer);
                body = buffer.ToArray();
            }
            finally
            {
                (request.InputStream as IDisposable)?.Dispose();
            }

            int call;
            string? regionName;
            lock (m_lock)
            {
                m_bodies.Add(body);
                call = ++m_calls;
            }

            // Read the name back out so the two refusal cases below can be
            // aimed. A body that does not parse is answered as a link: the
            // recorded bytes still say what arrived.
            regionName = null;
            try
            {
                using var reader = new StreamReader(new MemoryStream(body), Encoding.UTF8);
                var parsed = (XmlRpcRequest)new XmlRpcRequestDeserializer().Deserialize(reader);
                if (parsed.Params.Count > 0 && parsed.Params[0] is Hashtable table)
                    regionName = table["region_name"] as string;
            }
            catch (Exception)
            {
                regionName = null;
            }

            if (regionName == FaultName)
            {
                // The connector's `response.IsFault` arm (108–113): the fault
                // string becomes the reason the console shows.
                var fault = new XmlRpcResponse();
                fault.SetFault(-32603, "Stub refuses this name");
                Write(response, fault);
                return;
            }

            // The keys `GatekeeperServiceConnector.LinkRegion` reads (121–148):
            // `result`, `uuid`, and then `handle`, `region_image`,
            // `external_name`, `size_x` and `size_y` behind a null test each.
            // `external_name` is never empty, so `TryCreateLinkImpl` 399–402
            // names every linked row after the stub rather than after
            // `ServerURI`, and no stored row carries the run's port.
            var reply = new Hashtable
            {
                ["result"] = "true",
                ["uuid"] = regionName == NilUuidName
                    ? UUID.Zero.ToString()
                    : LinkedId(call).ToString(),
                ["handle"] = (1700000000 + call).ToString(CultureInfo.InvariantCulture),
                ["region_image"] = "",
                ["external_name"] = "Stub Remote Region " + call.ToString("D3", CultureInfo.InvariantCulture),
                ["size_x"] = "256",
                ["size_y"] = "256",
            };
            Write(response, new XmlRpcResponse { Value = reply });
        }

        /// Fill the response and send it. `HandleRequest` is the method that
        /// calls `response.Send()` (`BaseHttpServer.cs` 853), so overriding it
        /// means sending here: filling `RawBuffer` and returning leaves the
        /// caller's request open until its own timeout, which is how the first
        /// run of this file spent ten seconds per link and answered nothing.
        void Write(OSHttpResponse response, XmlRpcResponse reply)
        {
            using var output = new MemoryStream(4096);
            using (var writer = new XmlTextWriter(output, new UTF8Encoding(false)))
            {
                writer.Formatting = Formatting.None;
                new XmlRpcResponseSerializer().Serialize(writer, reply);
                writer.Flush();
                response.RawBuffer = output.GetBuffer();
                response.RawBufferStart = 0;
                response.RawBufferLen = (int)output.Length;
            }
            response.StatusCode = 200;
            response.KeepAlive = false;
            response.ContentType = "text/xml";
            response.Send();
        }

        /// The row id the stub answers with. One per call, because
        /// `TryCreateLinkImpl` 373–380 answers the "region already exists"
        /// branch and stores nothing when the id is one it has stored before.
        UUID LinkedId(int call) => UUID.Parse(
            $"dddddddd-dddd-4000-8000-{0xa0 + call:x12}");
    }

    /// The step recorder. It is `ServiceMode`'s `ConsoleCmd` extended: the same
    /// snapshot-and-invoke shape, but the escape carries the exception's
    /// **message** beside its type, because `RunHGCommand` 653 splices
    /// `e.Message` into a line the console shows and the port has to reproduce
    /// .NET's own text.
    sealed class Recorder
    {
        readonly CaptureConsole m_console;
        readonly StubGatekeeper m_stub;
        readonly ProbeService m_service;
        readonly List<JsonObject> m_steps;
        readonly string m_tempDir;
        readonly uint m_port;

        /// The link file texts with the port still a token: what the fixture
        /// records. The files on disk carry the resolved port.
        readonly Dictionary<string, string> m_texts = new();

        /// The same files by name, as the paths on disk.
        readonly Dictionary<string, string> m_paths = new();

        public Recorder(CaptureConsole console, StubGatekeeper stub, ProbeService service,
            List<JsonObject> steps, string tempDir, uint port)
        {
            m_console = console;
            m_stub = stub;
            m_service = service;
            m_steps = steps;
            m_tempDir = tempDir;
            m_port = port;
        }

        public void Record(IReadOnlyList<CaptureCommand> all, IReadOnlyList<CaptureCommand> linker)
        {
            m_steps.Add(new JsonObject
            {
                ["label"] = "the five registrations the linker's constructor made",
                ["kind"] = "registrations",
                ["count"] = linker.Count,
                ["afterService"] = all.Count,
                ["commands"] = new JsonArray(linker.Select(r => JsonValue.Create(r.Command)).ToArray()),
            });
        }

        /// One console command line, with the gatekeeper request bodies it
        /// caused. `ServiceMode.ConsoleCmd` records only the exception's type
        /// name; this records the message too, for the reason in the header.
        public void Console(string label, params string[] cmd)
        {
            string[] words = cmd;
            m_stub.Drain();
            int before = m_console.Outputs.Count;
            string? threw = null;
            string? message = null;
            try
            {
                m_console.Invoke(words);
            }
            catch (Exception error)
            {
                threw = error.GetType().Name;
                message = error.Message;
            }

            var step = new JsonObject
            {
                ["label"] = label,
                ["kind"] = "console",
                ["cmd"] = new JsonArray(words.Select(word =>
                    JsonValue.Create(ScrubValue(ScrubPath(word), m_port))).ToArray()),
            };
            step["outputs"] = new JsonArray(
                m_console.Outputs.Skip(before).Select(text => JsonValue.Create(text)).ToArray());

            // Only the steps that dialled the stub carry the field, so a step
            // that never reached the gatekeeper does not read as one that
            // dialled and got nothing back.
            List<string> bodies = m_stub.Drain();
            if (bodies.Count > 0)
                step["requests"] = new JsonArray(bodies.Select(body => JsonValue.Create(body)).ToArray());
            if (threw != null)
            {
                step["threw"] = new JsonObject
                {
                    ["type"] = threw,
                    ["message"] = message ?? string.Empty,
                };
            }
            m_steps.Add(step);
        }

        /// One row stored through the store the service holds, and what the
        /// pin's `Store` answered.
        public void Seed(string label, RegionData row)
        {
            var data = new JsonObject();
            foreach ((string key, object value) in row.Data)
                data[key] = JsonValue.Create(value?.ToString());
            var step = new JsonObject
            {
                ["label"] = label,
                ["kind"] = "seed",
                ["id"] = row.RegionID.ToString(),
                ["scope"] = row.ScopeID.ToString(),
                ["name"] = row.RegionName,
                ["x"] = row.posX,
                ["y"] = row.posY,
                ["sizeX"] = row.sizeX,
                ["sizeY"] = row.sizeY,
                ["data"] = data,
            };
            try
            {
                step["result"] = m_service.Regions.Store(row);
            }
            catch (Exception error)
            {
                step["result"] = error.GetType().Name;
            }
            m_steps.Add(step);
        }

        /// The store's hyperlink rows, as `HandleShow` 523 reads them. This is
        /// the witness for which of two same-named rows `TryUnlinkRegion` picked
        /// — it reads only `regions[0]` (424–427), and only when that row's own
        /// `flags` cell carries the `Hyperlink` bit — and for the coordinates the
        /// auto-mapping statics shift a link file's section to.
        public void Probe(string label)
        {
            var step = new JsonObject { ["label"] = label, ["kind"] = "probe" };
            var rows = new JsonArray();
            try
            {
                foreach (RegionData row in m_service.Regions.GetHyperlinks(UUID.Zero))
                {
                    rows.Add(new JsonObject
                    {
                        ["id"] = row.RegionID.ToString(),
                        ["name"] = row.RegionName,
                        ["x"] = row.posX,
                        ["y"] = row.posY,
                        ["flags"] = row.Data.TryGetValue("flags", out object? flags)
                            ? flags?.ToString()
                            : null,
                    });
                }
            }
            catch (Exception error)
            {
                step["threw"] = new JsonObject
                {
                    ["type"] = error.GetType().Name,
                    ["message"] = error.Message,
                };
            }
            step["hyperlinks"] = rows;
            m_steps.Add(step);
        }

        /// The console command that links a file, with the file's name in place
        /// of its path.
        public void LinkFile(string label, string file, params string[] extra)
        {
            var words = new List<string> { "link-region", m_paths[file] };
            words.AddRange(extra);
            Console(label, words.ToArray());
        }

        /// One link file's own round: Nini's reading of it. The parse goes
        /// through `XmlReader.Create(path)` exactly as `LoadXmlLinkFile` 697
        /// does, so a document with a declaration throws here as it does in the
        /// pin — `new XmlConfigSource(path)` would not refuse one
        /// (`fixtures/nini/round.txt`'s `--- doctype ---` parses fine), and
        /// going through the path constructor would record the wrong thing.
        public void Nini(string label, string file)
        {
            var step = new JsonObject
            {
                ["label"] = label,
                ["kind"] = "nini",
                ["file"] = file + ".xml",
                ["text"] = m_texts[file],
            };
            try
            {
                XmlReader reader = XmlReader.Create(m_paths[file]);
                XmlConfigSource source = new XmlConfigSource(reader);
                var configs = new JsonArray();
                for (var i = 0; i < source.Configs.Count; i++)
                {
                    IConfig section = source.Configs[i];
                    var keys = new JsonArray();
                    foreach (string key in section.GetKeys())
                    {
                        keys.Add(new JsonArray
                        {
                            JsonValue.Create(key),
                            JsonValue.Create(ScrubValue(section.Get(key)?.ToString() ?? string.Empty, m_port)),
                        });
                    }
                    var read = new JsonObject();
                    foreach ((string key, string fallback) in LinkKeys)
                        read[key] = ScrubValue(section.GetString(key, fallback), m_port);
                    configs.Add(new JsonObject
                    {
                        ["name"] = section.Name,
                        ["keys"] = keys,
                        ["read"] = read,
                    });
                }
                step["count"] = source.Configs.Count;
                step["configs"] = configs;
            }
            catch (Exception error)
            {
                step["threw"] = new JsonObject
                {
                    ["type"] = error.GetType().Name,
                    ["message"] = error.Message,
                };
            }
            m_steps.Add(step);
        }

        string ScrubPath(string text) => text.Replace(
            m_tempDir + Path.DirectorySeparatorChar, TempToken + "/", StringComparison.Ordinal);

        /// The steps that are not about a link file: the `show hyperlinks`
        /// forms, the seeds, every `link-region` argument form and
        /// `unlink-region`.
        public void Commands(string stubUri)
        {
            // ---- show hyperlinks, over an empty store and over the seeds ----
            Console("show hyperlinks with no hyperlink row at all", "show", "hyperlinks");
            Console("show hyperlinks with an extra word", "show", "hyperlinks", "extra");

            Seed("seed the west hyperlink", Row(0x11, "West Link", 7936, 7936, "524"));
            Seed("seed the east hyperlink", Row(0x12, "East Link", 8192, 7936, "516"));
            Seed("seed the ordinary row", Row(0x13, "Plain Region", 1024, 1024, "4"));
            // Two rows of one name, the ordinary one stored first.
            // `TryUnlinkRegion` reads only `regions[0]` (424) and only when that
            // row's own `flags` cell carries the `Hyperlink` bit (426–427), so
            // which of the two the store's own order put first decides whether
            // the command answers a removal or a "region not found" with a
            // hyperlink of that name standing — TB466. The probe after the
            // unlink records that answer rather than arguing it, and the order
            // is the `Dictionary` enumeration order of the Null provider, a
            // function of these ids and this insertion sequence.
            Seed("seed the first row of the duplicated name", Row(0x14, "Twin Region", 8448, 7936, "4"));
            Seed("seed the second row of the duplicated name", Row(0x15, "Twin Region", 8704, 7936, "524"));

            Console("show hyperlinks over the seeded rows", "show", "hyperlinks");

            // ---- link-region, every argument form ----
            // `RunCommand` 547–560 removes the head word and hands the rest to
            // `RunHGCommand`, so these arrays are what the console passes and
            // the counts are the counts `RunHGCommand` tests.
            Console("link-region with no argument at all", "link-region");
            Console("link-region with one word that is no file", "link-region", "nowhere.xml");
            Console("link-region with two words and no such file",
                "link-region", "nowhere.xml", "excludelist:alpha");

            // The three-word `http` form: 570–571 leaves `remoteName` null.
            Console("link-region to the stub with three words",
                "link-region", "1024", "2048", stubUri);
            Console("link-region to the stub with four words",
                "link-region", "1280", "2304", stubUri, "Remote One");
            Console("link-region to the stub with five words",
                "link-region", "1536", "2560", stubUri, "Remote", "Two");
            // The same coordinate twice: 335–343 finds the row the first link
            // stored and answers "Coordinates are already in use".
            Console("link-region to an occupied coordinate",
                "link-region", "1024", "2048", stubUri);
            // The stub answers the nil UUID for this name and a fault for that
            // one, which are the 366–371 refusal and the connector's IsFault
            // arm.
            Console("link-region the stub answers with a nil UUID",
                "link-region", "1792", "2816", stubUri, StubGatekeeper.NilUuidName);
            Console("link-region the stub answers with a fault",
                "link-region", "2048", "3072", stubUri, StubGatekeeper.FaultName);

            // The `host:port` form (615–631): two parts, so nothing is inserted
            // and 631 rebuilds the URI.
            Console("link-region with a host and port third word",
                "link-region", "2304", "3328", StubHost + ':' + m_port);
            // Three parts: 624–630 inserts the third at index 3, so the name
            // reaches `RunLinkRegionCommand` as a fourth word.
            Console("link-region with a host, port and name third word",
                "link-region", "2560", "3584", StubHost + ':' + m_port + ":Named Link");

            // This grid's own gatekeeper: 327–332 refuses.
            Console("link-region to this grid's own gatekeeper",
                "link-region", "2816", "3840", "http://" + OwnHost + ':' + m_port + '/');

            // A coordinate that is not a number throws out of 567 with no catch
            // between it and the dispatcher, and one outside `Int32` throws
            // `OverflowException` from the same line.
            Console("link-region with a coordinate that is not a number",
                "link-region", "abc", "2048", stubUri);
            Console("link-region with a coordinate outside Int32",
                "link-region", "99999999999", "2048", stubUri);

            // The deprecated form (636–674). `serverURI` stays null through the
            // nine-argument overload at 276–278, so `GridRegion`'s getter
            // (`IGridService.cs` 150–161) builds the URI from the host and port
            // the command was given and the call reaches the stub. The fourth
            // word is read at 646 as `externalPort` and the local name is never
            // read at all: 664–673 has that branch commented out.
            Console("link-region in the deprecated four-word form",
                "link-region", "3072", "4096", StubHost, m_port.ToString(CultureInfo.InvariantCulture));
            // Three words: the old-format branch reads `cmdparams[3]` at 646,
            // which is past the end, and the catch at 651 names the throw.
            Console("link-region in the deprecated three-word form",
                "link-region", "3328", "4352", StubHost);
            Console("link-region in the deprecated form with a bad coordinate",
                "link-region", "1024", "notanumber", StubHost, m_port.ToString(CultureInfo.InvariantCulture));
            Console("link-region in the deprecated form with an overflowing coordinate",
                "link-region", "99999999999", "2048", StubHost, "8002");
            // A minus sign on a non-zero magnitude, which is the shape
            // `Convert.ToUInt32` and `UInt32.TryParse` are known to answer
            // differently for, and which no step above reaches: `99999999999`
            // is too large for either, `notanumber` is not a number for both.
            // Two steps because the two conversions are at different places —
            // the first coordinate at 644 and the port at 646 — and the port
            // one is only reached when the coordinate one has not thrown. The
            // second step's coordinates are the west hyperlink's, which is
            // harmless: 646 throws before `TryCreateLink` ever sees them.
            Console("link-region in the deprecated form with a negative coordinate",
                "link-region", "-1", "2048", StubHost, "8002");
            Console("link-region in the deprecated form with a negative port",
                "link-region", "7936", "7936", StubHost, "-1");

            Probe("the hyperlink rows after the link-region forms");

            // ---- unlink-region ----
            Console("unlink-region with no word", "unlink-region");
            Console("unlink-region a hyperlink", "unlink-region", "West Link");
            Probe("the hyperlink rows after unlinking the west link");
            Console("unlink-region a name that is not there", "unlink-region", "Nowhere");
            Console("unlink-region a name whose first row is not a hyperlink",
                "unlink-region", "Plain Region");
            // 684 joins every word, so a two-word name reaches the search whole.
            Console("unlink-region the duplicated name across two words",
                "unlink-region", "Twin", "Region");
            Probe("the hyperlink rows after unlinking the duplicated name");
        }

        /// The link-file rounds. Every file is read twice: once through Nini
        /// alone, to record what the reader answered, and once through
        /// `link-region <path>`, to record what the pin did with it.
        public void LinkFiles()
        {
            // A well-formed file whose two sections both link. Success writes no
            // console line at all — 773–774 prints only on failure — so the
            // request bodies are the whole witness.
            Nini("links.xml read by Nini", "links");
            LinkFile("link-region over the well-formed file", "links");

            // The exclude word, and the same word in mixed case: 703 and 705
            // lower-case the argument and 706 strips exactly twelve characters, so
            // `EXCLUDELIST:ALPHA` and `excludelist:alpha` are one list. 701 only
            // reads the argument when there are exactly two words. Each of these
            // runs over its own file at its own coordinates, because the first
            // run above already stored the well-formed file's two rows and a
            // second run over them would answer the coordinate refusal.
            Nini("exclude-one.xml read by Nini", "exclude-one");
            LinkFile("link-region over the file with an exclude list", "exclude-one", "excludelist:alpha");
            Nini("exclude-case.xml read by Nini", "exclude-case");
            LinkFile("link-region over the file with a mixed-case exclude list",
                "exclude-case", "EXCLUDELIST:ALPHA");
            // An empty list: 709 splits "" on ';' into one empty entry, which no
            // section name equals, so nothing is skipped and both sections link.
            Nini("exclude-empty.xml read by Nini", "exclude-empty");
            LinkFile("link-region over the file with an empty exclude list",
                "exclude-empty", "excludelist:");
            // A section name whose case differs from the list entry: 720
            // lower-cases the config's own name and compares ordinally, so
            // `ALPHA` is skipped by `excludelist:alpha` even though the file
            // spells it upper case.
            Nini("mixedcase.xml read by Nini", "mixedcase");
            LinkFile("link-region over the file with an upper-case section name",
                "mixedcase", "excludelist:alpha");

            // A section whose `xloc` is not a number. `Convert.ToUInt32` at 748
            // throws into the one `catch` at 733, which logs `e.ToString()` and
            // returns: the `for` loop at 713 leaves, the third section is never
            // reached, and the console carries no line. The request bodies say
            // how many sections linked before it.
            Nini("badxloc.xml read by Nini", "badxloc");
            LinkFile("link-region over the file whose second section has no number", "badxloc");

            // Both arms of the rule at 761–763, one section per file so the
            // request bodies say which arm a section reached. The values are
            // chosen by reasoning about `uint` wrap-around:
            //
            // * `real-both-zero` carries no `real-xloc` or `real-yloc` key, so
            //   752–753 answer "0" and the first arm (761) links it.
            // * `real-equal` sets both keys to the section's own coordinates, so
            //   both differences are zero and the second arm's two conjuncts
            //   hold.
            // * `real-within` sets them six below, still under 3896.
            // * `real-far-x` sets `real-xloc` 100000 against `xloc` 21504:
            //   `realXLoc - xloc` is 78496 and `xloc - realXLoc` wraps to
            //   4294888800, neither below 3896, so the X conjunct fails and the
            //   `&&` at 762 refuses the section whatever Y does.
            // * `real-far-y` passes X and fails Y the same way, which is what
            //   says the test is a conjunction and not a disjunction.
            // * `real-wrap-x` is the wrap arm: `real-xloc` is 4294967290 and
            //   `xloc` is 5, so `realXLoc - xloc` is 4294967285 and fails, while
            //   `xloc - realXLoc` wraps to 11 and passes, and Y's difference is
            //   zero. A signed reading of the same pair is a difference of over
            //   four billion and would refuse; the `uint` subtraction is what
            //   links it.
            // * `real-no-y` sets `real-xloc` to the section's own X and leaves
            //   `real-yloc` out, so the first arm is false (761 needs both zero)
            //   and Y's difference is 22528 against 3896: refused.
            foreach (string arm in new[]
            {
                "real-both-zero", "real-equal", "real-within",
                "real-far-x", "real-far-y", "real-wrap-x", "real-no-y",
            })
            {
                Nini(arm + ".xml read by Nini", arm);
                LinkFile("link-region over " + arm + ".xml", arm);
            }

            // A section with no `Name` attribute, and a section carrying the same
            // key twice. Both are Nini's own answers, and the port has to refuse
            // what Nini refuses, or throw where Nini does not.
            Nini("noname.xml read by Nini", "noname");
            LinkFile("link-region over the file with a section that has no name", "noname");
            Nini("dupkey.xml read by Nini", "dupkey");
            LinkFile("link-region over the file with a repeated key", "dupkey");

            // A document with a declaration. 697's `XmlReader.Create` defaults to
            // `DtdProcessing.Prohibit`, so the reader throws before Nini sees
            // anything and 733's catch logs it.
            Nini("doctype.xml read by Nini", "doctype");
            LinkFile("link-region over the file with a document type declaration", "doctype");

            // A section whose `xloc` carries a minus sign, which settles the
            // same question for the file path as the two steps above settle it
            // for the command: `Convert.ToUInt32` at 748 either throws
            // `OverflowException` or `FormatException` on a negative magnitude,
            // and the console cannot tell which, because 733's catch takes it
            // and 735 logs `e.ToString()` and nothing is printed. So this step
            // records zero requests and zero outputs, and the Nini step beside
            // it records the text Nini answered `xloc` with.
            Nini("negxloc.xml read by Nini", "negxloc");
            LinkFile("link-region over the file whose section has a negative xloc", "negxloc");

            Probe("the hyperlink rows after the link file rounds");
        }

        /// `link-mapping` writes no console output on any path — 582–599 has no
        /// `Output` call — so each step records an empty `outputs` array and the
        /// statics' effect is witnessed through a link file run at each stage:
        /// 755–759 replaces a section's coordinates with `(xloc % 100) +
        /// m_autoMappingX` when `m_enableAutoMapping` is set, and the probe after
        /// each run records where the row landed. Three files at three
        /// coordinate pairs, so no stage collides with another and each probe
        /// says which shift was in force.
        public void Mappings()
        {
            // 30976 << 8 = 7929856 with the mapping off.
            Nini("mapping.xml read by Nini", "mapping");
            LinkFile("link-region over the mapping file before any mapping", "mapping");
            Probe("the row the mapping file linked before any mapping");

            Console("link-mapping with no word", "link-mapping");
            Console("link-mapping with one word", "link-mapping", "5");
            Console("link-mapping with three words", "link-mapping", "5", "7", "9");
            Console("link-mapping with two numbers", "link-mapping", "5", "7");
            // (30976 % 100) + 5 = 81 and (30976 % 100) + 7 = 83, so the row
            // lands at <20736,21248> rather than at 7929856.
            Nini("shifted.xml read by Nini", "shifted");
            LinkFile("link-region over the mapping file after the mapping is set", "shifted");
            Probe("the row the shifted mapping file linked after the mapping was set");

            // 592–597: the catch resets both statics and clears the flag, so the
            // next file links at its own coordinates again. Had the reset not
            // happened, this row would have landed at ((31232 % 100) + 5,
            // (31232 % 100) + 7) = <9472,9984> rather than at 31232 << 8.
            Console("link-mapping with a word that is not a number", "link-mapping", "x", "7");
            Nini("reset.xml read by Nini", "reset");
            LinkFile("link-region over the mapping file after the bad mapping", "reset");
            Probe("the row the mapping file linked after the bad mapping");
        }

        /// The rows whose `flags` cell the store cannot read, and the two
        /// commands that read it. These are seeded last, because
        /// `NullRegionData.Get(int, UUID)` (297) converts every row's `flags`
        /// cell too and a malformed row would take the probe with it.
        public void FinalSeedsAndRefusals()
        {
            Seed("seed the row with no flags cell", Row(0x16, "No Flags Cell", 8960, 7936, null));
            Seed("seed the row with a flags cell that is not a number",
                Row(0x17, "Bad Flags", 9216, 7936, "abc"));

            Console("unlink-region a row with no flags cell", "unlink-region", "No Flags Cell");
            Console("unlink-region a row whose flags cell is not a number",
                "unlink-region", "Bad Flags");
            Console("show hyperlinks over a store with a malformed flags cell",
                "show", "hyperlinks");
        }

        /// The link files' texts, keyed by the name the steps use. `@@PORT@@`
        /// stands for the run's allocated port and is substituted when the file
        /// is written; the fixture carries the token, so the recorded bytes do
        /// not depend on the host.
        public void WriteLinkFiles()
        {
            // Every coordinate below is one no console step above uses and none
            // of the arms or mapping stages uses.
            //
            // The two-section files are spaced **512** region coordinates apart,
            // not 256. `Pair` puts the second section at `base + 256`, and
            // `TryCreateLinkImpl` 335–343 refuses a coordinate a row already
            // holds, so a 256 stride lands each file's second section exactly on
            // the next file's first: the run then records the neighbour's
            // "Coordinates are already in use" instead of the link, and a file
            // meant to show two sections linking shows one. 512 leaves a whole
            // region of clearance between one file's second section and the next
            // file's first.
            m_texts["links"] = Pair("Alpha", "Beta", 4608, localNames: true);
            m_texts["exclude-one"] = Pair("Alpha", "Beta", 5120, localNames: false);
            m_texts["exclude-case"] = Pair("Alpha", "Beta", 5632, localNames: false);
            m_texts["exclude-empty"] = Pair("Alpha", "Beta", 6144, localNames: false);
            // The upper-case section name, which 720 lower-cases before the
            // ordinal comparison against the exclude entry.
            m_texts["mixedcase"] = Pair("ALPHA", "Beta", 6656, localNames: false);
            // Three sections, the middle one's `xloc` not a number: `First` links
            // and is the count the step witnesses, `Second` throws, and `Third` —
            // at a coordinate nothing else holds, so the only reason it does not
            // link is that the `for` loop at 713 left.
            m_texts["badxloc"] = """
                <Nini>
                  <Section Name="First">
                    <Key Name="xloc" Value="7168"/>
                    <Key Name="yloc" Value="7168"/>
                    <Key Name="externalPort" Value="@@PORT@@"/>
                    <Key Name="externalHostName" Value="127.0.0.1"/>
                  </Section>
                  <Section Name="Second">
                    <Key Name="xloc" Value="notanumber"/>
                    <Key Name="yloc" Value="7424"/>
                    <Key Name="externalPort" Value="@@PORT@@"/>
                    <Key Name="externalHostName" Value="127.0.0.1"/>
                  </Section>
                  <Section Name="Third">
                    <Key Name="xloc" Value="7680"/>
                    <Key Name="yloc" Value="7680"/>
                    <Key Name="externalPort" Value="@@PORT@@"/>
                    <Key Name="externalHostName" Value="127.0.0.1"/>
                  </Section>
                </Nini>
                """;
            // The three files below throw inside Nini or inside `XmlReader`, so
            // none of them stores a row and their coordinates are free; they are
            // still kept off every coordinate above so that a future change which
            // makes one of them parse does not silently collide.
            m_texts["noname"] = """
                <Nini>
                  <Section>
                    <Key Name="xloc" Value="7936"/>
                    <Key Name="yloc" Value="7936"/>
                    <Key Name="externalPort" Value="@@PORT@@"/>
                    <Key Name="externalHostName" Value="127.0.0.1"/>
                  </Section>
                </Nini>
                """;
            m_texts["dupkey"] = """
                <Nini>
                  <Section Name="Twice">
                    <Key Name="xloc" Value="8192"/>
                    <Key Name="xloc" Value="8448"/>
                    <Key Name="yloc" Value="8192"/>
                    <Key Name="externalPort" Value="@@PORT@@"/>
                    <Key Name="externalHostName" Value="127.0.0.1"/>
                  </Section>
                </Nini>
                """;
            m_texts["doctype"] = """
                <?xml version="1.0" encoding="utf-8"?>
                <!DOCTYPE Nini>
                <Nini>
                  <Section Name="Declared">
                    <Key Name="xloc" Value="8704"/>
                    <Key Name="yloc" Value="8704"/>
                    <Key Name="externalPort" Value="@@PORT@@"/>
                    <Key Name="externalHostName" Value="127.0.0.1"/>
                  </Section>
                </Nini>
                """;

            // The three mapping stages. `mapping` and `shifted` are the same
            // coordinates at two mapping states; `reset` is a third pair, so
            // the stage after the reset collides with neither.
            m_texts["mapping"] = Arm("Mapped", 30976, 30976);
            m_texts["shifted"] = Arm("Shifted", 30976, 30976);
            m_texts["reset"] = Arm("Reset", 31232, 31232);

            // The seven arm files, one section each, at coordinates nothing
            // else in the run uses.
            m_texts["real-both-zero"] = Arm("BothZero", 20480, 20480, null, null);
            m_texts["real-equal"] = Arm("Equal", 20736, 20736, "20736", "20736");
            m_texts["real-within"] = Arm("Within", 20992, 21248, "20998", "21242");
            m_texts["real-far-x"] = Arm("FarX", 21504, 21504, "100000", "21504");
            m_texts["real-far-y"] = Arm("FarY", 21760, 21760, "21760", "100000");
            m_texts["real-wrap-x"] = Arm("WrapX", 5, 22016, "4294967290", "22016");
            m_texts["real-no-y"] = Arm("NoY", 22272, 22528, "22272", null);

            // A negative `xloc`, asking of 748 what the two negative command
            // steps ask of 644 and 646: what `Convert.ToUInt32` throws on a
            // minus sign carried by a non-zero magnitude. `Arm` writes the
            // coordinate out of an `int`, so `-1` lands in the file as
            // `Value="-1"`, which is the text Nini answers and the conversion is
            // handed. 9984 is a coordinate nothing else in the run uses, and the
            // throw means it is never reached.
            m_texts["negxloc"] = Arm("NegX", -1, 9984);

            foreach ((string name, string text) in m_texts)
            {
                string path = Path.Combine(m_tempDir, name + ".xml");
                File.WriteAllText(path,
                    text.Replace(PortToken, m_port.ToString(CultureInfo.InvariantCulture),
                        StringComparison.Ordinal));
                m_paths[name] = path;
            }
        }

        /// A two-section file: `firstName` at (base, base) and `secondName` at
        /// (base + 256, base + 256), both pointing at the stub. `localNames` adds
        /// the `localName` key, which `ReadLinkFromConfig` 771 reads **after**
        /// `AddHyperlinkRegion` has stored the row, so it cannot change what the
        /// store holds — that is why the Nini reading of the file is the only
        /// witness of it.
        static string Pair(string firstName, string secondName, int base_, bool localNames) =>
            "<Nini>\n" + Section(firstName, base_, base_, localNames ? firstName + " Local" : null)
            + Section(secondName, base_ + 256, base_ + 256, localNames ? secondName + " Local" : null)
            + "</Nini>\n";

        static string Section(string name, int x, int y, string? localName)
        {
            var keys = new StringBuilder();
            void Key(string key, string value) =>
                keys.AppendLine("      <Key Name=\"" + key + "\" Value=\"" + value + "\"/>");
            Key("xloc", x.ToString(CultureInfo.InvariantCulture));
            Key("yloc", y.ToString(CultureInfo.InvariantCulture));
            Key("externalPort", PortToken);
            Key("externalHostName", StubHost);
            if (localName is not null)
                Key("localName", localName);
            return "    <Section Name=\"" + name + "\">\n" + keys + "    </Section>\n";
        }

        static string Arm(string name, int x, int y, string? realX = null, string? realY = null)
        {
            var keys = new StringBuilder();
            void Key(string key, string value) =>
                keys.AppendLine("        <Key Name=\"" + key + "\" Value=\"" + value + "\"/>");
            Key("xloc", x.ToString(CultureInfo.InvariantCulture));
            Key("yloc", y.ToString(CultureInfo.InvariantCulture));
            Key("externalPort", PortToken);
            Key("externalHostName", StubHost);
            if (realX is not null)
                Key("real-xloc", realX);
            if (realY is not null)
                Key("real-yloc", realY);
            return "<Nini>\n      <Section Name=\"" + name + "\">\n" + keys
                + "      </Section>\n    </Nini>\n";
        }

        /// A seeded row. The ids run from `0x11` and the stub's answers run from
        /// `0xa0` (`StubGatekeeper.LinkedId`), so a stored row and an answered one
        /// never meet at `TryCreateLinkImpl` 373–380's duplicate-id branch.
        static RegionData Row(int suffix, string name, int x, int y, string? flags)
        {
            UUID id = UUID.Parse($"dddddddd-dddd-4000-8000-{suffix:x12}");
            var data = new Dictionary<string, object>
            {
                ["uuid"] = id.ToString(),
                ["locX"] = (x >> 8).ToString(CultureInfo.InvariantCulture),
                ["locY"] = (y >> 8).ToString(CultureInfo.InvariantCulture),
                ["sizeX"] = "256",
                ["sizeY"] = "256",
                ["regionName"] = name,
                ["serverIP"] = "10.1.0.1",
                ["serverHttpPort"] = "9000",
                ["serverURI"] = "http://10.1.0.1:9000/",
                ["serverPort"] = "8002",
                ["regionMapTexture"] = "00000000-0000-0000-0000-000000000000",
                ["parcelMapTexture"] = "00000000-0000-0000-0000-000000000000",
                ["access"] = "13",
                ["regionSecret"] = "seed-secret",
                ["owner_uuid"] = "00000000-0000-4000-8000-0000000000ff",
                ["Token"] = "token-" + name.Replace(' ', '-'),
                ["regionHandle"] = (((ulong)(uint)(x >> 8)) << 32 | (uint)(y >> 8))
                    .ToString(CultureInfo.InvariantCulture),
                ["last_seen"] = "1700000000",
            };
            if (flags != null)
                data["flags"] = flags;
            return new RegionData
            {
                RegionID = id,
                ScopeID = UUID.Zero,
                RegionName = name,
                posX = x,
                posY = y,
                sizeX = 256,
                sizeY = 256,
                Data = data,
            };
        }
    }
}