default
{
    state_entry()
    {
        osSetHealth("00000000-0000-0000-0000-000000005321", 250.0);
        llSay(0, "set-health-rise-called");
    }
}
