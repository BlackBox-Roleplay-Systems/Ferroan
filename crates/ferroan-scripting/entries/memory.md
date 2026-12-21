### Memory

The script thread runs the memory account. Ordinary evaluation and `run_script` install those functions, and `ll.GetMemoryLimit` is 131072, an LSL integer in an LSL script. The mailbox holds one command and the source is copied only after that slot is free. An uncaught allocation stops the script. Separate calls read the account on that thread: the default limit is 128 KiB, only that `ll.SetMemoryLimit` succeeds, and two scripts from one image account memory apart.
