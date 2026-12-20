default
{
    state_entry()
    {
        llSay(0, "own_void_before");
        llDerezObject((key)"00000000-0000-0000-0000-000000004514");
        llSay(0, "own_void_after");
    }
}
