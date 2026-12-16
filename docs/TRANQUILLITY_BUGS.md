# Tranquillity bugs

Bugs found in the C# reference while porting or testing Ferroan. Each one gets its own file under [tranquillity-bugs/](tranquillity-bugs/), so that a finding is not lost between a note, a fix in Tranquillity and a pin move; `cargo xtask docs bugs` prints them all.

## What happens to a bug

1. **Record it.** Whoever finds it, coder or maintainer, adds its own file under [tranquillity-bugs/](tranquillity-bugs/) and edits no other entry or this file: the C# file and the pinned revision, what goes wrong, and how it was seen (a fixture, a harness run, a viewer). The coder also puts one line in its item's `docs/found/<item>.md` file, as rule 8 of [WORK_QUEUE.md](../WORK_QUEUE.md) says.
2. **Decide what Ferroan does** ([AGENTS.md](../AGENTS.md) §1). If viewers or other servers depend on the behavior, Ferroan matches it until it is fixed upstream, and says so in the row. Otherwise Ferroan does what the fixed C# would do, and that choice is recorded as a decision in its own file under [docs/decisions/](decisions/). Ferroan never changes a protocol, schema or file format to work around a bug.
3. **Fix it upstream.** The fix goes to Tranquillity as its own C# change (D7: bug fixes go into both). The fix is written as C#, not copied from Ferroan's Rust ([PORTING.md](PORTING.md)). The row records the Tranquillity PR.
4. **Move the pin, then regenerate.** Once the fix is on the recorded reference branch (`develop`, or the maintainer's `dev-build` under D21), a pin move brings it in ([REFERENCES.md](REFERENCES.md)), and every oracle and fixture that touches the fixed code is regenerated against the fixed behavior. A fixture that captured the bug is replaced, not kept beside the new one. Ferroan code that matched the buggy behavior changes to match the fix in the same pin move, and the row moves to **Fixed** with the revision.

Open bugs, bugs fixed upstream and reclassified not-a-bug records are one file per entry under [tranquillity-bugs/](tranquillity-bugs/), each file named for its bug; a fixed bug's row carries its fix, the pin that brought it in and the regeneration.
