# Attachments oracle

Runs the pin's own types over the Q571b rows and writes the evidence under
`fixtures/attachments`: which `[Attachments]` section enables the module and
what the gate's input reads, the report formats `GetAttachmentsReport`
(`AttachmentsModule.cs` 223–251) writes, and every verdict the four console
commands give over a fixture scene. The stack is .NET 10 (no patch recorded,
see below), Nini 0.9.2.16 and OpenMetaverse 1.2.9; the first lines of every
file record the pin, the packages, the recording host's culture and the cited
sources. See [the fixture README](../../fixtures/attachments/README.md).

It is not part of `cargo xtask check`. Set `FERROAN_REF` to the absolute
reference root:

```sh
FERROAN_REF=/abs/path/to/reference-root cargo xtask attachments-oracle verify
FERROAN_REF=/abs/path/to/reference-root cargo xtask attachments-oracle generate
```

`generate` rewrites `fixtures/attachments/config.txt` and its `config-digest.txt`,
`fixtures/attachments/report.txt` and its `report-digest.txt`, and
`fixtures/attachments/commands.txt` and its `commands-digest.txt`; `verify`
regenerates all three into memory, compares each byte for byte, names the
first differing line, and then checks each digest. The run is reproducible:
two runs over the same pin write identical bytes. The fixtures record the
recording host's culture — the report's float rows are the culture's own
`ToString` answers and its name matching its own fold — and deliberately **no
runtime line**: no verdict here consults a runtime table, so a .NET 10 patch
change alters no byte and `verify` stays green across one, the same reasoning
[the npc oracle's](../npc-oracle/README.md) fixtures carry.

## The reference root needs no full clone

Like the npc oracle, this project has **no pin `ProjectReference`**: the pin's
`Directory.Build.props` would inject Nerdbank.GitVersioning tree-wide and a
depth-1 checkout would fail. `AttachmentsOracle.csproj` compiles one pin file
as a single one — `Source/OpenSim.Framework.Console/ConsoleDisplayList.cs`,
the table layout the report rows are printed by — and embeds the pin's shipped
`RegionServerDefaults.ini`, `config-include/Standalone.ini` and
`Avatar/Attachments/AttachmentsModule.cs` as resources, so the shipped
`[Attachments]` block, the shipped `[Modules] InventoryAccessModule` key, the
gate's warning line, the four registrations' strings, the three refusal texts,
the four interpolated success outputs' templates and every text the report
assembly writes run from the pin's own bytes and not from transcriptions. The
`RequireFerroanRef` target rejects a relative
root and fails the build when the root lacks `AttachmentsModule.cs` — a
relative value would resolve against the msbuild process directory rather than
this project's, so the build could read a checkout `xtask` never validated —
and `xtask` still checks that the root's
`OpenSim-Tranquillity` HEAD equals the `REFERENCES.md` pin and is clean before
it runs, and the program takes the 40-hex revision as an argument and rejects
anything else. The console list, the two inis and the module source stay under
their original licence in the reference tree; only their bytes enter this
assembly.

## What runs the pin and what is transcribed

The **config round** runs the pin's own Nini over every variant and reads the
section the way `AttachmentsModule.Initialise` (64–76) reads it:
`Configs["Attachments"]`, then `GetBoolean("Enabled", true)` and
`GetBoolean("WearReplacesAll", true)` when the section exists, and the else
branch's `Enabled = true` (74) when it does not. Nothing here is transcribed —
the reads, the exceptions and their messages are the pinned ones, and the
gate's warning line is the `LogWarning` literal the embedded
`AttachmentsModule.cs` holds at 119, read out of the pin's source and not
typed into the program. The round additionally records the gate's two inputs
from the pin's shipped files (`Standalone.ini` 22's quoted
`BasicInventoryAccessModule` and the master's absent key,
`BasicInventoryAccessModule.Initialise` 76–91 comparing the value to the
module's name) and the gate's warning text, which `RegionLoaded` (119) logs
when the scene holds no inventory-access module — typo included.

The **report round** runs the pinned `AttachmentPoint` enum — the enum lives in
the OpenMetaverse package, not the pin tree, and the fixture's overflow rows
prove its underlying type is a byte: `(AttachmentPoint)256` answers `Default`,
`300` answers `TailTip` (44), `200` answers itself. Every defined value's
`ToString` is recorded, the two duplicated values (`40` and `55`) recorded once
per member with the one name each resolves to, and the pin's own typos
(`LefHandRing1` 41, `HIndLeftFoot` 54) reproduced rather than corrected. The
fixture ids' `UUID.ToString` and `Vector3.ToString`, and the pin's
`ConsoleDisplayList` over the row sets both branches build, are the pinned
types' own answers. The assembled report text for the seven cases is built in
`Program.cs` from the cited lines (`HandleShowAttachmentsCommand` 179–221,
`GetAttachmentsReport` 223–251, `SceneGraph.GetScenePresence` 1027–1037 and
`ForEachRootScenePresence` 1449–1466) over the doubled fixture. What is
transcribed is the control flow and nothing else: the row order, the
Temporary/From Item branch, the total line before the table and the all-avatars
walk's child skip. Every text the assembly writes is read out of the embedded
source instead — the header's `Append` prefix, the eight `AddRow` keys in
source order and the `AppendFormat` total template, each anchor's occurrence
count checked and the keys mapped positionally the way the registrations' five
strings are — and so are the one-name rule's refusal text (183) and the
all-avatars header the walk prints before its first presence (214), out of
`HandleShowAttachmentsCommand`'s own body, whose `sb.Append` literal the
show-prefix reader takes the same way the report's prefix is taken.
Regenerating after that change left all three fixtures
byte-identical, which is the measure that the extraction reproduces the audited
transcription and that the positional mapping is the pin's own order; asking
the reader for seven keys instead of eight fails the run naming the eight it
found. Every format primitive the assembly uses is the pin's, not a
transcription. The presence-name fold is the pinned
`StringComparison.CurrentCultureIgnoreCase` itself.

The **command round** records the four registrations read out of their
`AddCommand` calls (`RegionLoaded` 123–150: module, words, shorthelp,
longhelp, descriptive help), each anchor's occurrence count checked and the
strings mapped positionally, and the sixteen cases over the fixture scene.
The scene calls carry no shared-flag argument, so their `shared=false` is the
`SceneBase` overload's default (531–593) — the one field inferred rather
than read. The handler
bodies — `HandleDebugAttachmentsLog` (160–171), `HandleDebugAttachmentsStatus`
(173–177), `HandleSetAutoGrantAttachPerms` (261–282) — are transcriptions of
the cited lines, because the pin's own cannot compile here without the scene's
whole dependency web; their texts are not. The three refusal texts are read
out of the bodies' own literals — the log and show handlers' plain `Output`
(164, 183) and the set handler's equal `SendConsoleOutput` pair (268, 275),
the count checked and the pair required to agree — and so are the four
interpolated success outputs (169, 175, 176, 281), read by a template reader
that converts each `$"…"` literal into an indexed format template, records
every hole's expression beside it and steps over the nested literals,
brackets and braces a hole may hold. The handler fills the holes by name from
its own runtime state — the session's debug level, the fixture scene name and
the validated value — so a pin move that edits a template's text, renames a
hole or changes their count fails the run instead of recording a stale text,
and a reordered pair still renders in the pin's order. The only
pinned runtime primitive the bodies use is `int.TryParse`, whose admitted and
refused texts are recorded per case. The extra-setting store
follows `Scene.StoreExtraSetting` (6776–6792) with the same-value skip, minus
`SaveExtra` and `TriggerExtraSettingChanged`, which persist and notify and have
no subscribers at this pin — the divergence is recorded in
[docs/found/Q571b.md](../../docs/found/Q571b.md). The header lines document the
region console's invoker UUID (`RegionConsoleModule.RunCommand` 125–126 appends
it, `HandleSetAutoGrantAttachPerms` 263 drops it) and that the verdicts are
over the words after the registered ones, the remote console having no invoker.

## Variants and cases

Sixteen config blocks: fourteen synthetic variants and the two shipped runs.
The synthetic ones tell apart the implementations a wrong port would have: a
missing section against a bare one; `Enabled` true, false, padded and upper-
cased, empty and garbage (the two `ArgumentException` throws, with Nini's own
message); `WearReplacesAll` false and garbage; the wear key's read when the
module is disabled — recorded `not-read` after an `Enabled` throw, because the
reads sit in sequence and the first failure ends them; a wrongly cased key and
a wrongly cased section, which miss Nini's exact-case reads; a disabled section
carrying both keys false. The two shipped runs record the stock region from the
pin's own bytes: the extracted `[Attachments]` block (`RegionServerDefaults.ini`
1128–1137, `Enabled` uncommented true, `WearReplacesAll` commented) and the
whole master, which carries no section.

Seven report cases: the all-avatars walk over four presences (two wearing, one
child agent, one root with none — the child skipped and the empty block still
printed), the named report in two spellings (the fixture's own casing and a
lower-cased first name against an upper-cased last), the named miss and the
named child (both the empty output the pin still sends), the one-name usage
rule (`cmd.Length != 2 && cmd.Length < 4` at 180) and a name pair with extras
past it, which the handler ignores as it reads only `cmd[2]` and `cmd[3]`.

Sixteen command cases in one session, so the debug level and the extra setting
carry across cases as they do at the pin: the status default and its extra-words
form, the log at one, two, garbage, negative, plus-signed, zero and no argument
(the last the usage rule), and the set at true, false, the same value again
(the store's skip), garbage, no value and the wrong case (the exact-case
refusal). Each records the console outputs, the level it left and the store it
left.