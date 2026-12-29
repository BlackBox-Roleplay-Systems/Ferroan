default
{
    state_entry()
    {
        llSay(0, "before");
        osSetContentType("84400000-0000-4000-8000-000000000017", "application/x-ferroan-probe");
        llSay(0, "after");
    }
}
