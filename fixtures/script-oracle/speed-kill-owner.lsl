// Q533 (P4.G18.4): the shipped-stance kill of osSetOwnerSpeed - the
// Moderate threat test refuses under the default VeryLow ceiling.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetOwnerSpeed(2.5);
        llSay(0, "after");
    }
}
