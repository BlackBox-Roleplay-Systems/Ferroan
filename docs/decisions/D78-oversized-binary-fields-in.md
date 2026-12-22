# D78

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D78 | Oversized binary fields in a full prim update | Refuse the full block and report `object.update-field` when a binary payload exceeds its LLUDP length prefix (TB93). The 255-byte refusal is the full path only. The compressed path keeps the u16 texture-entry and texture-animation limits and still sends particles and extra parameters past that prefix | Preserves the texture, material, animation and particle data in the store. A viewer can only decode fields whose prefixes give their actual lengths. Recorded by Q65b. |
