// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q676 observation: what Pin10 `save oar` writes, and what it calls the
// members it writes. Q677 adds one group to it.
//
// Five groups of cases. The `saves` group calls
// ArchiverModule.HandleSaveOarConsoleCommand on an in-process scene and reads
// the archive back with the pinned TarArchiveReader, so the member paths and
// their order are the writer's own and not a re-derivation of them. The
// `grammar` group runs the console forms the seven recorded lines never use —
// the `--` pieces, the `+` and `-` suffixes, the bundles and inline values of
// the two short options that take a value, and the unregistered forms —
// through the handler's own `NDesk.Options` registrations copied verbatim and
// through the handler itself, and records what each of the two runs answered.
// The `controls` group calls ArchiveWriteRequest.CreateControlFile over scenes
// the program places on the grid, with the `datetime` element replaced by a
// fixed stamp. The `names` group calls the pinned ArchiveConstants naming
// functions over fixed ids, names and positions. The `serialise` group (Q677)
// calls the pinned SerialiserModule.SerializeGroupToXml2 over the placed prim
// under the option dictionaries `--publish` and `-home` fill, which is the call
// ArchiveWriteRequest.Save makes at 624.
//
// A member's body is not recorded, with the one exception of the `serialise`
// group's documents, which are the object writer's own output and not an archive
// member: the archive bodies belong to the rows that write them (P5.66 writes
// `settings/` and `landdata/`, P5.64 `objects/` and `terrains/`, P5.65
// `assets/`), and a size in the `saves` group would go red on a change those
// rows own. What the `saves` group records is the layout: which members exist,
// in what order, with which type flag, and the control file's own text.
//
// The compressed bytes are not recorded either. Ferroan writes the same tar
// stream through flate2, whose deflate output is not .NET GZipStream's, so a
// gzip comparison would fail on a correct port; the tar stream inside is what
// the fixture pins, byte for byte, through fixtures/oar-control.

using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Serialization;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.CoreModules.World.Archiver;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Serialiser;
using OpenSim.Region.CoreModules.World.Terrain;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using RegionInfo = OpenSim.Framework.RegionInfo;

namespace Ferroan.OarSaveOracle;

static class Program
{
    const string Fixture = "save.json";
    const string Stamp = "1700000000";

    static readonly UUID SceneId = new("11111111-2222-3333-4444-555555555555");
    static readonly UUID WestId = new("11111111-1111-1111-1111-111111111111");
    static readonly UUID EastId = new("22222222-2222-2222-2222-222222222222");
    static readonly UUID NorthId = new("33333333-3333-3333-3333-333333333333");
    static readonly UUID PrimOwner = new("eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee");
    static readonly UUID ObjectA = new("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb");
    static readonly UUID ObjectB = new("cccccccc-cccc-4ccc-8ccc-cccccccccccc");
    static readonly UUID ParcelA = new("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa");
    static readonly UUID ParcelB = new("dddddddd-dddd-4ddd-8ddd-dddddddddddd");

    /// <summary>
    /// The files the recorded values came from: the five the layout and the
    /// console observations call, and the three Q677 adds for the object
    /// writer's two options.
    /// </summary>
    static readonly string[] Sources =
    {
        "Source/OpenSim.Region.CoreModules/World/Archiver/ArchiverModule.cs",
        "Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveWriteRequest.cs",
        "Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveScenesGroup.cs",
        "Source/OpenSim.Framework.Serialization/ArchiveConstants.cs",
        "Source/OpenSim.Framework.Serialization/TarArchiveReader.cs",
        "Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs",
        "Source/OpenSim.Framework.Serialization/External/ExternalRepresentationUtils.cs",
        "Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs",
    };

    static int Main(string[] args)
    {
        var enUs = CultureInfo.GetCultureInfo("en-US");
        CultureInfo.CurrentCulture = enUs;
        CultureInfo.CurrentUICulture = enUs;
        CultureInfo.DefaultThreadCurrentCulture = enUs;
        CultureInfo.DefaultThreadCurrentUICulture = enUs;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: OarSaveOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        // The fixture is labelled with the revision it was recorded at and built
        // from the sources the reference root names, so the two are bound here
        // rather than trusted: the argument has to be the pin
        // docs/REFERENCES.md records, and that pin has to be the HEAD of the
        // checkout the assembly was compiled against. tools/skywater-oracle
        // carries the same three-way check.
        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("oar-save: " + mismatch);
            return 2;
        }

        // SceneHelpers loads service plugins by a relative filename, and the
        // console writes region.oar into the working directory.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        string scratch = Path.Combine(
            Path.GetTempPath(), "ferroan-oar-save-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(scratch);

        ArchiverModule archiver;
        Scene scene;
        string terrain;
        string serialiser;
        try
        {
            var config = new IniConfigSource();
            config.AddConfig("Modules");
            config.Configs["Modules"].Set("UserManagementModule", "BasicUserManagementModule");
            var helpers = new SceneHelpers();
            scene = helpers.SetupScene("SaveOar", SceneId, 1000, 1000, config);
            archiver = new ArchiverModule();
            var users = new UserManagementModule();
            SceneHelpers.SetupSceneModules(scene, config, archiver, users);
            scene.SetModuleInterfaces();
            if (scene.UserManagementModule == null)
            {
                Console.Error.WriteLine("oar-save: UserManagementModule was not registered");
                return 3;
            }

            // `Save` asks the scene for an ITerrainModule before it writes the
            // terrain member, and for an IRegionSerialiserModule before each
            // object, so without either the save stops where the module is
            // missing and never reaches the members after it. Each is
            // registered on its own: a failure of its own is recorded rather
            // than allowed to take the archiver, the parcels and the other
            // module with it.
            terrain = RegisterModule(scene, config, new TerrainModule());
            if (scene.RequestModuleInterface<ITerrainModule>() == null)
                terrain += " but no ITerrainModule is on the scene";
            serialiser = RegisterModule(scene, config, new SerialiserModule());
            if (scene.RequestModuleInterface<IRegionSerialiserModule>() == null)
                serialiser += " but no IRegionSerialiserModule is on the scene";

            // TestLandChannel's default parcel takes its GlobalID from
            // LandObject's constructor, which draws one at random, so the
            // recording would differ between two runs. The parcels are the
            // fixture's own data, like the region ids below, and two of them
            // exercise the per-parcel loop and its order.
            var parcels = scene.LandChannel.AllParcels();
            parcels.Clear();
            foreach (UUID parcel in new[] { ParcelA, ParcelB })
            {
                var land = new LandObject(UUID.Zero, false, scene);
                land.LandData.GlobalID = parcel;
                parcels.Add(land);
            }
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("oar-save: the in-process scene could not be set up: "
                + error.GetType().FullName + ": " + error.Message);
            return 3;
        }

        var saves = new List<Dictionary<string, object>>
        {
            RunSave("default", scratch, archiver, new[] { "save", "oar" }),
            RunSave("noassets", scratch, archiver, new[] { "save", "oar", "--noassets" }),
            RunSave("explicit-path", scratch, archiver, new[] { "save", "oar", "isle.oar", "--noassets" }),
            RunSave("profile-warns", scratch, archiver,
                new[] { "save", "oar", "-profile", "isle", "--noassets" }),
            RunSave("publish-and-perm", scratch, archiver,
                new[] { "save", "oar", "--noassets", "--publish", "--perm=full" }),
            RunSave("all", scratch, archiver, new[] { "save", "oar", "--all", "--noassets" }),
        };
        Progress("saves");

        // The grammar the seven recorded lines never use. Each line runs twice,
        // over the same empty scene the first six saves ran over and before the
        // prim goes in: once through the handler's own `NDesk.Options`
        // registrations copied verbatim, so the parse's answer is recorded, and
        // once through `HandleSaveOarConsoleCommand` itself, so what the command
        // wrote is recorded. The two runs must agree on every line; a
        // disagreement means the copy has drifted from the handler and the
        // recording is refused rather than committed.
        var grammar = new List<Dictionary<string, object>>
        {
            Grammar("dash-dash-close", scratch, archiver,
                new[] { "save", "oar", "--", "--noassets" }),
            Grammar("dash-dash-path", scratch, archiver,
                new[] { "save", "oar", "--", "--", "region.oar" }),
            Grammar("dash-dash-pending-value", scratch, archiver,
                new[] { "save", "oar", "--home", "--", "x.oar" }),
            Grammar("all-plus", scratch, archiver,
                new[] { "save", "oar", "--all+", "region.oar" }),
            Grammar("all-minus", scratch, archiver,
                new[] { "save", "oar", "--all-", "region.oar" }),
            Grammar("noassets-plus", scratch, archiver,
                new[] { "save", "oar", "--noassets+" }),
            Grammar("home-plus", scratch, archiver,
                new[] { "save", "oar", "--home+" }),
            Grammar("home-minus", scratch, archiver,
                new[] { "save", "oar", "--home-", "region.oar" }),
            Grammar("home-empty", scratch, archiver,
                new[] { "save", "oar", "--home=" }),
            Grammar("bundle-short-value", scratch, archiver,
                new[] { "save", "oar", "-ph", "x" }),
            Grammar("inline-short-value", scratch, archiver,
                new[] { "save", "oar", "-pisle" }),
            Grammar("short-separate-value", scratch, archiver,
                new[] { "save", "oar", "-p", "isle" }),
            Grammar("short-equals", scratch, archiver,
                new[] { "save", "oar", "-h=isle" }),
            Grammar("home-colon", scratch, archiver,
                new[] { "save", "oar", "--home:Isle" }),
            Grammar("unknown-long", scratch, archiver,
                new[] { "save", "oar", "--wat" }),
            Grammar("unknown-short", scratch, archiver,
                new[] { "save", "oar", "-q" }),
            Grammar("unknown-plus", scratch, archiver,
                new[] { "save", "oar", "--wat+" }),
            Grammar("pending-short", scratch, archiver,
                new[] { "save", "oar", "-p" }),
        };
        foreach (Dictionary<string, object> record in grammar)
        {
            string drift = GrammarDrift(record);
            if (drift != null)
            {
                Console.Error.WriteLine("oar-save: " + drift);
                return 2;
            }
        }
        Progress("grammar");

        // The prim goes in after those six, so the asset-heavy `default` case
        // runs over an empty scene and the object member is recorded on its own
        // with --noassets. The pin's own test helper builds it: one part named
        // "<prefix>Part1" at the region origin with a fixed id.
        var prim = PlacePrim(scene);
        Progress("prim " + ((bool)prim["added"] ? "added" : "failed"));
        saves.Add(RunSave("with-prim", scratch, archiver, new[] { "save", "oar", "--noassets" }));

        // Q677: the object XML the pinned serializer writes for that prim under
        // the two options `--publish` and `-home` set. The group is the one
        // `ArchiveOneRegion` reaches, taken from the scene's own entities, and
        // the module is the one the scene holds, which is the one `SOPToXml2`
        // resolves through `sop.ParentGroup.Scene`.
        SceneObjectGroup serialised = null;
        foreach (var entity in scene.GetEntities())
        {
            if (entity is SceneObjectGroup candidate)
            {
                serialised = candidate;
                break;
            }
        }
        var serialise = Serialise(serialised, scene.UserManagementModule);
        Progress(
            "serialise "
                + ((List<Dictionary<string, object>>)serialise["cases"]).Count
                + " cases, seed "
                + (serialise["setup_error"] == null ? "loaded" : "failed"));

        var controls = new List<Dictionary<string, object>>
        {
            Control("single", false, true, new[] { Placed(WestId, "Home", 4, 5, 256) }),
            Control("single-noassets", false, false, new[] { Placed(WestId, "Home", 4, 5, 256) }),
            Control("multi", true, true, new[]
            {
                Placed(WestId, "West", 10, 20, 256),
                Placed(EastId, "East Isle", 12, 20, 512),
                Placed(NorthId, "North", 10, 22, 256),
            }),
            Control("multi-one", true, true, new[] { Placed(WestId, "West", 10, 20, 256) }),
            Control("multi-empty", true, true, Array.Empty<Scene>()),
            Control("multi-varregion", true, true, new[]
            {
                Placed(WestId, "Small", 0, 0, 512),
                Placed(EastId, "Wide", 1, 0, 1024),
            }),
        };

        Progress("controls");

        var fixture = new Dictionary<string, object>
        {
            ["pin"] = args[3],
            ["stamp"] = Stamp,
            ["sources"] = Sources,
            ["scene"] = new Dictionary<string, object>
            {
                ["id"] = SceneId.ToString(),
                ["name"] = "SaveOar",
                ["loc_x"] = 1000,
                ["loc_y"] = 1000,
                ["size_x"] = (int)scene.RegionInfo.RegionSizeX,
                ["size_y"] = (int)scene.RegionInfo.RegionSizeY,
            },
            ["prim"] = prim,
            ["serialise"] = serialise,
            ["terrain_module"] = terrain,
            ["serialiser_module"] = serialiser,
            ["parcels"] = new[] { ParcelA.ToString(), ParcelB.ToString() },
            ["saves"] = saves,
            ["grammar"] = grammar,
            ["controls"] = controls,
            ["names"] = NameCases(),
        };

        string json = JsonSerializer.Serialize(fixture, new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";
        string path = Path.GetFullPath(Path.Combine(args[1], Fixture));
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"oar-save: missing fixture {path}");
                return 1;
            }
            if (File.ReadAllText(path).ReplaceLineEndings("\n") != json)
            {
                Console.Error.WriteLine("oar-save: fixture differs from the pinned observation");
                return 1;
            }
        }
        try
        {
            Directory.Delete(scratch, true);
        }
        catch (IOException)
        {
            // The scratch directory is under the temp directory and holds no
            // evidence; leaving it behind is not worth failing the run over.
        }

        Console.WriteLine(
            $"oar-save: {saves.Count} saves, {grammar.Count} grammar lines, "
            + $"{controls.Count} control files and "
            + $"{((List<Dictionary<string, object>>)fixture["names"]).Count} names, {args[0]} passed");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is. The root is the one
    /// baked into this assembly at build time, so a <c>--revision</c> that
    /// disagrees with it, with the pin <c>docs/REFERENCES.md</c> records, or
    /// with that checkout's own <c>HEAD</c> cannot label the fixture.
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

    /// <summary>
    /// <c>git</c>'s trimmed standard output, or <see langword="null"/> when the
    /// command could not run or failed. The reference checkout is read, never
    /// modified.
    /// </summary>
    static string Git(string directory, params string[] gitArgs)
    {
        var start = new ProcessStartInfo("git")
        {
            WorkingDirectory = directory,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        start.ArgumentList.Add("-C");
        start.ArgumentList.Add(directory);
        foreach (string argument in gitArgs)
        {
            start.ArgumentList.Add(argument);
        }
        try
        {
            using Process process = Process.Start(start);
            string output = process.StandardOutput.ReadToEnd();
            process.WaitForExit();
            return process.ExitCode == 0 ? output.Trim() : null;
        }
        catch (Exception)
        {
            return null;
        }
    }

    // ------------------------------------------------------------------ saves

    /// <summary>
    /// A line on the standard error, which <c>RunSave</c> does not redirect, so
    /// a run that stops can be seen to have stopped between two cases.
    /// </summary>
    static void Progress(string stage)
    {
        Console.Error.WriteLine("oar-save: " + stage);
    }

    /// <summary>
    /// One <c>HandleSaveOarConsoleCommand</c> line, and the members the archive
    /// it wrote holds.
    /// </summary>
    static Dictionary<string, object> RunSave(string name, string scratch, ArchiverModule archiver, string[] args)
    {
        // One directory per case, so a case that writes nothing cannot be
        // answered by the previous case's archive. The path the console resolved
        // is the file that appeared rather than a guess at argv[2]: `-profile`
        // takes a value, so `-profile isle` leaves `isle` out of the positional
        // list and the default name is the one written.
        string dir = Path.Combine(scratch, name);
        Directory.CreateDirectory(dir);
        var members = new List<Dictionary<string, object>>();
        string thrown = null;
        string console;
        var captured = new StringWriter();
        TextWriter previous = Console.Out;
        Directory.SetCurrentDirectory(dir);
        Progress("save " + name);
        try
        {
            Console.SetOut(captured);
            archiver.HandleSaveOarConsoleCommand("save oar", args);
        }
        catch (Exception error)
        {
            thrown = error.GetType().FullName + ": " + error.Message;
        }
        finally
        {
            Console.SetOut(previous);
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        }
        console = captured.ToString();
        Progress("save " + name + " returned");

        string[] writtenFiles = Directory.GetFiles(dir, "*.oar");
        string file = writtenFiles.Length == 1 ? Path.GetFileName(writtenFiles[0]) : null;
        bool exists = file != null;
        if (exists)
        {
            using var gzip = new System.IO.Compression.GZipStream(
                File.OpenRead(Path.Combine(dir, file)),
                System.IO.Compression.CompressionMode.Decompress);
            var reader = new TarArchiveReader(gzip);
            while (true)
            {
                byte[] body;
                string path;
                TarArchiveReader.TarEntryType kind;
                try
                {
                    body = reader.ReadEntry(out path, out kind);
                }
                catch (Exception)
                {
                    // A header the reader cannot finish. That is what a
                    // truncated archive looks like from the other side, and it
                    // ends the list.
                    break;
                }
                if (body == null)
                {
                    // `ReadEntry` answers null at the end of the archive rather
                    // than throwing, and it answers it for every later call as
                    // well, so a loop that waits for an exception spins here.
                    break;
                }
                var member = new Dictionary<string, object>
                {
                    ["path"] = path,
                    ["kind"] = kind.ToString(),
                };
                if (path == ArchiveConstants.CONTROL_FILE_PATH)
                {
                    member["control"] = body == null ? null : StampTime(Encoding.UTF8.GetString(body));
                }
                members.Add(member);
            }
            reader.Close();
        }

        return new Dictionary<string, object>
        {
            ["name"] = name,
            ["args"] = args,
            ["thrown"] = thrown,
            ["console"] = console,
            ["written"] = file,
            ["exists"] = exists,
            ["members"] = members,
        };
    }

    // --------------------------------------------------------------- grammar

    /// <summary>
    /// One grammar line, run twice. The first run parses it with the
    /// <c>NDesk.Options</c> registrations <c>HandleSaveOarConsoleCommand</c>
    /// makes, copied verbatim from <c>ArchiverModule.cs</c> 280–288 into the
    /// method below, so what the pinned parse answers — the positional list, the
    /// dictionary the delegates fill, the console text and any exception — is
    /// recorded rather than derived. The second run is the handler itself, in a
    /// directory of its own, so what the command wrote is recorded. The file the
    /// command writes need not end in <c>.oar</c>: a grammar line can resolve the
    /// path to <c>--noassets</c> or <c>-q</c>, so the single file in the
    /// directory is the archive, whatever it is named.
    /// </summary>
    static Dictionary<string, object> Grammar(string name, string scratch, ArchiverModule archiver, string[] args)
    {
        Progress("grammar " + name);
        var options = new Dictionary<string, object>();
        var ops = new NDesk.Options.OptionSet();
        // The registrations below are ArchiverModule.cs 280–288 verbatim; a
        // drift from the handler is what `GrammarDrift` refuses the recording over.
        // legacy argument [obsolete]
        ops.Add("p|profile=", delegate(string v) { Console.WriteLine("\n WARNING: -profile option is obsolete and it will not work. Use -home instead.\n"); });
        // preferred
        ops.Add("h|home=", delegate(string v) { options["home"] = v; });

        ops.Add("noassets", delegate(string v) { options["noassets"] = v != null; });
        ops.Add("publish", v => options["wipe-owners"] = v != null);
        ops.Add("perm=", delegate(string v) { options["checkPermissions"] = v; });
        ops.Add("all", delegate(string v) { options["all"] = v != null; });

        var captured = new StringWriter();
        TextWriter previous = Console.Out;
        List<string> mainParams = null;
        string thrown = null;
        try
        {
            Console.SetOut(captured);
            mainParams = new List<string>(ops.Parse(args));
        }
        catch (Exception error)
        {
            thrown = error.GetType().FullName + ": " + error.Message;
        }
        finally
        {
            Console.SetOut(previous);
        }
        string parseConsole = captured.ToString();

        string dir = Path.Combine(scratch, name);
        Directory.CreateDirectory(dir);
        var capturedCommand = new StringWriter();
        TextWriter previousCommand = Console.Out;
        string commandThrown = null;
        Directory.SetCurrentDirectory(dir);
        try
        {
            Console.SetOut(capturedCommand);
            archiver.HandleSaveOarConsoleCommand("save oar", args);
        }
        catch (Exception error)
        {
            commandThrown = error.GetType().FullName + ": " + error.Message;
        }
        finally
        {
            Console.SetOut(previousCommand);
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        }
        string commandConsole = capturedCommand.ToString();
        string[] files = Directory.GetFiles(dir);
        string written = files.Length == 1 ? Path.GetFileName(files[0]) : null;
        bool exists = written != null;

        return new Dictionary<string, object>
        {
            ["name"] = name,
            ["args"] = args,
            ["parse"] = new Dictionary<string, object>
            {
                ["thrown"] = thrown,
                ["main_params"] = mainParams,
                ["console"] = parseConsole,
                ["options"] = options,
            },
            ["command"] = new Dictionary<string, object>
            {
                ["thrown"] = commandThrown,
                ["console"] = commandConsole,
                ["written"] = written,
                ["exists"] = exists,
            },
        };
    }

    /// <summary>
    /// Why one grammar case's two runs disagree, or <see langword="null"/> when
    /// they agree. The parse half stands in for the handler only while the two
    /// answer the same line the same way: the same exception, the same console
    /// text, and — when neither threw — the file the handler wrote at the path
    /// the positional list resolves to. `region.oar` is
    /// `DEFAULT_OAR_BACKUP_FILENAME` (ArchiverModule.cs 54), which is protected,
    /// so it is named here as the handler names it.
    /// </summary>
    static string GrammarDrift(Dictionary<string, object> record)
    {
        string name = (string)record["name"];
        var parse = (Dictionary<string, object>)record["parse"];
        var command = (Dictionary<string, object>)record["command"];
        string parseThrown = (string)parse["thrown"];
        string commandThrown = (string)command["thrown"];
        if (parseThrown == null && commandThrown == null)
        {
            var mainParams = (List<string>)parse["main_params"];
            string derived = mainParams.Count > 2 ? mainParams[2] : "region.oar";
            if (!(bool)command["exists"])
                return $"{name}: the parse resolved {derived} but the command wrote nothing";
            string written = (string)command["written"];
            if (written != derived)
                return $"{name}: the parse resolved {derived} but the command wrote {written}";
        }
        else if (parseThrown == null || commandThrown == null)
        {
            return $"{name}: the parse threw {parseThrown ?? "nothing"} and the command threw {commandThrown ?? "nothing"}";
        }
        else if (parseThrown != commandThrown)
        {
            return $"{name}: the parse threw {parseThrown} but the command threw {commandThrown}";
        }
        string parseConsole = (string)parse["console"];
        string commandConsole = (string)command["console"];
        if (parseConsole != commandConsole)
            return $"{name}: the parse wrote {parseConsole.Length} bytes of console text and the command wrote {commandConsole.Length}";
        return null;
    }

    /// <summary>
    /// One module through <c>SetupSceneModules</c>, answering what happened. A
    /// module the harness cannot register is recorded rather than thrown: the
    /// cases that do not need it still run, and the recording says which scene
    /// the writer found missing.
    /// </summary>
    static string RegisterModule(Scene scene, IConfigSource config, object module)
    {
        try
        {
            SceneHelpers.SetupSceneModules(scene, config, module);
            return "registered";
        }
        catch (Exception error)
        {
            return error.GetType().FullName + ": " + error.Message;
        }
    }

    /// <summary>
    /// One part through the pin's own test helper, added to the scene so
    /// <c>ArchiveOneRegion</c> reaches it. The helper names the part
    /// <c>&lt;prefix&gt;Part1</c> and gives it
    /// <c>00000000-0000-0000-0000-{tail:X12}</c> at the region origin, so the
    /// member path the writer produces is a function of the helper alone. A
    /// failure is recorded rather than thrown: the case list stays the same and
    /// the recording says what the pin did.
    /// </summary>
    static Dictionary<string, object> PlacePrim(Scene scene)
    {
        var record = new Dictionary<string, object>
        {
            ["helper"] = "SceneHelpers.AddSceneObject",
            ["parts"] = 1,
            ["owner"] = PrimOwner.ToString(),
            ["name_prefix"] = "Box",
            ["uuid_tail"] = "00000000000b",
            ["id"] = "00000000-0000-0000-0000-00000000000b",
            ["name"] = "BoxPart1",
            ["added"] = false,
            ["error"] = null,
        };
        try
        {
            SceneObjectGroup group = SceneHelpers.AddSceneObject(scene, 1, PrimOwner, "Box", 0xb);
            record["name"] = group.Name;
            record["id"] = group.UUID.ToString();
            record["position"] = new[]
            {
                (double)group.AbsolutePosition.X,
                (double)group.AbsolutePosition.Y,
                (double)group.AbsolutePosition.Z,
            };
            record["added"] = true;
        }
        catch (Exception error)
        {
            record["error"] = error.GetType().FullName + ": " + error.Message;
        }
        return record;
    }

    // ------------------------------------------------------- publish and home

    /// <summary>
    /// The <c>-home</c> value the recorded cases pass. The pin only concatenates
    /// it into the creator data, so it is a fixed URL and not a reachable one.
    /// </summary>
    const string HomeUrl = "https://grid.example/agent/";

    /// <summary>
    /// What the module is seeded with before the cases run: <c>home;First Last</c>
    /// with an empty home URL. <c>AddCreatorUser</c> splits the name on spaces and
    /// takes the empty URL for a local host, which marks the entry tried, so
    /// <c>GetUser</c> answers it from the cache and <c>GetUserName</c> returns
    /// <c>Resident One</c> without reaching an account service.
    /// </summary>
    const string SeedCreatorData = ";Resident One";

    /// <summary>
    /// The name the seed loads. It is what the recorded <c>home</c> documents
    /// carry, so a port that concatenated something else goes red.
    /// </summary>
    const string SeededName = "Resident One";

    /// <summary>
    /// A group id the placed part does not carry. It is set before the cases run
    /// so the recorded <c>plain</c> document holds a non-zero one for
    /// <c>--publish</c> to zero: the part as the pin's helper builds it has the
    /// zero group, and a recording whose <c>plain</c> case already holds the zero
    /// id cannot show that wipe at all.
    /// </summary>
    static readonly UUID PartGroup = new("99999999-9999-4999-8999-999999999999");

    /// <summary>
    /// A local id the placed part does not carry, and the only value in this
    /// recording that is not fixed by the harness. <c>Scene</c> seeds its local
    /// id allocator from <c>Random.Shared</c> (<c>Scene.cs</c> 870), so the id
    /// the pin's helper gives the part differs in every process and
    /// <c>SOPToXml2</c> 1667 writes it into the document: a recording that kept
    /// it could not be answered twice by the same program, which is what
    /// <c>cargo xtask oar-save verify</c> requires. It is set before the cases
    /// run and recorded beside them, the way the fixture's stamp replaces
    /// <c>DateTime.UtcNow</c> in the control files.
    /// </summary>
    const uint PartLocalId = 7331;

    /// <summary>
    /// The placed part's creation time, which the pin's helper sets from
    /// <c>DateTime.Now</c> (<c>SceneObjectPart.cs</c> 485 through <c>Rezzed</c>)
    /// and <c>SOPToXml2</c> 1712 writes as a Unix integer. It is the fixture's
    /// <see cref="Stamp"/> read as that integer, so the recording's one fixed
    /// instant is the same in the control files and in the object documents, and
    /// the two cannot drift apart.
    /// </summary>
    static readonly int PartCreationDate = int.Parse(Stamp);

    /// <summary>
    /// An id the module has never seen, asked about after the cases so the
    /// recording carries <c>GetUserName</c>'s miss answer beside the hit it
    /// carries for the seeded creator. Neither this nor <see cref="PartGroup"/>
    /// is one of the fixture's object ids: the two are used for member names in
    /// the <c>names</c> group, and an id that meant two things in one recording
    /// is an id a reader cannot follow.
    /// </summary>
    static readonly UUID UnseenCreator = new("88888888-8888-4888-8888-888888888888");

    /// <summary>
    /// The object XML the pinned serializer writes for one group under the two
    /// option dictionaries <c>save oar --publish</c> and <c>-home</c> fill.
    /// <c>ArchiveWriteRequest.Save</c> calls
    /// <c>serializer.SerializeGroupToXml2(sceneObject, m_options)</c> at 624, and
    /// <c>SOPToXml2</c> reads <c>wipe-owners</c> at 1718–1727 and <c>home</c> at
    /// 1652–1658.
    ///
    /// Each case records the dictionary, the part's own creator data and its four
    /// owner ids, the name <c>IUserManagement.GetUserName</c> answered for its
    /// creator, the local id and the whole document. The group is the one
    /// <c>ArchiveOneRegion</c> reaches, taken from the scene's entities, and the
    /// module is the one the scene holds, which is the one <c>SOPToXml2</c>
    /// resolves through <c>sop.ParentGroup.Scene</c>.
    ///
    /// The block also records which group that was — its root UUID and its part
    /// count, as <c>root_id</c> and <c>part_count</c> — because the caller takes
    /// the first <c>SceneObjectGroup</c> out of <c>GetEntities()</c> and nothing
    /// else in the block names it. <c>PlacePrim</c> records the id of the group
    /// it placed, so the two together say whether the four documents are about
    /// the prim the fixture says it placed; without them a scene that yielded
    /// another group first would still match every case.
    ///
    /// The prim has no task inventory, so <c>WriteTaskInventory</c>'s own reads of
    /// the same two dictionaries (1907–1914, 1920, 1928, 1934 and 1944) are not
    /// recorded here. Adding an item would mean building a <c>TaskInventoryItem</c>
    /// and changing the group the layout cases above already ran over.
    /// </summary>
    static Dictionary<string, object> Serialise(SceneObjectGroup prim, IUserManagement users)
    {
        var block = new Dictionary<string, object>
        {
            ["home"] = HomeUrl,
            ["seed"] = SeedCreatorData,
            ["seeded_name"] = SeededName,
            ["group_id"] = PartGroup.ToString(),
            ["local_id"] = PartLocalId,
            ["creation_date"] = PartCreationDate,
            ["unseen_id"] = UnseenCreator.ToString(),
            ["setup_error"] = null,
            ["unseen_name"] = null,
            ["unseen_error"] = null,
        };
        var cases = new List<Dictionary<string, object>>();
        block["cases"] = cases;
        if (prim == null)
        {
            cases.Add(new Dictionary<string, object> { ["name"] = "no-scene-object-group" });
            return block;
        }
        // Which group this block is about, recorded before any case runs so the
        // comparison can be tied to the prim `PlacePrim` placed. `SceneObjectGroup`
        // exposes its root part's id as `UUID` and its parts as `Parts`.
        block["root_id"] = prim.UUID.ToString();
        block["part_count"] = prim.Parts.Length;
        // Both pieces of harness data go in before any case runs, and before any
        // GetUserName call: AddCreatorUser returns early for an id the cache
        // already holds, and the first miss answers UnknownUMM2 and puts an
        // unknown entry there, so a seed loaded after one cannot take.
        try
        {
            SceneObjectPart part = prim.Parts.Length > 0 ? prim.Parts[0] : null;
            if (part != null)
            {
                part.GroupID = PartGroup;
                part.LocalId = PartLocalId;
                part.CreationDate = PartCreationDate;
                users.AddCreatorUser(part.CreatorID, SeedCreatorData);
            }
        }
        catch (Exception error)
        {
            block["setup_error"] = error.GetType().FullName + ": " + error.Message;
        }

        var plain = new Dictionary<string, object>();
        var publish = new Dictionary<string, object> { ["wipe-owners"] = true };
        var home = new Dictionary<string, object> { ["home"] = HomeUrl };
        var both = new Dictionary<string, object> { ["wipe-owners"] = true, ["home"] = HomeUrl };
        cases.Add(SerialiseCase(prim, users, "plain", plain));
        cases.Add(SerialiseCase(prim, users, "publish", publish));
        cases.Add(SerialiseCase(prim, users, "home", home));
        cases.Add(SerialiseCase(prim, users, "publish-and-home", both));

        try
        {
            block["unseen_name"] = users.GetUserName(UnseenCreator);
        }
        catch (Exception error)
        {
            block["unseen_error"] = error.GetType().FullName + ": " + error.Message;
        }
        return block;
    }

    /// <summary>
    /// One group under one option dictionary. Every step records its own failure
    /// rather than throwing: the case list stays the same and the recording says
    /// what the pin did, which is how a harness that cannot answer the creator
    /// name is told apart from one that can.
    /// </summary>
    static Dictionary<string, object> SerialiseCase(
        SceneObjectGroup prim,
        IUserManagement users,
        string name,
        Dictionary<string, object> options)
    {
        SceneObjectPart part = prim.Parts.Length > 0 ? prim.Parts[0] : null;
        var record = new Dictionary<string, object>
        {
            ["name"] = name,
            ["options"] = options,
            ["creator_id"] = part == null ? null : part.CreatorID.ToString(),
            ["creator_data"] = part == null ? null : part.CreatorData,
            ["group_id"] = part == null ? null : part.GroupID.ToString(),
            ["owner_id"] = part == null ? null : part.OwnerID.ToString(),
            ["last_owner_id"] = part == null ? null : part.LastOwnerID.ToString(),
            ["rezzer_id"] = part == null ? null : part.RezzerID.ToString(),
            // `SOPToXml2` 1672 writes the part's own handle, which for a part in
            // a scene is the scene's. Ferroan's writer takes it as a parameter, so
            // the recorded value is what a comparison has to pass.
            ["region_handle"] = part == null ? 0L : (long)part.RegionHandle,
            ["inventory_items"] = part == null ? 0 : part.TaskInventory.Count,
            ["user_name"] = null,
            ["name_error"] = null,
            ["thrown"] = null,
            ["xml"] = null,
        };
        try
        {
            record["user_name"] =
                users == null || part == null ? null : users.GetUserName(part.CreatorID);
        }
        catch (Exception error)
        {
            record["name_error"] = error.GetType().FullName + ": " + error.Message;
        }
        try
        {
            record["xml"] = new SerialiserModule().SerializeGroupToXml2(prim, options);
        }
        catch (Exception error)
        {
            record["thrown"] = error.GetType().FullName + ": " + error.Message;
        }
        return record;
    }    // --------------------------------------------------------------- controls

    /// <summary>
    /// One <c>CreateControlFile</c> call over the scenes named, with the
    /// <c>datetime</c> element stamped.
    /// </summary>
    static Dictionary<string, object> Control(string name, bool multi, bool saveAssets, Scene[] scenes)
    {
        var group = new ArchiveScenesGroup();
        foreach (Scene scene in scenes)
            group.AddScene(scene);
        group.CalcSceneLocations();
        Scene root = scenes.Length > 0 ? scenes[0] : Placed(WestId, "Root", 0, 0, 256);
        var request = new ArchiveWriteRequest(root, new MemoryStream(), Guid.Empty);
        request.MultiRegionFormat = multi;
        request.SaveAssets = saveAssets;

        var placed = new List<Dictionary<string, object>>();
        foreach (Scene scene in scenes)
        {
            placed.Add(new Dictionary<string, object>
            {
                ["id"] = scene.RegionInfo.RegionID.ToString(),
                ["name"] = scene.RegionInfo.RegionName,
                ["loc_x"] = (int)scene.RegionInfo.RegionLocX,
                ["loc_y"] = (int)scene.RegionInfo.RegionLocY,
                ["size_x"] = (int)scene.RegionInfo.RegionSizeX,
                ["size_y"] = (int)scene.RegionInfo.RegionSizeY,
                ["dir"] = group.Regions.Count == 0 ? null : group.GetRegionDir(scene.RegionInfo.RegionID),
            });
        }

        return new Dictionary<string, object>
        {
            ["name"] = name,
            ["multi_region"] = multi,
            ["save_assets"] = saveAssets,
            ["scenes"] = placed,
            ["control"] = StampTime(request.CreateControlFile(group)),
        };
    }

    /// <summary>
    /// The one field of a control file that is not a function of its input:
    /// <c>CreateControlFile</c> writes <c>DateTime.UtcNow</c> into
    /// <c>datetime</c>, so every recording carries the fixed stamp instead.
    /// </summary>
    static string StampTime(string xml)
    {
        return Regex.Replace(xml, "<datetime>\\d+</datetime>", "<datetime>" + Stamp + "</datetime>");
    }

    static Scene Placed(UUID id, string name, uint x, uint y, uint size)
    {
        var info = new RegionInfo
        {
            RegionID = id,
            RegionName = name,
            RegionLocX = x,
            RegionLocY = y,
            RegionSizeX = size,
            RegionSizeY = size,
        };
        return new Scene(info);
    }

    // ------------------------------------------------------------------ names

    /// <summary>
    /// The member names the pinned <c>ArchiveConstants</c> builds. The positions
    /// cover the tie <c>MathF.Round</c> resolves to even, a negative zero, a
    /// coordinate past 999 and one the three-digit field does not hold; the
    /// names cover a double space, a character past ASCII and the empty name.
    /// </summary>
    static List<Dictionary<string, object>> NameCases()
    {
        var records = new List<Dictionary<string, object>>();
        (string Name, Vector3 Position)[] objects =
        {
            ("Box", new Vector3(128f, 64.5f, 0f)),
            ("Two  Spaces", new Vector3(-5f, 0f, 1000f)),
            ("Tie", new Vector3(0.5f, 1.5f, 2.5f)),
            ("Negative zero", new Vector3(-0.5f, -1.5f, 0f)),
            ("Wide", new Vector3(12345f, 0f, 0f)),
            ("é", new Vector3(0f, 0f, 0f)),
            ("", new Vector3(0f, 0f, 0f)),
        };
        for (int i = 0; i < objects.Length; i++)
        {
            (string name, Vector3 position) = objects[i];
            UUID id = i % 2 == 0 ? ObjectA : ObjectB;
            records.Add(new Dictionary<string, object>
            {
                ["kind"] = "object",
                ["object_name"] = name,
                ["id"] = id.ToString(),
                ["position"] = new[] { (double)position.X, (double)position.Y, (double)position.Z },
                ["filename"] = ArchiveConstants.CreateOarObjectFilename(name, id, position),
                ["path"] = ArchiveConstants.CreateOarObjectPath(name, id, position),
            });
        }
        foreach (UUID parcel in new[] { ParcelA, ParcelB })
        {
            records.Add(new Dictionary<string, object>
            {
                ["kind"] = "landdata",
                ["id"] = parcel.ToString(),
                ["path"] = ArchiveConstants.CreateOarLandDataPath(new LandData { GlobalID = parcel }),
            });
        }
        return records;
    }
}