// Q509a (P4.G12.12b). The script the caller names. `n` is a global, so
// a reset clears it and the entry counts from 1 again, while a stop and
// a start leave it: the figure below is what tells a restart from a
// re-entry. It speaks on channel 1, away from the caller's answers.

integer n;

default
{
    state_entry()
    {
        n = n + 1;
        llSay(1, "up " + (string)n);
    }
}