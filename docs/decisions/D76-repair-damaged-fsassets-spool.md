# D76

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D76 | Repair damaged FSAssets spool content | A viewer can fetch the good base copy while damaged bytes are in the spool (TB91). A repeat store replaces the damaged spool before publishing metadata. A fetch keeps Pin8's whole-object exception because sanitizing object XML can change its hash. A repeat store has the original object and can compare the spool with its sanitized bytes. | Recorded by QR14. The file oracle compares the damaged-spool case directly. |
