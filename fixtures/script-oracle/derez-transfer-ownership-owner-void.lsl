default
{
    state_entry()
    {
        llSay(0, "owner_void_before");
        llDerezObject((key)"00000000-0000-0000-0000-000000004520");
        llSay(0, "owner_void_after");
    }
}
