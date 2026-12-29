default
{
    state_entry()
    {
        osCauseHealing("00000000-0000-0000-0000-000000005321", -1000.0);
        llSay(0, "healing-floor-called");
    }
}
