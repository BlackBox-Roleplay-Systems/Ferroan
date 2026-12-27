### The land console commands (P5.12a, Q703)

`land clear` and `land show` are `src/land_console.rs`, registered beside the
estate commands from `startup.rs` inside the arm that already holds the frame. The
registration site is the pin's: `LandManagementModule.RegisterCommands`
(`LandManagementModule.cs` 2698-2716) is called from `AddRegion` (181) on the scene
the land module was added to, unconditionally, so a region with no scene registers
neither command — the same window that leaves the estate words answering
`Invalid command`. The pin's own guard inside the handlers, `ConsoleScene is null ||
ConsoleScene == m_scene` (2720, 2740), has no counterpart here: `ferroan-log`'s
console holds no per-session scene, so every session is this region's and the guard
is always true.

`land clear` is registered through `Guard::register_console_prompt_command`, the
asking form, because it is the pin's `MainConsole.Instance.Prompt` (2722-2724) and
not a plain answer. The question is `ConsoleBase.Prompt`'s (142-151) over the
region's name, and its default is the `n` 2724 passes, which 148-149 answers an
empty line with. Every answer but a typed `y` takes the pin's `else` leg: the
comparison is `response.Equals("y", StringComparison.InvariantCultureIgnoreCase)`
(2726), which folds ASCII case and nothing else, and the pin's `Prompt` trims
nothing, so a line with white around it is not `y`. Ferroan's other four answers are
all a line that never arrived, and the pin has no fifth way to fail a prompt.

The handler then blocks. `HandleClearCommand` runs `Clear(true)` on the console's
own thread and prints `Cleared all parcels from {0}` (2728) only after it, and
`ferroan-log` dispatches a registered command on a `spawn_blocking` thread, which is
not a runtime worker, so `TerrainFrame::land_clear`'s `Pending::blocking_wait` is
safe there and is what keeps the line honest about a reset that has run and its two
queues handed over. The reset, the two queues and the viewer sends are
[ferroan-scene's](../../ferroan-scene/entries/land-console-q703.md); what arrives here
is the five fields the line is printed from.

Two of the handler's legs are Ferroan's own and not the pin's. The pin has no leg
where the read fails — its scene is beside the module — so a frame that cannot be
reached answers `land console: the region has no scene` and a scene that cannot
answer `land console: the region could not be read`, the way `estate console`
answers a read that cannot reach the scene. A scene holding no parcel map answers
`land console: the region holds no parcels` rather than claiming a clear, because
the pin's module always holds a land list and the window Ferroan leaves is the
shutdown's.

`land show` ports its two argument legs and not its two report legs. `args.Length
<= 2` (2741) is the summary leg; `ConsoleUtil.TryParseConsoleInt`
(`ConsoleUtil.cs` 182-193) never throws and its complaint carries the **raw** text,
not the trimmed one, so `ERROR: {0} is not a valid integer` is printed with what the
operator typed; and 2751-2757's `m_landList.TryGetValue` answers
`No parcel found with local ID {0}` for an id the region does not hold. The two
report legs — `AppendParcelsSummaryReport` (2770-2804), the `ConsoleDisplayTable`
over every parcel, and `AppendParcelReport` (2806-2878), the 45-row
`ConsoleDisplayList` — need the parcel's start and end points, which
`ferroan_scene`'s `Parcel` does not carry, the three OpenMetaverse enum spellings
(`ParcelFlags`, `LandingType`, `ParcelStatus`) with `Vector3.ToString`, and the six
prim counts; no recording at the pin gives any of them. Both legs therefore answer
with no line at all — the console writes nothing for an empty answer — and record
what they left at debug, below the level `ferroan-log` mirrors into the console, so
that the gap adds no line to an operator's scrollback either. That is a gap and not
an answer, and [docs/found/Q703.md](../../../docs/found/Q703.md) names it as the
item's proposed split.

The words each command is registered under are the pin's command strings already
split the way the pin's console splits a line: `ferroan-log` matches a command by
prefix and hands the handler the words after them, so `args[0]` here is the pin's
`args[2]` there, and the extra words 2748-2750 would ignore are ignored here too.
The two help trees are the pin's own text in the shape
`CommandConsole.ProcessTreeLevel` (545-589) writes from `AddCommand`'s arguments
(290-330) — `Module` the registration's category, `Shared` false, `HelpText` the
`help` argument, `LongHelp` the `longhelp` one and `Description` the
`descriptivehelp` one, with the pin's escaped `&lt;local-land-id&gt;` and its own
newline inside the second's description. They are read and not measured: no oracle
runs the pin's `AddCommand` and `ProcessTreeLevel`, which is the reason
`estate_console.rs` gives for the same two of its own.

The eight tests in `src/land_console.rs` carry the strings and the grammar and not
the reset: the question, the two output lines and the default, that only a typed `y`
confirms, the three argument legs and that words after the local id are ignored, and
the two help trees against the pin's text. The reset, the two queues, the sends and
the restart are witnessed in ferroan-scene, where the frame's own door is.

`tests/land_console_dispatch.rs` is the wiring between the two, in the shape
`tests/estate_console_dispatch.rs` (Q727) set: the registration, a live
`ferroan_log::Guard`, an HTTP session and the two commands typed at it. It witnesses
that each help tree is served exactly once and that the two registrations each carry
their own, that `land clear` asks the question over the name the registration
captured, that an `n` takes 2732's leg and a `y` reaches the frame, that a frame
holding no parcel map answers the refusal and warns rather than claiming a clear,
that `land show`'s summary leg serves no line, and that its bad-text, not-found and
extra-word legs serve 2748-2749, 2751-2757 and the ignored remainder. Its frame
holds no parcel map — `TerrainFrame::start_without_map` is the constructor an
integration test can reach — so the id the lookup answers for is the scene file's
and not this one's.