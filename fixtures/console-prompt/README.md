# fixtures/console-prompt

The console's confirm-prompt channel at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, recorded by [tools/console-prompt-oracle](../../tools/console-prompt-oracle/README.md) and served by [crates/ferroan-log/src/console.rs](../../crates/ferroan-log/src/console.rs). `cargo xtask console-prompt generate` writes `observations.json` and its `digest.txt`; `cargo xtask console-prompt verify` rebuilds the recording and fails when a byte differs. The Linux live workflow runs `verify`. The commands do not start a region or the live harness, and `cargo xtask check` does not build the oracle.

The recording is the pin's own console, not a Ferroan round trip: `RemoteConsole`, `ConsoleBase.Prompt` and `CommandConsole`'s prompt loop, compiled from the pinned tree and driven through the four HTTP forms with a test command as the caller. `land clear` itself is Q703's and is not here.

## What each case holds

`observations.json` is `revision` plus five `cases`. Each case carries the `question` and `default` its caller prompts with — `LandManagementModule.cs` 2723–2724's, with the region name `RefreshPrompt` (`OpenSim.cs` 826–847) puts where the template's `\R` was — the `posts` the case drove with the reply triple Robust writes, the `lines` the question channel produced, and the `answer` the handler received.

| case | what it proves |
| --- | --- |
| `the-question-line-and-the-y-answer` | The question line as the session reads it: `Prompt="true" Command="false" Input="false"`, level empty, text `… (y or n) [n]: ` with the trailing space `ConsoleBase.cs` 146 formats and `Output` keeps untrimmed (`RemoteConsole.cs` 235). The answer `y` is echoed as `Input="true"` at 309 and reaches the handler, which confirms it. |
| `the-default-on-an-empty-answer` | An empty answer echoes the empty input line the pin writes at 309 and takes the default: `ConsoleBase.cs` 147–148 replaces the empty result with `n`, so the handler receives `n` and aborts. |
| `an-ordinary-command-while-a-question-is-open` | A command posted while a question is open *is* the answer and is not resolved: `RemoteConsole.cs` 312 tests `isCommand`, which a question's `ReadLine` was called with false at 276. The recorded answer is `show fixture`, and the scrollback holds no line from the command it spells. |
| `a-second-session-answers` | `m_InputData` and `m_DataEvent` are fields of the console and not of a `ConsoleConnection` (116–125), so a session that never asked answers the open question; 109–115 names the race and leaves it. The answer `Y` is confirmed, which also carries the text through `InvariantCultureIgnoreCase` at 2726. |
| `the-asking-session-closes-while-a-question-is-open` | `HandleHttpCloseSession` (464–509) removes the connection and touches no console state, so the question stays open: the closed session's own post is refused `404 text/plain` with no body, as `SessionCommand` refuses an unknown id at 541–546, and the window holds the question line and nothing else. `DoExpire` (362–385) ends at the same two statements, so an expiry leaves it open the same way. |

`answer` is `null` in the last case: nothing answered it.

One value in a recorded body is a token and not the pin's: every `<SessionID>` reads `<session>`. `HandleHttpStartSession` assigns it with `UUID.Random()` (`RemoteConsole.cs` 417), so it is a different id on every run and a recording that kept it could never verify twice; AGENTS.md section 4 has a fixture's session ids replaced. The element, its position and the rest of the `/StartSession/` reply are recorded as the pin wrote them, and `crates/ferroan-log/tests/console_prompt.rs` compares that reply's body no further than the presence of `<SessionID>` and `<HelpTree>`, because Ferroan assigns its own id.

## What the two sides agree on, and the one field they do not

`crates/ferroan-log/tests/console_prompt.rs` drives Ferroan's console over a real listener through the same five cases and compares every line's `Prompt`, `Command`, `Input` and text, and every form's status, content type and body. The `number` attribute is recorded as evidence and not compared: the pin's counter starts at the loop's first command prompt and echoes a dispatched command as input at 309, while Ferroan pushes a prompt when a session opens and echoes only `show version`, so the two do not start together. Both sides' numbers must increase.

The one field that differs is `level`. The pin writes `String.Empty` for every `Output` (`RemoteConsole.cs` 224–225, 270 and 276) and the recording holds it; Ferroan's command handler output carries `Info`, a divergence that predates this item and that `crates/ferroan-region/src/status.rs` 1701 holds for `monitor report`. The test compares the level where the two can agree — the question line and the answer echo, both empty on both sides — and asserts each side's own value for the handler's line.

The caller writes one output line, carrying the answer verbatim and the decision 2726 makes on it, because that is what both sides can produce: a Ferroan console handler returns one string and `run_command` writes it as one scrollback line, where a pin handler may call `Output` as many times as it likes. Its text carries no character `xml_escape` (`console.rs` 573–585) or `CreateTextNode` escapes, so the recorded text is the text on the wire; the oracle reads it back with `InnerText`, which is what the session's parser sees.

Three ends have no pin counterpart and are not in the recording, because the pin leaves them waiting: a session that closes or expires with a question open is above, but a wait nobody ends (`ReadLine` 281 has no deadline) and the server stopping have none. Ferroan bounds and releases both — `console.prompt-wait` and `Guard`'s drop — and its own tests carry them, along with `console.answer-bytes` and `console.prompt-open`.
