// Q533 (P4.G18.4): Allow_osSetSpeed = true under the shipped ceiling.
// osSetSpeed runs - the section's one landed write - and the script then
// dies at osSetOwnerSpeed, which has no line of its own: the gate's
// per-function keys stay apart.
string AVATAR_A = "00000000-0000-0000-0000-000005330002";
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetSpeed(AVATAR_A, 2.5);
        llSay(0, "mid");
        osSetOwnerSpeed(2.5);
        llSay(0, "after");
    }
}
