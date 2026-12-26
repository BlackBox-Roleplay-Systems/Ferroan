# The socket-hold sample behind the read-loop change

`form_compare::post_body` used to read every reply to end of stream. The pin's
GridServer answers a `Connection: close` request and then holds the socket about
two seconds before closing it, so a client that waits for end of stream timed the
server's teardown and not its fetch: the 10,000-item inventory tree compare needed
over an hour for a measurement that takes about a minute now. This directory holds
the instrument and one sample of what it measured, committed because the figure
the change rests on was otherwise only in a gitignored directory.

| file | what it is |
| --- | --- |
| `post-body-probe.rs` | the instrument — a standalone reproduction of the exchange, compiled with `rustc` and run against a server the live harness already started. Nothing in the workspace builds it and no test reads it. |
| `csharp-end-of-stream-sample.txt` | one sample — 149 sequential calls to the C# side, each read to end of stream. |

## What the sample shows

Every one of the 149 calls took between 2.0009 s and 2.0087 s, mean 2.0024 s.
From this directory:

    awk '{print $NF}' csharp-end-of-stream-sample.txt | tr -d 's' | sort -n | sed -n '1p;$p'
    awk '{print $NF}' csharp-end-of-stream-sample.txt | tr -d 's' | awk '{s+=$1} END {printf "%.4f\n", s/NR}'

The columns are the instrument's own `println!` and are defined by it: call
number, kind, status, bytes received, elapsed. The sample is the skeleton call
and the first 148 folder reads of the 281 the compare posts, and it carries no
`TOTAL` line because the run was stopped once the pattern was established.

## What the sample does not show

It does not show how long the server took to answer, only how long the client took
to see end of stream; the instrument prints that split to stderr and this sample
is stdout only. The contrast is in the comparison's own runs, which a reviewer can
re-run: the same 281 calls take well under a second on the C# side with a client
that stops at the declared body, and 9.4 minutes with one that does not.

## What is needed to re-run it

A server of either side listening on a port, and the 281 request bodies the
compare posts, one per line as `kind|label|body`. The bodies are a pure function
of `inventory_tree`'s constants and the command does not write them out, so they
are not committed here. `REPRO_VARIANT` selects the request's headers and the
sample does not record which it used; the instrument's default is the one the
harness sends. The sample records no host and no port, so nothing in it needs
sanitising.

## What the change is held to instead

The condition the change rests on is not this figure but the rule that a client
must not wait for a server's teardown to read a complete reply, and that rule is
committed and gated. In `xtask/src/form_compare.rs`,
`a_complete_reply_is_read_without_waiting_for_end_of_stream` reddens if the read
loop goes back to end of stream, and
`a_reply_that_declares_the_length_twice_is_read_to_end_of_stream` reddens if it
takes the first of two `Content-Length` declarations instead of leaving the reply
to `parse_response`. The figure here is the reason the rule was worth having, and
the rule is what the tests hold.