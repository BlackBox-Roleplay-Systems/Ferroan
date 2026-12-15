// Q533 (P4.G18.4): the owner call's passthrough - the cap is the only
// transform and it does not touch what is under it.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetOwnerSpeed(-1.25);
        llSay(0, "after");
    }
}
