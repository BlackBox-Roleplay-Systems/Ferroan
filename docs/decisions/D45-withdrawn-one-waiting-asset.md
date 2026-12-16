# D45

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D45 | Withdrawn. One waiting asset upload per agent | Recorded by QR3 and withdrawn by QR17. A second NewFileAgentInventory used to remove that agent's previous uploader path. Firestorm and the Linden viewer keep the uploader URL from the mesh fee request and POST it later, so a texture, sound or snapshot upload in between must leave that path in place. Each offered path now stays until it is used or its 120 second timer fires, within `region.pending-uploads`. While that agent's bytes are being stored, a new offer answers `Uploader busy processing previous request`, and another agent can still be offered a path. Past 128 waiting uploads an offer answers `uploader limit reached` | Withdrawn by QR17 |
