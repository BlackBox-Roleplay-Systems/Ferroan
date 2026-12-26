default
{
    state_entry()
    {
        osSetHealRate("00000000-0000-0000-0000-000000005321", 50.0);
        llSay(0, "rate " + (string)((integer)osGetHealRate("00000000-0000-0000-0000-000000005321")));
        osSetHealRate("00000000-0000-0000-0000-000000005321", 250.0);
        llSay(0, "rate " + (string)((integer)osGetHealRate("00000000-0000-0000-0000-000000005321")));
        osSetHealRate("00000000-0000-0000-0000-000000005321", -5.0);
        llSay(0, "rate " + (string)((integer)osGetHealRate("00000000-0000-0000-0000-000000005321")));
    }
}
