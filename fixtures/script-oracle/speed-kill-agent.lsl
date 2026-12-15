// Q533 (P4.G18.4): the shipped-stance kill of osSetSpeed - the
// Moderate threat test refuses under the default VeryLow ceiling,
// the stop's shout carries the gate's text and the asset, and
// "after" is never said.
string AVATAR_A = "00000000-0000-0000-0000-000005330002";
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetSpeed(AVATAR_A, 2.5);
        llSay(0, "after");
    }
}
