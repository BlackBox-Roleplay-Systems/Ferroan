# `fixtures/group-roles/roles.json`

A group's role list and its (role, member) pairs, as the pinned C# answered them. Written by `cargo xtask group-roles roles-generate` out of [tools/group-members-oracle](../../tools/group-members-oracle/README.md) at the pin [REFERENCES.md](../../docs/REFERENCES.md) records, and required byte for byte by `cargo xtask group-roles roles-verify`. [docs/testing/oracles/group-roles.md](../../docs/testing/oracles/group-roles.md) is the recording's own guide and says what each column witnesses; this file is the field guide to the document.

Nothing here is hand-edited and nothing here is a Ferroan output. A row that Ferroan disagrees with is a row the port is wrong about, or a divergence [docs/tranquillity-bugs/tb481-a-role-description-longer-than-its-one-length-byte.md](../../docs/tranquillity-bugs/tb481-a-role-description-longer-than-its-one-length-byte.md) names; it is not a row to adjust.

## The document

Seven top-level keys, in this order.

| key | what it holds |
| --- | --- |
| `tool` | the oracle's own name and the recording set, so a document copied between the two sets says which it is |
| `sources` | the pin projects the run built, each with the revision it was built at |
| `agent`, `session`, `group` | the three uuids every case names: the seated viewer, its session and the group whose roles are asked for |
| `role_cases` | the twenty-five cases, fourteen on the (371)/(372) door and eleven on the (373)/(374) |
| `revision` | the pin commit, stamped by the runner and refused by the tool if it is not the one `REFERENCES.md` records |

The uuids are drawn from one block so a reader can tell the three apart at a glance: the agent ends `0762`, the session `0763`, the group `0765`, the data door's request id `0769`, the pairs door's `0770`, member rows run up from `07700` and role rows from `07800`. Two doors share the group and differ in their request id, so a reply that echoed the wrong door's id cannot pass.

## One case

| key | present on | what it holds |
| --- | --- | --- |
| `case` | both | the name the run gave it, unique across the two doors and the one every failure message carries |
| `module` | both | whether a groups module was registered. `false` on the two rows that replay the pin's null-module returns, which send nothing |
| `in` | both | the request packet's whole datagram, hex, exactly as the harness fed it to `ProcessInPacket`. A replay decodes this rather than rebuilding the request, so the ids under test are the ones the pin saw |
| `roles` | the data door | the rows the stub answered, in the order it answered them: `role_id`, `name`, `title`, `description`, `powers` and `members` |
| `pairs` | the pairs door | the rows the stub answered, in the order it answered them: `role_id` and `member_id` |
| `calls` | both | every `IGroupsModule` member the handler reached, as `Name:uuid` strings. An empty array is a witness — it is what the two `module: false` rows hold, and what a pin move that made a handler reach another member would fill |
| `sent` | both | the packets the pin put on the wire, in order, each with `type`, `name`, `category`, `length`, `mtu` and `bytes` |

`powers` is a **decimal string** and not a number, because the packet's field is a `U64` and a JSON number cannot carry the whole width without losing the top bits: `wide-powers` holds `18446744073709551615`, `1099511627818` and `0`. `members` is a signed number and goes negative in `negative-members`, because the pin writes `(uint)d.Members` (12016) and a replay has to feed the same `int` to see the same reinterpretation.

Of the six `sent` keys, four are worth a reader's time:

- `name` is the packet class the pin serialised — `GroupRoleDataReply` or `GroupRoleMembersReply` — and the consuming test asserts it, so a handler that answered with a different packet fails rather than comparing bytes against the wrong shape.
- `category` is the `ThrottleOutPacketType` the send named, `4` (`Task`) on every row here, which is what puts the packet on the circuit's task outbox rather than its other three queues.
- `length` is the packet's own `Length` field and, for these two messages, **equals the byte count of `bytes`**: the template marks 372 and 374 `Unencoded` where 367 is `Zerocoded`, so there is no coding between the two. [fixtures/group-members/observations.json](../group-members/README.md)'s (367) rows are the opposite — 113 recorded against 89 on the wire — and a reader who expects that mismatch here will read this recording as broken.
- `bytes` is the datagram in hex, header included: the six-byte LLUDP header, the message id, and the message. `mtu` is the `LLUDPServer.MTU` the split rule reads, 1400.

## What the twenty-five cases are for

The two doors do not agree with each other and the recording is where that is witnessed rather than argued. `no-roles` holds a (372) with `RoleCount` zero, because 12021's send sits outside the loop at 12006; `no-pairs` holds **no packet at all**, because 12036's `while` never runs. `no-module-roles` and `no-module-pairs` hold the null module's two returns, which send nothing and are the region's answer rather than the circuit's. `zero-group-roles` and `zero-group-pairs` hold the same two shapes asked for a group with no rows at all, which is a different question from an empty list.

`null-title`, `empty-title` and `nul-title` hold the three spellings 12013's null test collapses into one answer; `long-title` and `long-name` hold the 255-byte cut the two 256-cap fields take; `wide-description` holds the most `Description`'s one length byte carries, 254 bytes, and stops there for the reason TB481 gives. `wide-powers` and `negative-members` hold the two fields whose C# type is wider or signed than the packet's.

`thirty-roles` crosses the (367)'s block of 25 in one packet with `RoleCount` thirty, which is the witness that neither count is a block size; `echoed-request-id-roles` and `echoed-request-id-pairs` hold a request id the harness chose rather than the default, so a reply that invented one fails. `one-pair`, `exactly-32`, `thirty-three`, `sixty-four`, `sixty-five` and `one-hundred-pairs` hold the 32-pair cut and its boundaries — 1087 bytes for a full block, 95 for the remainder — and every packet in a multi-packet case names the **whole** list, so `sixty-five` sends 1087, 1087 and 95 and all three say 65. `nil-member` holds a pair whose member is the nil uuid, which is what a stored principal the connector refuses narrows to.

## Regenerating

`cargo xtask group-roles roles-generate` overwrites this file and leaves `fixtures/group-members/observations.json` alone; the two are one tool's and not one file's, and a run that moved both would say the members changed when they did not. The runner refuses any pin but the one `REFERENCES.md` records, requires the task-owned clone at `.scratch/oracle-sources/OpenSim-Tranquillity` to be clean and at that revision, and stamps the revision into the document, so a manual `dotnet run` cannot write a fixture under a pin it was not built at.