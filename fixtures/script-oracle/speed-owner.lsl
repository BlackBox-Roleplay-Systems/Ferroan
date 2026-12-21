// Q533 (P4.G18.4): the owner call's cap - osSetOwnerSpeed(8.0) stores 4 on
// the script's part's owner (LSLSystemAPI.cs 12675). The owner-absent section
// runs this same source with an owner the region does not hold.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetOwnerSpeed(8.0);
        llSay(0, "after");
    }
}
