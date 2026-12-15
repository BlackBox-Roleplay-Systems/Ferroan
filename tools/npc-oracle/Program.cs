// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// NPC oracle for Q627 (P5.40): which `[NPC]` section enables the module, the
// four option flags and the creation cap.
//
// Compiles the pinned NPCModule.cs and INPCModule.cs (NpcOracle.csproj) against
// the world doubles in Stubs.cs and runs the real `Initialise` over every
// variant, then reads `Enabled` and `NPCOptionFlags` off the module and the
// private `m_MaxNumberNPCperScene` field by reflection — the field the cap test
// at NPCModule.cs 162-166 reads. It records what the module resolved, or the
// exception `Initialise` threw, for each variant. The cap-gate variants then run
// the pinned `CreateNPC` and record whether the cap test at 162-166 refused it,
// which is what makes the row's "a configured 0 is unlimited, and so is a
// negative value" evidence rather than a reading of five lines.
//
// Q628 (P5.41) adds the second fixture, create.txt: the pinned
// `CreateNPC` (151-244), `SetNPCAppearance` (121-149) and `DeleteNPC`
// (417-449) run whole over the Q628 doubles in Stubs.cs, and each scenario
// records what the module decided and what the doubled world was left with —
// the seat and its identity, owner, group title and appearance, the circuit,
// the arrival's two `CompleteMovement` facts, the attachments and factory calls
// in order, the collision refusal and the delete's cleanup. Every recorded
// value is deterministic or relational: the drawn agent ids, circuit codes and
// born instants are inputs the scenarios do not control, so the fixture
// records that they are nonzero, distinct or matching, never their values.
//
// Q629 (P5.42) adds the third fixture, move-sit-stand.txt: the pinned
// `MoveToTarget` (246-266), `Sit` (329-340) and `Stand` (364-375) run over
// the same doubles, and each scenario records the module's answer, the move's
// refusal on a seated or ground-sitting presence, and the arguments handed
// the presence — the position and the three flags each on its own line, the
// sit's own-record avatar, agent id, part id and zero offset. `ScenePresence.cs`
// is not compiled here (D193, D13): the sit the presence would perform, the
// packets it would send and the pose it would compute are the scene tests'
// and the cited lines', not this fixture's.
//
// Q630 (P5.43) adds the fifth fixture, say.txt: the pinned `Say` (294-312),
// `Shout` (314-327) and `Whisper` (348-362) run over the same doubles, and each
// scenario records the module's answer and the call it handed the avatar — the
// channel, the text and its byte length, and the type the avatar's method names
// (`NPCAvatar.cs` 143-156). The three methods read `m_avatars` alone and never
// the scene, so `say-record-without-presence` answers true where Q629's
// `move-record-without-presence` answers false. `NPCAvatar.cs` is not compiled
// here either: the trim (260), the empty channel-0 drop (261-262) and the
// null-handler return (257-258) are cited lines, and the reflection scenario
// records that neither compiled pin type has a broadcast route.
//
// It writes fixtures/npc/. Ordinary `cargo xtask check` does not run it.
// See README.md.

using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using Nini.Ini;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.NPC;
using OpenSim.Services.Interfaces;

static class NpcOracle
{
    const string ConfigFile = "config.txt";
    const string DigestFile = "digest.txt";
    const string CreateFile = "create.txt";
    const string CreateDigestFile = "create-digest.txt";
    const string MoveSitStandFile = "move-sit-stand.txt";
    const string MoveSitStandDigestFile = "move-sit-stand-digest.txt";
    const string SessionFile = "session.txt";
    const string SessionDigestFile = "session-digest.txt";
    const string SayFile = "say.txt";
    const string SayDigestFile = "say-digest.txt";

    static int Main(string[] args)
    {
        if (args.Length != 4 || (args[0] != "generate" && args[0] != "verify")
            || args[2] != "--revision")
        {
            Console.Error.WriteLine("usage: NpcOracle generate|verify <directory> --revision <40 hex>");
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
            Console.Error.WriteLine(exception.Message);
            return 1;
        }
        return 0;
    }

    static void Generate(string directory, string revision)
    {
        string config = Render(revision);
        string create = RenderCreate(revision);
        string moveSitStand = RenderMoveSitStand(revision);
        string session = RenderSession(revision);
        string say = RenderSay(revision);
        string scratch = directory + ".partial";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        WriteAll(scratch, config, create, moveSitStand, session, say);
        Publish(scratch, directory);
        Directory.Delete(scratch, true);
        Console.WriteLine(
            "generate: " + Variants().Count + " NPC configuration variants, "
            + CreateScenarios().Count + " create and delete scenarios, "
            + MoveSitStandScenarios().Count + " move, sit and stand scenarios, "
            + SessionScenarios().Count + " bot session scenarios, "
            + SayScenarios().Count + " say, shout and whisper scenarios");
    }

    static void Verify(string directory, string revision)
    {
        Compare(directory, ConfigFile, DigestFile, ReadAll(directory), Render(revision));
        Compare(directory, CreateFile, CreateDigestFile, ReadCreate(directory), RenderCreate(revision));
        Compare(
            directory,
            MoveSitStandFile,
            MoveSitStandDigestFile,
            ReadMoveSitStand(directory),
            RenderMoveSitStand(revision));
        Compare(directory, SessionFile, SessionDigestFile, ReadSession(directory), RenderSession(revision));
        Compare(directory, SayFile, SayDigestFile, ReadSay(directory), RenderSay(revision));
        Console.WriteLine(
            "verify: " + Variants().Count + " NPC configuration variants, "
            + CreateScenarios().Count + " create and delete scenarios, "
            + MoveSitStandScenarios().Count + " move, sit and stand scenarios, "
            + SessionScenarios().Count + " bot session scenarios and "
            + SayScenarios().Count + " say, shout and whisper scenarios match the pin");
    }

    /// <summary>
    /// One fixture file against what this run recorded: the committed bytes,
    /// then the digest, naming the first differing line so a drift is findable.
    /// </summary>
    static void Compare(string directory, string file, string digestFile, string expected, string actual)
    {
        if (expected != actual)
        {
            string[] left = expected.Split('\n');
            string[] right = actual.Split('\n');
            for (int index = 0; index < Math.Min(left.Length, right.Length); index++)
            {
                if (left[index] != right[index])
                {
                    throw new InvalidOperationException(
                        $"{file} line {index + 1} differs\ncommitted: {left[index]}\nrecorded:  {right[index]}");
                }
            }
            throw new InvalidOperationException($"{file} length differs");
        }
        string digest = File.ReadAllText(Path.Combine(directory, digestFile));
        if (digest != Sha256Line(actual))
            throw new InvalidOperationException($"{digestFile} does not match {file}");
    }

    static void WriteAll(
        string directory,
        string config,
        string create,
        string moveSitStand,
        string session,
        string say)
    {
        File.WriteAllText(Path.Combine(directory, ConfigFile), config);
        File.WriteAllText(Path.Combine(directory, DigestFile), Sha256Line(config));
        File.WriteAllText(Path.Combine(directory, CreateFile), create);
        File.WriteAllText(Path.Combine(directory, CreateDigestFile), Sha256Line(create));
        File.WriteAllText(Path.Combine(directory, MoveSitStandFile), moveSitStand);
        File.WriteAllText(Path.Combine(directory, MoveSitStandDigestFile), Sha256Line(moveSitStand));
        File.WriteAllText(Path.Combine(directory, SessionFile), session);
        File.WriteAllText(Path.Combine(directory, SessionDigestFile), Sha256Line(session));
        File.WriteAllText(Path.Combine(directory, SayFile), say);
        File.WriteAllText(Path.Combine(directory, SayDigestFile), Sha256Line(say));
    }

    static string Sha256Line(string text)
    {
        byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes(text));
        return Convert.ToHexString(hash).ToLowerInvariant() + "\n";
    }

    static string ReadAll(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, ConfigFile));
    }

    static string ReadCreate(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, CreateFile));
    }

    static string ReadMoveSitStand(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, MoveSitStandFile));
    }

    static string ReadSession(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, SessionFile));
    }

    static string ReadSay(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, SayFile));
    }

    static void Publish(string scratch, string directory)
    {
        Directory.CreateDirectory(directory);
        foreach (
            string name in new[]
            {
                ConfigFile,
                DigestFile,
                CreateFile,
                CreateDigestFile,
                MoveSitStandFile,
                MoveSitStandDigestFile,
                SessionFile,
                SessionDigestFile,
                SayFile,
                SayDigestFile,
            }
        )
        {
            string from = Path.Combine(scratch, name);
            string to = Path.Combine(directory, name);
            if (File.Exists(to))
                File.Delete(to);
            File.Copy(from, to);
        }
    }

    /// <summary>
    /// The fixture text: the stack, the sender path, the shipped master run,
    /// and one block per variant.
    /// </summary>
    static string Render(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // No runtime line: the verdicts are Nini's and the module's, neither of
        // which reads a runtime table, so the fixture stays byte-identical
        // across .NET 10 patches as the ossl-gate fixture does. The README
        // names the runtime this run recorded.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("sender NPCModule.Initialise NPCModule.NPCOptionFlags NPCModule.Enabled\n");
        text.Append("shipped-section RegionServerDefaults.ini [NPC], every key commented (2829-2850)\n");

        foreach (Variant variant in Variants())
        {
            text.Append("variant ").Append(variant.Id).Append('\n');
            text.Append("section ").Append(Escape(variant.Section)).Append('\n');
            if (variant.CreateCount is int count)
                text.Append("create_count ").Append(count).Append('\n');
            AppendOutcome(text, Run(variant.Section, variant.CreateCount));
        }

        // The stock region: the real shipped master ini, parsed as the region
        // loader merges it, run through the same Initialise; and the `[NPC]`
        // section extracted from that same file, so the Rust resolver runs on
        // the pin's own bytes and not on a transcription.
        string shipped = ShippedMaster();
        if (shipped == null)
            throw new InvalidOperationException("the pin's RegionServerDefaults.ini is not embedded");
        text.Append("variant shipped-section\n");
        text.Append("section ").Append(Escape(ExtractSection(shipped, "NPC"))).Append('\n');
        AppendOutcome(text, Run(ExtractSection(shipped, "NPC"), null));
        text.Append("variant shipped-master\n");
        text.Append("section <the pin's RegionServerDefaults.ini, embedded>\n");
        AppendOutcome(text, Run(shipped, null));
        return text.ToString();
    }

    /// <summary>
    /// The Q628 fixture text: the stack, the doubled world, the sender, and one
    /// block per scenario. Every block records what the pinned module decided
    /// and what the doubled world was left with; the drawn ids, circuit codes
    /// and born instants are recorded as relations (nonzero, distinct,
    /// matching, below the bound), never as values, so the bytes are stable.
    /// </summary>
    static string RenderCreate(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // The scenarios initialise the module through Nini like config.txt's,
        // so the stack line names it too.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog\n");
        text.Append("sender NPCModule.CreateNPC NPCModule.SetNPCAppearance NPCModule.DeleteNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in CreateScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>
    /// The Q629 fixture text: the stack, the doubled world, the sender, and one
    /// block per scenario. Each block records what the pinned module decided
    /// and the arguments it handed the doubled presence — the move's position
    /// and its three flags each on its own line, so a swapped pair cannot
    /// match, and the sit's avatar, agent id, part id and zero offset. The
    /// drawn ids are recorded as relations, never as values, so the bytes are
    /// stable. `ScenePresence.cs` is not compiled here (D193, D13): the sit
    /// the presence would perform, the packets it would send and the pose it
    /// would compute are the scene tests' and the cited lines', not this
    /// fixture's.
    /// </summary>
    static string RenderMoveSitStand(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // The scenarios initialise the module through Nini like the other two
        // fixtures, so the stack line names it too.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance\n");
        text.Append("sender NPCModule.MoveToTarget NPCModule.Sit NPCModule.Stand\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in MoveSitStandScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>
    /// The Q630 fixture's text: the stack, the sender path, and one block per
    /// scenario. The sender line names the three module methods that run, and
    /// `NPCAvatar.cs` is not among the compiled sources — the double stands in
    /// for it — so what each block records is the pinned `NPCModule.cs`
    /// 294-362 deciding and the call it handed the avatar. The avatar's own
    /// trim (260), its empty channel-0 drop (261-262) and its null-handler
    /// return (257-258) are cited lines, not recordings, and
    /// docs/found/Q630.md names them as such.
    /// </summary>
    static string RenderSay(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // The scenarios initialise the module through Nini like the other three
        // fixtures, so the stack line names it too.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance\n");
        text.Append("sender NPCModule.Say NPCModule.Shout NPCModule.Whisper\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in SayScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>Whether the compiled pin type declares a method of that name.
    /// Q630 reads it to record that neither `NPCModule` nor `INPCModule` has a
    /// `Broadcast` route, so the row's broadcast is the avatar's own method
    /// (`NPCAvatar.cs` 158-161) and not a module call.</summary>
    static bool DeclaresBroadcast(Type type) =>
        type.GetMethods(BindingFlags.Public | BindingFlags.Instance).Any(method => method.Name == "Broadcast");

    /// <summary>A doubled scene with the shipped module and one created NPC:
    /// the world the say, shout and whisper scenarios drive. The same create
    /// `MoveSitScene` runs, under the names the chat scenarios read back, and
    /// the avatar is the module's own record for the id (`GetNPC`, 406-415),
    /// which is what the three chat methods look up.</summary>
    static (NPCModule Module, Scene Scene, UUID AgentId, NPCAvatar Avatar) SayScene()
    {
        var scene = new Scene();
        var module = ShippedModule();
        var agentId = UUID.Random();
        module.CreateNPC(
            "Speaker",
            "Npc",
            ScenarioPosition,
            agentId,
            UUID.Random(),
            "- NPC -",
            UUID.Random(),
            true,
            scene,
            new AvatarAppearance());
        return (module, scene, agentId, SayAvatar(module, scene, agentId, "SayScene"));
    }

    /// <summary>The module's record for one id, or a named failure. The check
    /// names the scenario the way `Compare` names a differing line, so a pin
    /// change that stops the create storing a record fails as a named line
    /// rather than a null dereference carrying no fixture line and no digest.</summary>
    static NPCAvatar SayAvatar(NPCModule module, Scene scene, UUID agentId, string scenario)
    {
        if (module.GetNPC(agentId, scene) is not NPCAvatar avatar)
        {
            throw new InvalidOperationException(
                $"{scenario}: the module holds no NPC record for {agentId}; "
                + "the pinned create did not store one");
        }
        return avatar;
    }

    /// <summary>
    /// The Q630 scenarios. Each runs the pinned module's real `Say`, `Shout`
    /// and `Whisper` over the doubled world and records the answer and the call
    /// the module handed the avatar: the channel and the text it passed, and
    /// the type the avatar's method names (`NPCAvatar.cs` 143-156).
    ///
    /// The three methods read `m_avatars` alone (303, 318, 353) and never the
    /// scene — there is no `TryGetScenePresence` at 294-362, unlike the move
    /// (251, 254), the sit (333-336) and the stand (366-371) — so
    /// `say-record-without-presence` answers true where Q629's
    /// `move-record-without-presence` answers false. That asymmetry is the
    /// strongest single verdict this fixture carries: a port that copied the
    /// presence test into the chat fails it, and a port that dropped the
    /// dictionary test fails `say-unknown`.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> SayScenarios() => new()
    {
        // The three-argument overload (294-297) delegates to the four-argument
        // one with channel 0 (296), so the recorded channel is the proof the
        // delegation ran.
        ("say-default-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello");
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("say-chosen-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello", 5);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // The channel is passed through whatever it is: the pin does not test
        // it before the call (305), and only `SendOnChatFromClient`'s drop at
        // 261-262 reads it.
        ("say-negative-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello", -3);
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("say-max-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello", int.MaxValue);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // The module trims nothing: the text reaches the avatar exactly as the
        // caller passed it (305), and the trim is `NPCAvatar.cs` 260. The byte
        // length beside the text is what proves the two padding spaces
        // survived, the fixture's framing keeping a value's leading and
        // trailing spaces but a reader trusting its own parser less.
        ("say-text-verbatim", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "  padded  ");
            AppendSayVerdicts(run, returned, avatar);
        }),

        // An empty text still reaches the avatar and still answers true: the
        // drop at 261-262 is the avatar's, and it tests the channel first, so
        // this channel-0 case is the one the pin drops.
        ("say-empty-text", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "");
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("say-empty-text-nonzero-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "", 4);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // The dictionary test alone (303): an id nothing holds answers false
        // and calls nothing.
        ("say-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Say(UUID.Random(), scene, "hello");
            AppendSayVerdicts(run, returned, null);
        }),

        // A viewer's presence is not an NPC record: `StandinViewer` seats one
        // through `AddNewAgent`, and `m_avatars` holds nothing for it (303).
        ("say-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            NPCAvatar viewer = StandinViewer(scene, viewerId, out _);
            bool returned = module.Say(viewerId, scene, "hello");
            AppendSayVerdicts(run, returned, viewer);
        }),

        // The asymmetry: the record survives, the presence is gone. The module
        // answers true (307) and calls the avatar (305), which at the pin then
        // throws on `Position`'s entity read (NPCAvatar.cs 242-246) — a fact
        // this fixture cannot record, because NPCAvatar.cs is not compiled.
        ("say-record-without-presence", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            scene.Presences.Remove(agentId);
            bool returned = module.Say(agentId, scene, "hello");
            AppendSayVerdicts(run, returned, avatar);
        }),

        // `DeleteNPC` (417-449) drops the record, so the dictionary test
        // refuses afterwards. The delete logs the removal (440-441), so it runs
        // under a probe like the create fixture's does.
        ("say-after-delete", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool deleted = false;
            Probe(() => deleted = module.DeleteNPC(agentId, scene));
            bool returned = module.Say(agentId, scene, "hello");
            run.Flag("deleted", deleted);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // Two records, two calls, each to its own avatar: a port that spoke to
        // the wrong record, or to both, fails the per-avatar counts.
        ("say-two-npcs", run =>
        {
            var (module, scene, first, firstAvatar) = SayScene();
            var second = UUID.Random();
            module.CreateNPC(
                "Second", "Npc", ScenarioPosition, second, UUID.Random(),
                "- NPC -", UUID.Random(), true, scene, new AvatarAppearance());
            bool firstReturned = module.Say(first, scene, "one");
            bool secondReturned = module.Say(second, scene, "two");
            run.Flag("ids_differ", first != second);
            AppendSayCalls(run, "first", firstReturned, firstAvatar);
            AppendSayCalls(run, "second", secondReturned, SayAvatar(module, scene, second, "say-two-npcs"));
        }),

        ("shout-chosen-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Shout(agentId, scene, "hello", 7);
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("shout-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Shout(UUID.Random(), scene, "hello", 7);
            AppendSayVerdicts(run, returned, null);
        }),

        ("whisper-chosen-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Whisper(agentId, scene, "hello", 3);
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("whisper-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Whisper(UUID.Random(), scene, "hello", 3);
            AppendSayVerdicts(run, returned, null);
        }),

        // The three types are distinct on one record and one channel, in one
        // order: a port that swapped `Shout` and `Whisper`, or that routed all
        // three through `Say`, records a different kind here.
        ("shout-whisper-say-distinct", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool shouted = module.Shout(agentId, scene, "loud", 7);
            bool whispered = module.Whisper(agentId, scene, "quiet", 7);
            bool said = module.Say(agentId, scene, "plain", 7);
            run.Flag("shouted", shouted);
            run.Flag("whispered", whispered);
            run.Flag("said", said);
            AppendSayCalls(run, "call", null, avatar);
        }),

        // Neither compiled pin type has a broadcast route: `INPCModule`
        // declares the two `Say` overloads, `Shout`, `Whisper`, `Touch` and the
        // rest, and `NPCModule` implements only those. The row's broadcast is
        // `NPCAvatar.Broadcast` (158-161), reachable only through the avatar.
        ("broadcast-no-module-route", run =>
        {
            run.Flag("module_has_broadcast", DeclaresBroadcast(typeof(NPCModule)));
            run.Flag("interface_has_broadcast", DeclaresBroadcast(typeof(INPCModule)));
        }),
    };

    /// <summary>
    /// The verdicts one chat scenario records: the module's answer, then the
    /// calls under <c>call</c>.
    /// </summary>
    static void AppendSayVerdicts(CreateRun run, bool returned, NPCAvatar avatar)
        => AppendSayCalls(run, "call", returned, avatar);

    /// <summary>
    /// The module's answer and every call it handed one avatar, each on its own
    /// line: the channel, the type the avatar's method names, the text and the
    /// text's UTF-8 byte length. The type is the double's, mirroring the one
    /// line each `NPCAvatar` method forwards with (143-156); what the pin
    /// decided is which of the three methods ran. A null <paramref name="returned"/>
    /// records no answer line, for a scenario that already flagged each call's.
    /// </summary>
    static void AppendSayCalls(
        CreateRun run,
        string prefix,
        bool? returned,
        NPCAvatar avatar)
    {
        if (returned.HasValue)
            run.Flag($"{prefix}_returned", returned.Value);
        List<NpcChatCall> chats = avatar?.Chats ?? new List<NpcChatCall>();
        run.Num($"{prefix}_calls", chats.Count);
        for (int index = 0; index < chats.Count; index++)
        {
            NpcChatCall call = chats[index];
            run.Num($"{prefix}{index}_channel", call.Channel);
            run.Set($"{prefix}{index}_kind", call.Kind.ToString());
            run.Set($"{prefix}{index}_text", Escape(call.Text));
            run.Num($"{prefix}{index}_text_bytes", Encoding.UTF8.GetByteCount(call.Text));
        }
    }

    /// <summary>One scenario's recorded verdicts, one `key value` line each.</summary>
    sealed class CreateRun
    {
        public List<string> Lines { get; } = new();

        public void Set(string key, string value) => Lines.Add(key + " " + value);

        public void Flag(string key, bool value) => Lines.Add(key + (value ? " true" : " false"));

        public void Num(string key, int value) => Lines.Add(key + " " + value);
    }

    static readonly Vector3 ScenarioPosition = new(128, 128, 25);

    /// <summary>The module as the shipped region registers it: the bare
    /// `[NPC]` section, enabled at the field-initial cap of 40 (Q627's
    /// `bare` variant).</summary>
    static NPCModule ShippedModule()
    {
        var module = new NPCModule();
        module.Initialise(new IniConfigSource(new StringReader("[NPC]\n")));
        return module;
    }

    /// <summary>A doubled scene with the avatar factory registered — which
    /// `SetNPCAppearance` (145-146) dereferences without a null check — and,
    /// when asked, a recording attachments module (`scene.AttachmentsModule`,
    /// read directly at 132 and 142).</summary>
    static Scene ScenarioScene(CallLog log, bool attachments)
    {
        var scene = new Scene();
        if (attachments)
            scene.AttachmentsModule = new RecordingAttachmentsModule(log);
        scene.RegisterModuleInterface<IAvatarFactoryModule>(new RecordingAvatarFactoryModule(log));
        return scene;
    }

    /// <summary>Runs one probe with the logger capturing, and returns a
    /// snapshot of the module's lines: the next probe clears the shared list,
    /// and a scenario that probes twice reads the first probe's lines after
    /// the second ran.</summary>
    static IReadOnlyList<string> Probe(Action action)
    {
        LoggerProvider.Clear();
        LoggerProvider.Capture = true;
        try
        {
            action();
        }
        finally
        {
            LoggerProvider.Capture = false;
        }
        return LoggerProvider.Messages().ToArray();
    }

    static NPCAvatar StandinViewer(Scene scene, UUID agentId, out AvatarAppearance appearance)
    {
        // A viewer stand-in: the circuit a login registers and the User-type
        // presence `AddNewAgent` (3382-3479) seats from it.
        var client = new NPCAvatar("Viewer", "Standin", agentId, ScenarioPosition, UUID.Random(), false, scene);
        client.CircuitCode = (uint)Random.Shared.Next(0, int.MaxValue);
        appearance = new AvatarAppearance();
        scene.AuthenticateHandler.AddNewCircuit(new AgentCircuitData
        {
            circuitcode = client.CircuitCode,
            AgentID = agentId,
            firstname = "Viewer",
            lastname = "Standin",
            ServiceURLs = new Dictionary<string, object>(),
            Appearance = appearance,
        });
        scene.AddNewAgent(client, PresenceType.User);
        return client;
    }

    /// <summary>
    /// The Q628 scenarios. Each runs the pinned module's real create,
    /// appearance-change and delete over the doubled world and records what it
    /// decided; the ids, circuit codes and born instants are drawn per run, so
    /// every recorded value is deterministic or relational.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> CreateScenarios() => new()
    {
        // The chosen-id create (158-244): the id comes back, the seat holds
        // the owner, the sense flag, the born instant and the active group,
        // the group title is stored after the arrival, the appearance is the
        // copy `AddNewAgent`'s circuit data carries (204-212, Scene.cs 3436),
        // and the arrival ran with `ground` false (234).
        ("create-chosen", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var owner = UUID.Random();
            var groupId = UUID.Random();
            var input = new AvatarAppearance();
            UUID returned = UUID.Zero;
            Probe(() => returned = module.CreateNPC(
                "Probe", "Npc", ScenarioPosition, agentId, owner, "- NPC -", groupId, true,
                scene, input));
            AppendCreateVerdicts(run, scene, log, agentId, returned, owner, groupId, input, chosen: true);
        }),

        // The zero-id overload (151-156): the module draws the id (NPCAvatar.cs
        // 80) and the delegation's empty title and zero group are what the seat
        // stores.
        ("create-random", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var owner = UUID.Random();
            var input = new AvatarAppearance();
            UUID returned = UUID.Zero;
            Probe(() => returned = module.CreateNPC(
                "Probe", "Npc", ScenarioPosition, owner, true, scene, input));
            AppendCreateVerdicts(run, scene, log, returned, returned, owner, UUID.Zero, input, chosen: false);
        }),

        // Two chosen creates: both ids come back, both seat, two circuits.
        ("create-two-chosen", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var first = UUID.Random();
            var second = UUID.Random();
            UUID returnedFirst = UUID.Zero;
            UUID returnedSecond = UUID.Zero;
            Probe(() =>
            {
                returnedFirst = module.CreateNPC(
                    "First", "Npc", ScenarioPosition, first, UUID.Random(), "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
                returnedSecond = module.CreateNPC(
                    "Second", "Npc", ScenarioPosition, second, UUID.Random(), "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
            });
            run.Flag("first_returned", returnedFirst == first);
            run.Flag("second_returned", returnedSecond == second);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("both_seated",
                scene.GetScenePresence(first) != null && scene.GetScenePresence(second) != null);
            run.Flag("both_npc_roots",
                scene.GetScenePresence(first)?.IsNPC == true
                && !scene.GetScenePresence(first).IsChildAgent
                && scene.GetScenePresence(second)?.IsNPC == true
                && !scene.GetScenePresence(second).IsChildAgent);
        }),

        // Two zero-id creates: the drawn ids differ (the pin's comment at
        // 168-170 says a drawn id never collides).
        ("create-two-random", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            UUID first = UUID.Zero;
            UUID second = UUID.Zero;
            Probe(() =>
            {
                first = module.CreateNPC(
                    "First", "Npc", ScenarioPosition, UUID.Random(), true, scene, new AvatarAppearance());
                second = module.CreateNPC(
                    "Second", "Npc", ScenarioPosition, UUID.Random(), true, scene, new AvatarAppearance());
            });
            run.Flag("ids_differ", first != second);
            run.Flag("both_nonzero", first != UUID.Zero && second != UUID.Zero);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("both_seated",
                scene.GetScenePresence(first) != null && scene.GetScenePresence(second) != null);
        }),

        // The collision refusal (171-176): a presence holds the chosen id, so
        // the second create logs the refusal and returns zero, the first seat
        // is untouched, no second circuit registers, and the first record is
        // still the module's to delete.
        ("create-collision", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var firstOwner = UUID.Random();
            UUID returnedFirst = UUID.Zero;
            UUID returnedSecond = UUID.Zero;
            IReadOnlyList<string> messages = Probe(() =>
            {
                returnedFirst = module.CreateNPC(
                    "First", "Npc", ScenarioPosition, agentId, firstOwner, "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
                returnedSecond = module.CreateNPC(
                    "Second", "Npc", ScenarioPosition, agentId, UUID.Random(), "- OTHER -", UUID.Random(),
                    true, scene, new AvatarAppearance());
            });
            var sp = scene.GetScenePresence(agentId);
            // The circuit count is read before the delete below runs: the
            // delete's cleanup removes the one circuit the first create
            // registered, and the verdict is about what the refusal left.
            int circuitsAfterCreates = scene.AuthenticateHandler.Circuits;
            run.Flag("first_returned", returnedFirst == agentId);
            run.Flag("second_returned_zero", returnedSecond == UUID.Zero);
            run.Flag("refusal_logged", messages.Any(m => m.Contains("refusing to create NPC")));
            run.Flag("refusal_names_first", messages.Any(m => m.Contains("First Npc")));
            run.Num("circuits", circuitsAfterCreates);
            run.Flag("seated_untouched",
                sp != null && sp.Grouptitle == "- NPC -" && sp.ControllingClient.OwnerID == firstOwner);
            bool deleted = false;
            Probe(() => deleted = module.DeleteNPC(agentId, scene));
            run.Flag("first_still_deletable", deleted);
        }),

        // The collision check reads every presence (171), so a plain seated
        // presence — a viewer stand-in, not the module's — refuses the create
        // too, and the refusal names it.
        ("create-collision-viewer", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            int circuitsBefore = scene.AuthenticateHandler.Circuits;
            UUID returned = UUID.Zero;
            IReadOnlyList<string> messages = Probe(() => returned = module.CreateNPC(
                "Cloner", "Npc", ScenarioPosition, viewerId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            var sp = scene.GetScenePresence(viewerId);
            run.Flag("returned_zero", returned == UUID.Zero);
            run.Flag("refusal_logged", messages.Any(m => m.Contains("refusing to create NPC")));
            run.Flag("refusal_names_viewer", messages.Any(m => m.Contains("Viewer Standin")));
            run.Num("circuits_before", circuitsBefore);
            run.Num("circuits_after", scene.AuthenticateHandler.Circuits);
            run.Flag("viewer_survives", sp != null);
            run.Flag("viewer_not_npc", sp != null && !sp.IsNPC);
        }),

        // `SetNPCAppearance` (121-149) with both modules present: the delete
        // runs with `silent` false (132-133), the look is replaced by the copy
        // (137-139), the rez follows (142-143), `SendAppearance` carries the
        // NPC's id (145-146), and the name, title and owner beside the
        // appearance stay.
        ("set-appearance-full", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var owner = UUID.Random();
            Probe(() => module.CreateNPC(
                "Looks", "Npc", ScenarioPosition, agentId, owner, "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            var sp = scene.GetScenePresence(agentId);
            AvatarAppearance before = sp.Appearance;
            var next = new AvatarAppearance();
            log.Reset();
            var factory = (RecordingAvatarFactoryModule)scene.RequestModuleInterface<IAvatarFactoryModule>();
            bool changed = false;
            Probe(() => changed = module.SetNPCAppearance(agentId, next, scene));
            run.Flag("changed", changed);
            run.Set("call_order", log.Order);
            run.Flag("appearance_replaced", !ReferenceEquals(sp.Appearance, before));
            run.Flag("copy_flag", sp.Appearance.CopiedVisualParams);
            run.Flag("copy_source_is_input", ReferenceEquals(sp.Appearance.Source, next));
            run.Flag("name_kept", sp.Name == "Looks Npc");
            run.Flag("grouptitle_kept", sp.Grouptitle == "- NPC -");
            run.Flag("owner_kept", sp.ControllingClient.OwnerID == owner);
            run.Num("send_appearance_calls", factory.Sent.Count);
            run.Flag("send_appearance_id_matches", factory.Sent.Count == 1 && factory.Sent[0] == agentId);
        }),

        // With no attachments module the change still completes: the two gated
        // calls (132-133, 142-143) do not run and only the send remains.
        ("set-appearance-no-attachments", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var agentId = UUID.Random();
            Probe(() => module.CreateNPC(
                "Looks", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            var sp = scene.GetScenePresence(agentId);
            AvatarAppearance before = sp.Appearance;
            log.Reset();
            bool changed = false;
            Probe(() => changed = module.SetNPCAppearance(agentId, new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Set("call_order", log.Order);
            run.Num("delete_calls", log.CountOf("delete-silent-false"));
            run.Num("rez_calls", log.CountOf("rez"));
            run.Num("send_appearance_calls", log.CountOf("send-appearance"));
            run.Flag("appearance_replaced", !ReferenceEquals(sp.Appearance, before));
        }),

        // The three refusals (123-129): a presence the module does not know, a
        // child presence, and a missing one. None runs a module-interface call.
        ("set-appearance-not-npc", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            var client = StandinViewer(scene, viewerId, out AvatarAppearance standin);
            // Promoted to root, so the child test (124) passes and the module's
            // dictionary (127-129) is what refuses.
            scene.GetScenePresence(viewerId).CompleteMovement(client, false);
            bool changed = true;
            Probe(() => changed = module.SetNPCAppearance(viewerId, new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Num("call_count", log.Calls.Count);
            run.Flag("appearance_untouched",
                ReferenceEquals(scene.GetScenePresence(viewerId).Appearance, standin));
        }),

        ("set-appearance-child", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            bool changed = true;
            Probe(() => changed = module.SetNPCAppearance(viewerId, new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Num("call_count", log.Calls.Count);
        }),

        ("set-appearance-missing", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            bool changed = true;
            Probe(() => changed = module.SetNPCAppearance(UUID.Random(), new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Num("call_count", log.Calls.Count);
        }),

        // `DeleteNPC` (417-449): the close runs `CloseAgent(agentID, false)`
        // (435) — `RemoveClient` (Scene.cs 4009-4129): the root's attachments
        // derez (4083) and the kill of the local id on every client
        // (4085-4091) — and the record goes after (436-439), the removal
        // logged (440-441).
        ("delete-full", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var observer = new KillObserver();
            scene.KillObservers.Add(observer);
            Probe(() => module.CreateNPC(
                "Gone", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            uint localId = scene.GetScenePresence(agentId).LocalId;
            log.Reset();
            bool deleted = false;
            IReadOnlyList<string> messages = Probe(() => deleted = module.DeleteNPC(agentId, scene));
            run.Flag("deleted", deleted);
            run.Flag("presence_gone", scene.GetScenePresence(agentId) == null);
            run.Flag("circuit_gone", scene.AuthenticateHandler.GetAgentCircuitData(agentId) == null);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("client_gone", !scene.Clients.ContainsKey(agentId));
            run.Num("kill_calls", observer.Killed.Count);
            run.Flag("kill_id_matches_seat",
                observer.Killed.Count == 1 && observer.Killed[0].Count == 1 && observer.Killed[0][0] == localId);
            run.Flag("kill_id_nonzero",
                observer.Killed.Count == 1 && observer.Killed[0][0] != 0);
            run.Set("call_order", log.Order);
            run.Flag("removed_logged", messages.Any(m => m.Contains("Removed NPC")));
        }),

        // An id the module does not know (421-431): false, nothing closed,
        // nothing logged.
        ("delete-unknown", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            bool deleted = true;
            IReadOnlyList<string> messages = Probe(() => deleted = module.DeleteNPC(UUID.Random(), scene));
            run.Flag("deleted", deleted);
            run.Flag("removed_logged", messages.Any(m => m.Contains("Removed NPC")));
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Num("presence_count", scene.Presences.Count);
        }),

        // The second delete finds the record gone (421-431) and answers false.
        ("delete-twice", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var agentId = UUID.Random();
            Probe(() => module.CreateNPC(
                "Twice", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            bool first = false;
            bool second = true;
            Probe(() =>
            {
                first = module.DeleteNPC(agentId, scene);
                second = module.DeleteNPC(agentId, scene);
            });
            run.Flag("first_deleted", first);
            run.Flag("second_deleted", second);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("presence_gone", scene.GetScenePresence(agentId) == null);
        }),

        // The collision check reads the presences, so after the delete freed
        // the id a create with the same id is admitted again.
        ("delete-recreate", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var agentId = UUID.Random();
            Probe(() => module.CreateNPC(
                "Again", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            bool deleted = false;
            UUID recreated = UUID.Zero;
            Probe(() =>
            {
                deleted = module.DeleteNPC(agentId, scene);
                recreated = module.CreateNPC(
                    "Again", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
            });
            var sp = scene.GetScenePresence(agentId);
            run.Flag("first_deleted", deleted);
            run.Flag("recreated_returned", recreated == agentId);
            run.Flag("recreated_seated", sp != null);
            run.Flag("recreated_npc_root", sp != null && sp.IsNPC && !sp.IsChildAgent);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
        }),

        // A presence the module does not know is not the module's to close:
        // the record check comes first, so the viewer stand-in survives with
        // its circuit and no kill runs.
        ("delete-non-npc-presence", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            var client = StandinViewer(scene, viewerId, out _);
            scene.GetScenePresence(viewerId).CompleteMovement(client, false);
            var observer = new KillObserver();
            scene.KillObservers.Add(observer);
            bool deleted = true;
            Probe(() => deleted = module.DeleteNPC(viewerId, scene));
            run.Flag("deleted", deleted);
            run.Flag("presence_survives", scene.GetScenePresence(viewerId) != null);
            run.Flag("circuit_survives", scene.AuthenticateHandler.GetAgentCircuitData(viewerId) != null);
            run.Num("kill_calls", observer.Killed.Count);
        }),
    };

    /// <summary>The position the move scenarios pass: every component is
    /// exactly representable as an f32, so the recorded bytes are stable and
    /// the Rust comparison reads the same value back.</summary>
    static readonly Vector3 MoveTargetPosition = new(150.25f, 120.5f, 30.75f);

    /// <summary>The presence the pinned create seated, or a named failure.
    /// `CreateNPC` refuses without seating at the cap (162-166), on an id that
    /// already has a presence (170-176) or when the avatar constructor throws
    /// (188-192), and a scenario that reads the seat back dereferences it. The
    /// check names the scenario the way `Compare` names a differing line, so a
    /// pin change that stops the seating fails as a named line rather than a
    /// null dereference carrying no fixture line and no digest.</summary>
    static ScenePresence SeatedPresence(Scene scene, UUID agentId, string scenario)
    {
        ScenePresence sp = scene.GetScenePresence(agentId);
        if (sp == null)
        {
            throw new InvalidOperationException(
                $"{scenario}: the scene holds no presence for {agentId}; "
                + "the pinned create did not seat it");
        }
        return sp;
    }

    /// <summary>A doubled scene with the shipped module and one created NPC:
    /// the world the move, sit and stand scenarios drive. The module is the
    /// Q627 `bare` section; the create is the chosen-id overload, so the
    /// scenario knows the agent id, and the presence is the seat
    /// `AddNewAgent` gave it.</summary>
    static (NPCModule Module, Scene Scene, UUID AgentId, ScenePresence Presence) MoveSitScene()
    {
        var scene = new Scene();
        var module = ShippedModule();
        var agentId = UUID.Random();
        module.CreateNPC(
            "Walker",
            "Npc",
            ScenarioPosition,
            agentId,
            UUID.Random(),
            "- NPC -",
            UUID.Random(),
            true,
            scene,
            new AvatarAppearance());
        return (module, scene, agentId, SeatedPresence(scene, agentId, "MoveSitScene"));
    }

    /// <summary>
    /// The Q629 scenarios. Each runs the pinned module's real move, sit or
    /// stand over the doubled world and records what it decided and the
    /// arguments it handed the presence: the module's two checks and its
    /// seated/ground-sitting refusal (`NPCModule.cs` 251, 254, 256-257), the zero
    /// offset the sit passes (338), and the answers (266, 340, 375). The
    /// flags are recorded each on its own line and the two mixed cases give
    /// every flag a value different from its neighbours, so a swapped pair,
    /// a dropped call or a wrong record cannot match.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> MoveSitStandScenarios() => new()
    {
        // MoveToTarget (246-266) on a standing NPC: both checks pass and the
        // refusal does not fire, so the presence move runs with all four
        // arguments passed through (264).
        ("move-flags-true", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            AppendMoveVerdicts(run, returned, sp);
        }),

        ("move-flags-false", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, false, false, false);
            AppendMoveVerdicts(run, returned, sp);
        }),

        // The two mixed cases: with all-true and all-false alone every flag
        // carries the same value, so a swapped pair would still match; here
        // noFly differs from landAtTarget and running, in both directions.
        ("move-flags-mixed", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, false, true);
            AppendMoveVerdicts(run, returned, sp);
        }),

        ("move-flags-mixed-2", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, false, true, false);
            AppendMoveVerdicts(run, returned, sp);
        }),

        // The refusal (256-257): a seated NPC and a ground-sitting NPC each
        // answer false before the move call, and so does one holding both
        // flags. The test is `IsSatOnObject || SitGround`; each single-flag
        // case tells the two flags apart, and the both-flag case tells the
        // disjunction from a conjunction.
        ("move-seated", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            sp.IsSatOnObject = true;
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        ("move-ground", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            sp.SitGround = true;
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        ("move-seated-ground", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            sp.IsSatOnObject = true;
            sp.SitGround = true;
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        // The record test (251) comes first: a viewer presence the module does
        // not know answers false, and the viewer's presence is never moved.
        ("move-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            var sp = SeatedPresence(scene, viewerId, "move-viewer");
            bool returned = module.MoveToTarget(viewerId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
            run.Flag("viewer_not_npc", !sp.IsNPC);
        }),

        // The presence test (254): a record whose presence is gone answers
        // false and nothing is moved — the module reads the presence through
        // `TryGetScenePresence`, not through its own dictionary.
        ("move-record-without-presence", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            scene.Presences.Remove(agentId);
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        // Neither test (251, 254): an unknown id answers false. A port that
        // skipped the presence test would dereference nothing and answer the
        // same here — the case above is the one that tells the tests apart.
        ("move-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.MoveToTarget(UUID.Random(), scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
        }),

        // Sit (329-340): both checks pass, and the module hands the presence
        // its own record's avatar (338 — the second NPC's, not the first's),
        // the agent id, the part id and `Vector3.Zero`, the zero offset the
        // row names. The module answers true whatever the presence does with
        // the request (340).
        ("sit-npc", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var firstId = UUID.Random();
            var secondId = UUID.Random();
            var partId = UUID.Random();
            module.CreateNPC(
                "First", "Npc", ScenarioPosition, firstId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance());
            module.CreateNPC(
                "Second", "Npc", ScenarioPosition, secondId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance());
            var sp = SeatedPresence(scene, secondId, "sit-npc");
            var firstClient = SeatedPresence(scene, firstId, "sit-npc").ControllingClient;
            bool returned = module.Sit(secondId, partId, scene);
            run.Flag("returned", returned);
            run.Num("sit_calls", sp.SitCalls);
            run.Flag("avatar_is_record", ReferenceEquals(sp.LastSitAvatar, sp.ControllingClient));
            run.Flag("avatar_not_first", !ReferenceEquals(sp.LastSitAvatar, firstClient));
            run.Flag("agent_matches", sp.LastSitAgentId == secondId);
            run.Flag("part_matches", sp.LastSitPartId == partId);
            run.Flag("offset_zero", sp.LastSitOffset == Vector3.Zero);
            run.Set("offset_x", sp.LastSitOffset.X.ToString(CultureInfo.InvariantCulture));
            run.Set("offset_y", sp.LastSitOffset.Y.ToString(CultureInfo.InvariantCulture));
            run.Set("offset_z", sp.LastSitOffset.Z.ToString(CultureInfo.InvariantCulture));
        }),

        // The record test (333): a viewer presence the module does not know
        // answers false and the sit never runs.
        ("sit-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            var sp = SeatedPresence(scene, viewerId, "sit-viewer");
            bool returned = module.Sit(viewerId, UUID.Random(), scene);
            run.Flag("returned", returned);
            run.Num("sit_calls", sp.SitCalls);
        }),

        // Neither test: an unknown id answers false.
        ("sit-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Sit(UUID.Random(), UUID.Random(), scene);
            run.Flag("returned", returned);
        }),

        // Stand (364-375): both checks pass and the presence stands (373);
        // the module answers true. The sit state the pinned
        // `ScenePresence.StandUp` (3334-3436) clears is the scene test's —
        // `ScenePresence.cs` is not compiled here.
        ("stand-npc", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.Stand(agentId, scene);
            run.Flag("returned", returned);
            run.Num("stand_calls", sp.StandUpCalls);
        }),

        ("stand-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            var sp = SeatedPresence(scene, viewerId, "stand-viewer");
            bool returned = module.Stand(viewerId, scene);
            run.Flag("returned", returned);
            run.Num("stand_calls", sp.StandUpCalls);
        }),

        ("stand-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Stand(UUID.Random(), scene);
            run.Flag("returned", returned);
        }),
    };

    /// <summary>The verdicts an admitted move records: the answer, the call
    /// count, the position and each flag on its own line.</summary>
    static void AppendMoveVerdicts(CreateRun run, bool returned, ScenePresence sp)
    {
        run.Flag("returned", returned);
        run.Num("move_calls", sp.MoveToTargetCalls);
        run.Flag("move_pos_matches", sp.LastMoveTarget == MoveTargetPosition);
        run.Set("move_pos_x", sp.LastMoveTarget.X.ToString(CultureInfo.InvariantCulture));
        run.Set("move_pos_y", sp.LastMoveTarget.Y.ToString(CultureInfo.InvariantCulture));
        run.Set("move_pos_z", sp.LastMoveTarget.Z.ToString(CultureInfo.InvariantCulture));
        run.Flag("no_fly", sp.LastMoveNoFly);
        run.Flag("land_at_target", sp.LastMoveLandAtTarget);
        run.Flag("running", sp.LastMoveRunning);
    }

    /// <summary>
    /// The verdicts every admitted create records, chosen id or drawn: the
    /// seat and its identity, the stored owner, group and appearance, the
    /// circuit's shape, and the arrival's two facts.
    /// </summary>
    static void AppendCreateVerdicts(
        CreateRun run,
        Scene scene,
        CallLog log,
        UUID checkedId,
        UUID returned,
        UUID owner,
        UUID groupId,
        AvatarAppearance input,
        bool chosen)
    {
        var sp = scene.GetScenePresence(checkedId);
        if (chosen)
            run.Flag("returned_matches_chosen", returned == checkedId);
        else
            run.Flag("returned_nonzero", returned != UUID.Zero);
        run.Num("circuits", scene.AuthenticateHandler.Circuits);
        run.Flag("seated", sp != null);
        run.Flag("presence_type_npc", sp != null && sp.IsNPC);
        run.Flag("root_after_create", sp != null && !sp.IsChildAgent);
        run.Flag("owner_stored", sp != null && sp.ControllingClient.OwnerID == owner);
        run.Flag("sense_as_agent", sp != null && sp.ControllingClient.SenseAsAgent);
        run.Flag("born_nonempty", sp != null && !string.IsNullOrEmpty(sp.ControllingClient.Born));
        if (chosen)
            run.Flag("active_group_matches", sp != null && sp.ControllingClient.ActiveGroupId == groupId);
        else
            run.Flag("active_group_zero", sp != null && sp.ControllingClient.ActiveGroupId == UUID.Zero);
        if (chosen)
            run.Set("grouptitle", sp?.Grouptitle ?? "<null>");
        else
            run.Flag("grouptitle_empty", sp != null && sp.Grouptitle == "");
        run.Flag("name_matches", sp != null && sp.Name == "Probe Npc");
        run.Flag("appearance_copy", sp != null && sp.Appearance != null && !ReferenceEquals(sp.Appearance, input));
        run.Flag("appearance_copy_flag", sp != null && sp.Appearance != null && sp.Appearance.CopiedVisualParams);
        run.Flag("appearance_source_is_input", sp != null && sp.Appearance != null && ReferenceEquals(sp.Appearance.Source, input));
        run.Num("movement_calls", sp?.MovementCalls ?? 0);
        run.Flag("movement_ground_false", sp != null && !sp.LastMovementGround);
        run.Num("attachments_rez_calls", log.CountOf("rez"));
        run.Flag("local_id_nonzero", sp != null && sp.LocalId != 0);
        AgentCircuitData acd = scene.AuthenticateHandler.GetAgentCircuitData(checkedId);
        run.Flag("circuit_matches_acd",
            acd != null && sp != null && sp.ControllingClient.CircuitCode == acd.circuitcode);
        run.Flag("circuit_below_int_max", acd != null && acd.circuitcode < int.MaxValue);
        run.Num("send_appearance_calls", log.CountOf("send-appearance"));
    }

    /// <summary>
    /// One variant's recorded outcome: the resolved fields, or the exception
    /// `Initialise` threw with its message.
    /// </summary>
    static void AppendOutcome(StringBuilder text, Outcome outcome)
    {
        if (outcome.Error != null)
        {
            text.Append("threw ").Append(outcome.Error).Append('\n');
            if (outcome.Message != null)
                text.Append("message ").Append(Escape(outcome.Message)).Append('\n');
            return;
        }
        text.Append("enabled ").Append(outcome.Enabled ? "true" : "false").Append('\n');
        text.Append("flags ").Append(outcome.Flags).Append('\n');
        text.Append("allow_not_owned ").Append(Bool(outcome.AllowNotOwned)).Append('\n');
        text.Append("allow_sense_as_avatar ").Append(Bool(outcome.AllowSenseAsAvatar)).Append('\n');
        text.Append("allow_clone_other_avatars ").Append(Bool(outcome.AllowCloneOtherAvatars)).Append('\n');
        text.Append("no_npc_group ").Append(Bool(outcome.NoNpcGroup)).Append('\n');
        text.Append("max ").Append(outcome.Max).Append('\n');
        if (outcome.Probed)
        {
            text.Append("circuits ").Append(outcome.Circuits).Append('\n');
            text.Append("avatar_exception ").Append(Bool(outcome.AvatarException)).Append('\n');
        }
    }

    /// <summary>
    /// The verbatim text of one section of an ini: the header line through the
    /// line before the next header. A text slice, not a parser; Nini parses
    /// the whole file in <see cref="Run"/>.
    /// </summary>
    static string ExtractSection(string ini, string name)
    {
        string[] lines = ini.Replace("\r\n", "\n").Split('\n');
        var section = new StringBuilder();
        bool inside = false;
        foreach (string line in lines)
        {
            string trimmed = line.TrimStart();
            if (!inside)
            {
                if (trimmed.StartsWith("[" + name + "]", StringComparison.Ordinal))
                    inside = true;
                else
                    continue;
            }
            else if (trimmed.StartsWith("[", StringComparison.Ordinal))
            {
                break;
            }
            section.Append(line).Append('\n');
        }
        if (!inside)
            throw new InvalidOperationException("the shipped ini has no [" + name + "] section");
        return section.ToString();
    }

    static string Bool(bool value) => value ? "true" : "false";

    /// <summary>
    /// One recorded run. <see cref="CreateCount"/> is the root-presence count the
    /// cap test at NPCModule.cs 164 is given, and `null` means the variant records
    /// `Initialise` alone. At the pin that count is `Scene.GetRootNPCCount`, which
    /// delegates to the root-agent count (Scene.cs 5708-5711, TB308); the oracle
    /// supplies the number, so no verdict here depends on which counter the pin
    /// meant and the count's source is P5.41's decision.
    /// </summary>
    sealed record Variant(string Id, string Section, int? CreateCount = null);

    static List<Variant> Variants() => new()
    {
        // The shipped section itself is the `shipped-section` variant below,
        // extracted from the embedded pin file. No [NPC] section at all:
        // Configs["NPC"] is null and both modules stay off (NPCModule.cs
        // 56-58, BotManager.cs 188-189).
        new("missing", """
[Terrain]
    InitialTerrain = "pinhead-island"
"""),
        // The section with no keys at all: it exists, so Enabled defaults true.
        new("bare", """
[NPC]

[Terrain]
    InitialTerrain = "pinhead-island"
"""),
        new("enabled-false", "[NPC]\n    Enabled = false\n"),
        new("enabled-true", "[NPC]\n    Enabled = true\n"),
        // Nini's GetBoolean throws ArgumentException on anything else.
        new("enabled-garbage", "[NPC]\n    Enabled = maybe\n"),
        new("enabled-empty", "[NPC]\n    Enabled =\n"),
        // Case and padding: the parser trims the value and the key match is
        // exact, so a wrongly cased key misses the read (NPCModule.cs 58).
        new("enabled-padded-case", "[NPC]\n    Enabled =  TRUE \n"),
        new("lower-key-miss", "[NPC]\n    enabled = false\n"),
        // The section name is exact-case too, and this is the spelling that tells
        // the two apart: `[npc]` with no keys. If `Configs["NPC"]` missed it the
        // module is off (`enabled false`); if Nini folded the case it would find
        // the section and answer `Enabled`'s default true. A lowercase section
        // *with* `Enabled = false` answers false either way and proves nothing.
        new("section-lower-miss", "[npc]\n"),
        // The cap field: the shipped default, the two unlimited spellings, a
        // configured value, and the two throws.
        new("cap-default", "[NPC]\n    Enabled = true\n"),
        new("cap-zero", "[NPC]\n    MaxNumberNPCsPerScene = 0\n"),
        new("cap-negative", "[NPC]\n    MaxNumberNPCsPerScene = -1\n"),
        new("cap-seven", "[NPC]\n    MaxNumberNPCsPerScene = 7\n"),
        new("cap-plus-sign", "[NPC]\n    MaxNumberNPCsPerScene = +12\n"),
        new("cap-leading-zero", "[NPC]\n    MaxNumberNPCsPerScene = 007\n"),
        new("cap-garbage", "[NPC]\n    MaxNumberNPCsPerScene = seven\n"),
        new("cap-overflow", "[NPC]\n    MaxNumberNPCsPerScene = 2147483648\n"),
        // The four flags, every one false.
        new("flags-false", """
[NPC]
    AllowNotOwned = false
    AllowSenseAsAvatar = false
    AllowCloneOtherAvatars = false
    NoNPCGroup = false
"""),
        // One flag false at a time. `flags-false` clears all four and every other
        // variant sets them, so with those alone the recorded int is 15 or 0 and
        // a wrong bit position in the comparison would still match: each of these
        // pins one of `NPCOptionsFlags`' four bits (INPCModule.cs 38-41) on its
        // own, which is what makes the recorded int worth comparing.
        new("flags-not-owned-false", """
[NPC]
    AllowNotOwned = false
"""),
        new("flags-sense-false", """
[NPC]
    AllowSenseAsAvatar = false
"""),
        new("flags-clone-false", """
[NPC]
    AllowCloneOtherAvatars = false
"""),
        new("flags-group-false", """
[NPC]
    NoNPCGroup = false
"""),
        // A disabled module reads none of them: the flags stay at None (59)
        // and the cap field keeps its initial 40 (48), because 62-74 are
        // inside `if (Enabled)`.
        new("disabled-keeps-initial-cap", """
[NPC]
    Enabled = false
    MaxNumberNPCsPerScene = 7
    AllowNotOwned = false
    AllowSenseAsAvatar = false
    AllowCloneOtherAvatars = false
    NoNPCGroup = false
"""),
        // The key spellings are exact: these three miss their reads.
        new("lower-flag-miss", """
[NPC]
    allownotowned = false
    allowsenseasavatar = false
    allowcloneotheravatars = false
    nonpcgroup = false
"""),
        // The cap gate itself: the pinned `CreateNPC` run with the root-presence
        // count the test at 162-166 is given. A refusal returns before the
        // circuit at 227, so `circuits 0` is the gate refusing and `circuits 1`
        // is a create it admitted. The `> 0` test is what makes 0 and a negative
        // value unlimited, and a field-only recording cannot tell that apart from
        // a cap of 0 refusing everything.
        new("gate-cap40-at-40", "[NPC]\n", 40),
        new("gate-cap40-below-40", "[NPC]\n", 39),
        new("gate-cap7-at-7", "[NPC]\n    MaxNumberNPCsPerScene = 7\n", 7),
        new("gate-cap7-below-7", "[NPC]\n    MaxNumberNPCsPerScene = 7\n", 6),
        new("gate-cap0-unlimited", "[NPC]\n    MaxNumberNPCsPerScene = 0\n", 1000),
        new("gate-cap-negative-unlimited", "[NPC]\n    MaxNumberNPCsPerScene = -1\n", 1000),
    };

    sealed class Outcome
    {
        public string Error;
        public string Message;
        public bool Enabled;
        public int Flags;
        public bool AllowNotOwned;
        public bool AllowSenseAsAvatar;
        public bool AllowCloneOtherAvatars;
        public bool NoNpcGroup;
        public int Max;
        public bool Probed;
        public int Circuits;
        public bool AvatarException;
    }

    /// <summary>
    /// Runs the pinned module's real Initialise over one configuration and
    /// reads the three resolved fields, the cap field by reflection.
    /// </summary>
    static Outcome Run(string section, int? createCount)
    {
        var outcome = new Outcome();
        try
        {
            IConfigSource source = new IniConfigSource(new StringReader(section));
            NPCModule module = new();
            module.Initialise(source);
            outcome.Enabled = module.Enabled;
            var flags = module.NPCOptionFlags;
            outcome.Flags = (int)flags;
            outcome.AllowNotOwned = (flags & NPCOptionsFlags.AllowNotOwned) != 0;
            outcome.AllowSenseAsAvatar = (flags & NPCOptionsFlags.AllowSenseAsAvatar) != 0;
            outcome.AllowCloneOtherAvatars = (flags & NPCOptionsFlags.AllowCloneOtherAvatars) != 0;
            outcome.NoNpcGroup = (flags & NPCOptionsFlags.NoNPCGroup) != 0;
            FieldInfo field = typeof(NPCModule).GetField(
                "m_MaxNumberNPCperScene", BindingFlags.Instance | BindingFlags.NonPublic);
            if (field == null)
                throw new InvalidOperationException("the pin's cap field moved or was renamed");
            outcome.Max = (int)field.GetValue(module);

            if (createCount is int count)
            {
                // The cap test is CreateNPC's first statement (162-166), so a
                // refusal returns before the circuit is registered (227). The
                // registered-circuit count is the discriminator: the returned id
                // cannot be one, because the zero-id constructor draws a random
                // id the pin never repeats (NPCAvatar.cs 80).
                var scene = new Scene { RootNPCCount = count };
                LoggerProvider.Clear();
                LoggerProvider.Capture = true;
                try
                {
                    module.CreateNPC(
                        "Probe", "Npc", new Vector3(128, 128, 25),
                        UUID.Zero, true, scene, new AvatarAppearance());
                }
                finally
                {
                    LoggerProvider.Capture = false;
                }
                outcome.Probed = true;
                outcome.Circuits = scene.AuthenticateHandler.Circuits;
                outcome.AvatarException = LoggerProvider.Messages().Any(message =>
                    message.Contains("exception creating NPC avatar", StringComparison.Ordinal));
            }
        }
        catch (Exception exception)
        {
            outcome.Error = exception.GetType().Name;
            outcome.Message = exception.Message;
        }
        return outcome;
    }

    /// <summary>
    /// The pin's shipped RegionServerDefaults.ini, embedded at build time
    /// (NpcOracle.csproj), so the shipped-master variant runs the real file.
    /// </summary>
    static string ShippedMaster()
    {
        Assembly assembly = Assembly.GetExecutingAssembly();
        string name = Array.Find(
            assembly.GetManifestResourceNames(),
            candidate => candidate.EndsWith("RegionServerDefaults.ini", StringComparison.Ordinal));
        if (name == null)
            return null;
        using Stream stream = assembly.GetManifestResourceStream(name);
        using var reader = new StreamReader(stream, Encoding.UTF8);
        return reader.ReadToEnd();
    }

    // --- Q631 (P5.45): the bot session --------------------------------------

    /// <summary>
    /// One scenario's world: the doubled region, the pinned NPC module the bot
    /// manager drives, the pinned bot manager itself and the persistence stub
    /// its `RegionLoaded` built. `Close` stops the navigation poll timer the
    /// pinned `Initialise` starts (191-195) and clears the console static, so
    /// one scenario leaves nothing behind for the next.
    /// </summary>
    sealed class BotWorld
    {
        public CallLog Log;
        public Scene Scene;
        public NPCModule Npc;
        public BotManager Bots;
        public BotPersistenceManager Persistence;
        public StubConsole Console;

        public void Close()
        {
            Bots?.Close();
            MainConsole.Instance = null;
        }
    }

    /// <summary>
    /// The bot manager as the shipped region registers it: the bare `[NPC]`
    /// section, the same test `NPCModule.Initialise` takes (184-189), then
    /// `AddRegion` and `RegionLoaded`, which is what sets `m_npcModule` and
    /// builds the persistence manager. `registerModule: false` leaves the scene
    /// with no `INPCModule`, the state `RegionLoaded` turns the manager off in
    /// (209-215). The console static is set because `RegisterConsoleCommands`
    /// (1821-1834) dereferences it, as the pin's startup has.
    /// </summary>
    static BotWorld NewBotWorld(bool registerModule = true, bool attachments = true)
    {
        var world = new BotWorld();
        world.Log = new CallLog();
        world.Console = new StubConsole();
        MainConsole.Instance = world.Console;
        world.Scene = ScenarioScene(world.Log, attachments);
        world.Npc = ShippedModule();
        if (registerModule)
            world.Scene.RegisterModuleInterface<INPCModule>(world.Npc);
        world.Bots = new BotManager();
        Probe(() =>
        {
            world.Bots.Initialise(new IniConfigSource(new StringReader("[NPC]\n")));
            world.Bots.AddRegion(world.Scene);
            world.Bots.RegionLoaded(world.Scene);
        });
        world.Persistence = (BotPersistenceManager)PrivateField(world.Bots, "m_persistence");
        return world;
    }

    /// <summary>
    /// A non-public instance field of the pinned module, read the way the Q627
    /// recording reads the private cap field: the name is the pin's, and a field
    /// that moved or was renamed stops the run rather than answering null.
    /// </summary>
    static object PrivateField(object target, string name)
    {
        FieldInfo field = target.GetType().GetField(
            name, BindingFlags.Instance | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException(
                $"the pin's {name} field moved or was renamed");
        return field.GetValue(target);
    }

    /// <summary>
    /// The `BotData` the pinned session holds for one bot, or null. `BotData` is
    /// internal to the pin's assembly, so the map is read through the
    /// non-generic interface.
    /// </summary>
    static object BotDataOf(BotManager manager, UUID botId)
    {
        if (PrivateField(manager, "m_bots") is not System.Collections.IDictionary map)
            throw new InvalidOperationException("the pin's bot map moved or was renamed");
        return map.Contains(botId) ? map[botId] : null;
    }

    /// <summary>One public field of a `BotData`, read by name.</summary>
    static object BotDataField(object data, string name)
    {
        if (data is null)
            throw new InvalidOperationException("the session holds no record for the bot");
        FieldInfo field = data.GetType().GetField(name);
        if (field is null)
            throw new InvalidOperationException(
                $"the pin's BotData.{name} field moved or was renamed");
        return field.GetValue(data);
    }

    /// <summary>A `BotData` UUID field.</summary>
    static UUID BotDataUuid(object data, string name) => (UUID)BotDataField(data, name);

    /// <summary>How many records the pinned session holds.</summary>
    static int BotDataCount(BotManager manager)
        => PrivateField(manager, "m_bots") is System.Collections.IDictionary map
            ? map.Count
            : -1;

    /// <summary>
    /// A presence seated the way a viewer login seats one: the circuit
    /// `AddNewAgent` looks up and, when `root` is set, the arrival's
    /// `CompleteMovement` (2375) that promotes it. The appearance carries the
    /// scenario's tag, so a recording can read which appearance a create took.
    /// </summary>
    static ScenePresence SeatOwner(Scene scene, UUID agentId, string tag, bool root = true)
    {
        var look = new AvatarAppearance { Tag = tag };
        var client = new NPCAvatar("Owner", "Resident", agentId, ScenarioPosition,
            UUID.Random(), false, scene);
        client.CircuitCode = (uint)Random.Shared.Next(0, int.MaxValue);
        scene.AuthenticateHandler.AddNewCircuit(new AgentCircuitData
        {
            circuitcode = client.CircuitCode,
            AgentID = agentId,
            firstname = "Owner",
            lastname = "Resident",
            ServiceURLs = new Dictionary<string, object>(),
            Appearance = look,
        });
        scene.AddNewAgent(client, PresenceType.User);
        ScenePresence sp = scene.GetScenePresence(agentId);
        if (root)
            sp.CompleteMovement(client, false);
        return sp;
    }

    /// <summary>
    /// The tag of the appearance the seat carries: `CreateNPC` copies the input
    /// onto the circuit data (204-212) and `AddNewAgent` seats that copy
    /// (`Scene.cs` 3436), so the seat's appearance's source is the appearance
    /// `CreateBotIn` handed over, and the marker rides the copy (Stubs.cs).
    /// `<untagged>` is an appearance the scenario never tagged — the empty one
    /// 525-526 builds — and `<none>` a seat with no appearance at all.
    /// </summary>
    static string SeatAppearanceTag(Scene scene, UUID botId)
    {
        ScenePresence sp = scene.GetScenePresence(botId);
        if (sp?.Appearance?.Source is null)
            return "<none>";
        return sp.Appearance.Source.Tag ?? "<untagged>";
    }

    /// <summary>How many kills the doubled scene's observers recorded.</summary>
    static int KillCalls(Scene scene)
    {
        int total = 0;
        foreach (KillObserver observer in scene.KillObservers)
            total += observer.Killed.Count;
        return total;
    }

    /// <summary>One admitted create through the `bot*` door, for the remove
    /// scenarios that are not about the create.</summary>
    static UUID CreateOne(BotWorld world, UUID owner)
    {
        UUID bot = UUID.Zero;
        Probe(() => bot = world.Bots.CreateBot(
            "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner, true, true, out _));
        return bot;
    }

    /// <summary>
    /// The standard verdicts one admitted create leaves: the id came back, the
    /// NPC is seated as a root NPC with the sense flag the door chose, the
    /// session holds the record, and the record and the NPC carry the owner and
    /// the scene the create stored.
    /// </summary>
    static void AppendBotCreateVerdicts(
        CreateRun run, BotWorld world, UUID bot, UUID owner, bool senseAsAgent)
    {
        object data = BotDataOf(world.Bots, bot);
        run.Flag("returned_nonzero", bot != UUID.Zero);
        run.Flag("npc_seated", world.Scene.GetScenePresence(bot) != null);
        run.Flag("npc_root", world.Scene.GetScenePresence(bot) is { IsChildAgent: false });
        run.Flag("npc_is_npc", world.Scene.GetScenePresence(bot)?.IsNPC == true);
        run.Flag("is_bot", world.Bots.IsBot(bot));
        run.Flag("record_present", data != null);
        run.Flag("record_bot_id_matches", data != null && BotDataUuid(data, "BotID") == bot);
        run.Flag("record_owner_matches", data != null && BotDataUuid(data, "OwnerID") == owner);
        run.Flag("record_scene_is_the_region",
            data != null && ReferenceEquals(BotDataField(data, "BotScene"), world.Scene));
        run.Flag("sense_as_agent",
            world.Scene.GetScenePresence(bot)?.ControllingClient?.SenseAsAgent == senseAsAgent);
        run.Flag("npc_owner_matches", world.Npc.GetOwner(bot) == owner);
        run.Flag("name_matches", world.Bots.GetBotName(bot) == "Probe Bot");
    }

    /// <summary>
    /// The Q631 scenarios. Each runs the pinned bot manager's real create and
    /// remove over the doubled region — and, through it, the pinned
    /// `NPCModule.CreateNPC` and `DeleteNPC` Q628 already records — and what it
    /// decided. The agent ids, circuit codes and born instants are drawn per
    /// run, so every recorded value is a literal the pin derives deterministically
    /// (the outfit keys) or a relation.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> SessionScenarios() => new()
    {
        // `OutfitKey` (323-327): MD5 over the UTF-8 bytes of the owner's id, a
        // colon and the lower-cased name, read as the UUID's bytes in order. The
        // four literals are the pinned `Utils.MD5String` and `UUID.Parse`
        // answering those inputs. The relations tell the key apart from a
        // derivation that drops the owner, drops the name or skips the fold, and
        // the accented case from one that hashes ASCII or the system default.
        ("outfit-key", run =>
        {
            UUID owner = UUID.Parse("11111111-2222-3333-4444-555555555555");
            UUID other = UUID.Parse("22222222-3333-4444-5555-666666666666");
            UUID accented = UUID.Parse("abcdefab-cdef-abcd-efef-0123456789ab");
            UUID summer = BotManager.OutfitKey(owner, "summer");
            run.Set("key_summer", summer.ToString());
            run.Set("key_upper", BotManager.OutfitKey(owner, "SUMMER").ToString());
            run.Set("key_nil_owner", BotManager.OutfitKey(UUID.Zero, "").ToString());
            run.Set("key_accent", BotManager.OutfitKey(accented, "café").ToString());
            // The fold is `ToLowerInvariant` (326), a per-code-unit simple
            // mapping, and two characters part it from Rust's `str::to_lowercase`
            // and its full special casing: U+0130, whose lowercase is two code
            // points and which the invariant fold leaves alone, and a
            // final-position U+03A3, which no context reaches. Both are written
            // as escapes so the recording cannot drift with the file's encoding.
            // The two literals are the pin's answers for those names, and the two
            // relations tell the key apart from a fold that expands U+0130 to `i`
            // or applies the final sigma.
            run.Set("key_dotted_i", BotManager.OutfitKey(owner, "\u0130").ToString());
            run.Set("key_final_sigma", BotManager.OutfitKey(owner, "\u0391\u03A3").ToString());
            run.Flag("fold_is_case_insensitive",
                summer == BotManager.OutfitKey(owner, "SUMMER"));
            run.Flag("owner_is_in_the_key", summer != BotManager.OutfitKey(other, "summer"));
            run.Flag("name_is_in_the_key", summer != BotManager.OutfitKey(owner, "winter"));
            run.Flag("stable", summer == BotManager.OutfitKey(owner, "summer"));
            run.Flag("accent_is_not_ascii",
                BotManager.OutfitKey(accented, "café")
                != BotManager.OutfitKey(accented, "cafe"));
            run.Flag("dotted_i_is_not_folded_to_i",
                BotManager.OutfitKey(owner, "\u0130") != BotManager.OutfitKey(owner, "i"));
            run.Flag("sigma_is_not_contextual",
                BotManager.OutfitKey(owner, "\u0391\u03A3")
                == BotManager.OutfitKey(owner, "\u03b1\u03c3")
                && BotManager.OutfitKey(owner, "\u0391\u03A3")
                != BotManager.OutfitKey(owner, "\u03b1\u03c2"));
        }),

        // The `bot*` door (423-431) onto the nine-argument door (434-446) and
        // `CreateBotIn` (486-556): the id comes back, the NPC is seated as a
        // root NPC, the record holds the bot id, the owner, the script item and
        // the scene, the sense flag is true as 426 passes it, and the creating
        // script is registered for `bot_update` (427-429, 1782-1791). The
        // appearance is the owner's, cloned (507-514).
        ("create-bot-door", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                UUID script = UUID.Random();
                ScenePresence ownerSp = SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, null, script, owner, out reason));
                run.Flag("reason_null", reason is null);
                AppendBotCreateVerdicts(run, world, bot, owner, senseAsAgent: true);
                object data = BotDataOf(world.Bots, bot);
                run.Flag("record_script_item_matches",
                    data != null && BotDataUuid(data, "ScriptItemID") == script);
                var scripts = data is null ? null : BotDataField(data, "PathEventScripts") as List<UUID>;
                run.Num("path_scripts", scripts?.Count ?? -1);
                run.Flag("creating_script_registered",
                    scripts != null && scripts.Contains(script));
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("appearance_is_a_copy_of_the_owner_look",
                    world.Scene.GetScenePresence(bot)?.Appearance?.Source?.Source
                    == ownerSp.Appearance);
                run.Flag("owner_still_seated", world.Scene.GetScenePresence(owner) != null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The `osNpcCreate` door with the sense flag false (434-446): the same
        // bot and the same record, the flag the door chose stored, and — unlike
        // the `bot*` door — no path-event registration even though a script item
        // was passed, because 427-429 is the `bot*` door's own statement.
        ("create-osnpc-door-flags", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Random(), owner,
                    true, false, out reason));
                run.Flag("reason_null", reason is null);
                AppendBotCreateVerdicts(run, world, bot, owner, senseAsAgent: false);
                object data = BotDataOf(world.Bots, bot);
                var scripts = data is null ? null : BotDataField(data, "PathEventScripts") as List<UUID>;
                run.Num("path_scripts", scripts?.Count ?? -1);
            }
            finally
            {
                world.Close();
            }
        }),

        // `OS_NPC_NOT_OWNED` (435, 538): `npcOwner` is the zero id, so the
        // record's owner and the NPC's owner are both zero, and the remove
        // door's permission predicate (NPCModule.cs 482-486) then admits any
        // caller.
        ("create-osnpc-door-unowned", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    false, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Flag("record_owner_zero", world.Bots.GetBotOwner(bot) == UUID.Zero);
                run.Flag("npc_owner_zero", world.Npc.GetOwner(bot) == UUID.Zero);
                run.Flag("is_bot", world.Bots.IsBot(bot));
                Probe(() => world.Bots.RemoveBot(bot, UUID.Random()));
                run.Flag("stranger_may_remove",
                    world.Scene.GetScenePresence(bot) is null && !world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // The saved-outfit branch (494-505): an outfit the owner holds is the
        // appearance the create used, and the owner's current look is not. The
        // save runs through the pin's own `SaveOutfitToDatabase` (1594-1625),
        // which stores a copy of the owner's look under the derived key; the
        // owner's look is then retagged, so a create that cloned the owner
        // instead would record the other tag.
        ("create-outfit-used", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                ScenePresence ownerSp = SeatOwner(world.Scene, owner, "winter-look");
                string saveReason = "not run";
                Probe(() => world.Bots.SaveOutfitToDatabase(owner, "Winter", out saveReason));
                run.Flag("save_reason_null", saveReason is null);
                ownerSp.Appearance = new AvatarAppearance { Tag = "spring-look" };
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "winter", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("appearance_is_not_the_owner_current_look",
                    SeatAppearanceTag(world.Scene, bot) != "spring-look");
                // The name's case does not matter: 326 folds it, and the save
                // stored it under the folded key.
                UUID second = UUID.Zero;
                Probe(() => second = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "WINTER", UUID.Zero, owner,
                    true, true, out _));
                run.Flag("second_uses_the_same_outfit",
                    SeatAppearanceTag(world.Scene, second) == "winter-look");
                run.Flag("ids_differ", bot != second);
            }
            finally
            {
                world.Close();
            }
        }),

        // An empty or null outfit name never reaches the maps (492): the create
        // takes the owner's look. A name the owner does not hold answers nothing
        // either (497-504), so the same fall-through covers it.
        ("create-outfit-empty-and-missing", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                Probe(() => world.Bots.SaveOutfitToDatabase(owner, "Winter", out _));
                UUID nullName = UUID.Zero;
                UUID emptyName = UUID.Zero;
                UUID missingName = UUID.Zero;
                Probe(() =>
                {
                    nullName = world.Bots.CreateBot(
                        "Probe", "Bot", ScenarioPosition, null, UUID.Zero, owner,
                        true, true, out _);
                    emptyName = world.Bots.CreateBot(
                        "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                        true, true, out _);
                    missingName = world.Bots.CreateBot(
                        "Probe", "Bot", ScenarioPosition, "Summer", UUID.Zero, owner,
                        true, true, out _);
                });
                run.Set("null_name_tag", SeatAppearanceTag(world.Scene, nullName));
                run.Set("empty_name_tag", SeatAppearanceTag(world.Scene, emptyName));
                run.Set("missing_name_tag", SeatAppearanceTag(world.Scene, missingName));
                run.Flag("all_three_took_the_owner_look",
                    SeatAppearanceTag(world.Scene, nullName) == "owner-look"
                    && SeatAppearanceTag(world.Scene, emptyName) == "owner-look"
                    && SeatAppearanceTag(world.Scene, missingName) == "owner-look");
                run.Flag("ids_differ", nullName != emptyName && emptyName != missingName);
            }
            finally
            {
                world.Close();
            }
        }),

        // The outer key is the owner (496-504): a name saved under one owner is
        // not found for another, so the second owner's create falls through to
        // its own look, and the first owner asking for the name it saved does
        // get it.
        ("create-outfit-other-owner", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID first = UUID.Random();
                UUID second = UUID.Random();
                SeatOwner(world.Scene, first, "first-look");
                SeatOwner(world.Scene, second, "second-look");
                Probe(() => world.Bots.SaveOutfitToDatabase(first, "Winter", out _));
                UUID bot = UUID.Zero;
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "winter", UUID.Zero, second,
                    true, true, out _));
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("second_owner_took_its_own_look",
                    SeatAppearanceTag(world.Scene, bot) == "second-look");
                UUID saved = UUID.Zero;
                Probe(() => saved = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "Winter", UUID.Zero, first,
                    true, true, out _));
                run.Flag("first_owner_took_the_saved_look",
                    SeatAppearanceTag(world.Scene, saved) == "first-look");
            }
            finally
            {
                world.Close();
            }
        }),

        // The owner is a child agent (510-511): the pin leaves the clone and
        // asks the avatar service (515-527). With a service registered the
        // create takes the stored appearance and the service is asked once, for
        // the owner.
        ("create-child-owner-service", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "child-look", root: false);
                var service = new StubAvatarService(world.Log);
                service.Answers[owner] =
                    new AvatarData(new AvatarAppearance { Tag = "service-look" });
                world.Scene.RegisterModuleInterface<IAvatarService>(service);
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Num("service_asks", service.Asked.Count);
                run.Flag("service_asked_for_the_owner",
                    service.Asked.Count == 1 && service.Asked[0] == owner);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("is_bot", world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // No avatar service in the region (515-527 answering null): the pin
        // builds the empty appearance (525-526) and the create still completes.
        ("create-child-owner-no-service", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "child-look", root: false);
                UUID bot = UUID.Zero;
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out _));
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("is_bot", world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // The owner is not in the region at all: `FindSceneForRootAgent`
        // (298-314) falls back to the first scene it holds, so the create still
        // finds a region, finds no presence, finds no service and builds the
        // empty appearance. This is the case that tells 442's "Owner not found
        // in any region" from an owner the region simply does not hold.
        ("create-owner-absent", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Flag("owner_never_seated", world.Scene.GetScenePresence(owner) is null);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("record_owner_is_the_absent_owner",
                    world.Bots.GetBotOwner(bot) == owner);
            }
            finally
            {
                world.Close();
            }
        }),

        // The manager holds no scene (298-314 answering null): 442's refusal,
        // and nothing is created. The region is removed after the world is
        // built, which is the state the lookup answers null in.
        ("create-no-scene", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                Probe(() => world.Bots.RemoveRegion(world.Scene));
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("returned_zero", bot == UUID.Zero);
                run.Set("reason", reason ?? "<null>");
                run.Flag("is_bot", world.Bots.IsBot(bot));
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // No `INPCModule` in the region (438): `RegionLoaded` turned the manager
        // off (209-215) and left the module null, so the create refuses before
        // it looks for a scene and nothing is seated beside the owner.
        ("create-no-npc-module", run =>
        {
            var world = NewBotWorld(registerModule: false);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("returned_zero", bot == UUID.Zero);
                run.Set("reason", reason ?? "<null>");
                run.Flag("is_bot", world.Bots.IsBot(bot));
                run.Num("presences_seated", world.Scene.Presences.Count);
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // The cap (NPCModule.cs 162-166, reached through 532-533): the NPC
        // module refuses, `CreateBotIn` answers zero with its one failure reason
        // (535-539), no seat is made and no record is kept.
        ("create-at-cap", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                world.Scene.RootNPCCount = 40;
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("returned_zero", bot == UUID.Zero);
                run.Set("reason", reason ?? "<null>");
                run.Flag("is_bot", world.Bots.IsBot(bot));
                run.Num("records", BotDataCount(world.Bots));
                run.Num("circuits", world.Scene.AuthenticateHandler.Circuits);
            }
            finally
            {
                world.Close();
            }
        }),

        // Two creates are two bots: the ids differ, both seats are made, both
        // records are held, and the session's two reads answer each id.
        ("create-two-bots", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID first = UUID.Zero;
                UUID second = UUID.Zero;
                Probe(() =>
                {
                    first = world.Bots.CreateBot(
                        "First", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                        true, true, out _);
                    second = world.Bots.CreateBot(
                        "Second", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                        true, true, out _);
                });
                run.Flag("ids_differ", first != second && first != UUID.Zero
                    && second != UUID.Zero);
                run.Flag("both_seated",
                    world.Scene.GetScenePresence(first) != null
                    && world.Scene.GetScenePresence(second) != null);
                run.Flag("both_bots", world.Bots.IsBot(first) && world.Bots.IsBot(second));
                run.Flag("both_owned_by_the_owner",
                    world.Bots.GetBotOwner(first) == owner
                    && world.Bots.GetBotOwner(second) == owner);
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // `RemoveBot` by the owner (558-574), in the pin's order: the move
        // stops (329-343, reaching `StopMoveToTarget`, NPCModule.cs 274-292),
        // the NPC is deleted (565-567), the record goes after it (569-570) and
        // the persistence manager is told (573). The bot's velocity is set
        // before the remove so the stop is observable rather than a no-op on a
        // resting bot.
        ("remove-owner", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                world.Scene.KillObservers.Add(new KillObserver());
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Velocity = new Vector3(3, 0, 0);
                botSp.AbsolutePosition = new Vector3(100, 100, 25);
                Probe(() => world.Bots.RemoveBot(bot, owner));
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
                run.Flag("owner_zero_after", world.Bots.GetBotOwner(bot) == UUID.Zero);
                run.Flag("record_absent", BotDataOf(world.Bots, bot) is null);
                run.Num("records", BotDataCount(world.Bots));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("persistence_notified_this_bot",
                    world.Persistence.Removed.Count == 1 && world.Persistence.Removed[0] == bot);
                run.Flag("velocity_zeroed", botSp.Velocity == Vector3.Zero);
                run.Num("reset_move_calls", botSp.ResetMoveCalls);
                run.Num("kill_calls", KillCalls(world.Scene));
                run.Flag("owner_still_seated", world.Scene.GetScenePresence(owner) != null);
            }
            finally
            {
                world.Close();
            }
        }),

        // A caller with no permission (276-282, NPCModule.cs 482-486): nothing
        // runs. The NPC is still there, the record is still there, the move was
        // not stopped and persistence was not told.
        ("remove-other-caller", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                UUID stranger = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Velocity = new Vector3(3, 0, 0);
                Probe(() => world.Bots.RemoveBot(bot, stranger));
                run.Flag("npc_present", world.Scene.GetScenePresence(bot) != null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
                run.Flag("owner_matches_after", world.Bots.GetBotOwner(bot) == owner);
                run.Flag("record_present", BotDataOf(world.Bots, bot) != null);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("velocity_untouched", botSp.Velocity != Vector3.Zero);
                run.Num("reset_move_calls", botSp.ResetMoveCalls);
                run.Num("kill_calls", KillCalls(world.Scene));
            }
            finally
            {
                world.Close();
            }
        }),

        // The caller id equal to the bot's own id (NPCModule.cs 458-459): a bot
        // may remove itself, and the record goes with it.
        ("remove-self", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                Probe(() => world.Bots.RemoveBot(bot, bot));
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // A zero caller (NPCModule.cs 484): admitted, as it is for every NPC.
        ("remove-zero-caller", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                Probe(() => world.Bots.RemoveBot(bot, UUID.Zero));
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // An id the session does not hold (267-282): nothing runs, and the
        // scene's own presences are untouched — the gate is the session's, not
        // the scene's.
        ("remove-unknown", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                int before = world.Scene.Presences.Count;
                Probe(() => world.Bots.RemoveBot(UUID.Random(), owner));
                run.Num("presences_added", world.Scene.Presences.Count - before);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("owner_still_seated", world.Scene.GetScenePresence(owner) != null);
            }
            finally
            {
                world.Close();
            }
        }),

        // An NPC the session does not hold but the NPC module does: the bot
        // session's gate reads `m_bots` (267-282), not the module's `m_avatars`,
        // so a plain NPC is not removable through this door.
        ("remove-npc-not-a-bot", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID npc = UUID.Zero;
                Probe(() => npc = world.Npc.CreateNPC(
                    "Plain", "Npc", ScenarioPosition, owner, true, world.Scene,
                    new AvatarAppearance()));
                run.Flag("npc_seated", world.Scene.GetScenePresence(npc) != null);
                Probe(() => world.Bots.RemoveBot(npc, owner));
                run.Flag("npc_survives", world.Scene.GetScenePresence(npc) != null);
                run.Flag("is_bot", world.Bots.IsBot(npc));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // A bot whose NPC the module already closed. `DeleteNPC` removes from
        // `m_avatars` (NPCModule.cs 436-439) and leaves `m_bots`, so
        // `CheckPermissions`'s lookup at 456 misses and answers false at
        // 462-465; the `npcID == callerID` clause at 458 sits inside the found
        // branch, so even a zero caller is refused. `GetBotWithPermission`
        // (276-282) therefore answers null and `RemoveBot` returns at 561: the
        // record survives the remove aimed at it, and its owner still answers.
        ("remove-after-npc-door", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                run.Flag("npc_seated_before", world.Scene.GetScenePresence(bot) != null);
                bool deleted = false;
                Probe(() => deleted = world.Npc.DeleteNPC(bot, world.Scene));
                run.Flag("npc_door_deleted", deleted);
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("record_survives_the_npc_door", world.Bots.IsBot(bot));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                run.Flag("is_bot_after_owner_remove", world.Bots.IsBot(bot));
                run.Flag("owner_still_answers", world.Bots.GetBotOwner(bot) == owner);
                run.Num("records", BotDataCount(world.Bots));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                // The same remove with a zero caller, which the found branch's
                // own clause would admit (458) and the private overload's
                // `callerID.IsZero()` would admit (484): both sit behind the
                // lookup that missed, so the answer is the same refusal.
                Probe(() => world.Bots.RemoveBot(bot, UUID.Zero));
                run.Flag("is_bot_after_zero_caller_remove", world.Bots.IsBot(bot));
                run.Flag("owner_still_answers_after_zero", world.Bots.GetBotOwner(bot) == owner);
                run.Num("records_after_zero_caller_remove", BotDataCount(world.Bots));
                run.Num("persistence_notified_after_zero_caller_remove",
                    world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>The session fixture: the stack, the sources, the doubles and
    /// the senders, then one block per scenario.</summary>
    static string RenderSession(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("source Source/OpenSim.Framework/ColliderData.cs\n");
        text.Append("source Source/OpenSim.Framework/ChatTypeEnum.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog PhysicsActor CollisionEventUpdate SceneObjectPart SceneObjectGroup scriptEvents EventManager MainConsole ICommandConsole BotPersistenceManager IScriptModule IAvatarService AvatarData StubAvatarService StubConsole\n");
        text.Append("sender BotManager.CreateBot BotManager.RemoveBot BotManager.OutfitKey BotManager.IsBot BotManager.GetBotOwner BotManager.GetBotName BotManager.SaveOutfitToDatabase BotManager.RemoveRegion NPCModule.CreateNPC NPCModule.DeleteNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in SessionScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    public static string Escape(string text)
    {
        if (text == null)
            return "";
        var builder = new StringBuilder(text.Length);
        foreach (char ch in text)
        {
            switch (ch)
            {
                case '\\': builder.Append("\\\\"); break;
                case '\n': builder.Append("\\n"); break;
                case '\r': builder.Append("\\r"); break;
                case '\t': builder.Append("\\t"); break;
                default: builder.Append(ch); break;
            }
        }
        return builder.ToString();
    }
}