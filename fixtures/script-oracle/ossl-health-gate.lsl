default
{
    state_entry()
    {
        osSetHealRate("00000000-0000-0000-0000-000000005321", 50.0);
        llSay(0, "gate-not-reached");
    }
}
