default
{
    state_entry()
    {
        llSay(0, "health " + (string)((integer)osGetHealth("00000000-0000-0000-0000-000000005321")));
        llSay(0, "health " + (string)((integer)osGetHealth("00000000-0000-0000-0000-000000005322")));
        llSay(0, "health " + (string)((integer)osGetHealth("not-a-uuid")));
        llSay(0, "health " + (string)((integer)osGetHealth("00000000-0000-0000-0000-000000000000")));
        llSay(0, "rate " + (string)((integer)osGetHealRate("00000000-0000-0000-0000-000000005321")));
        llSay(0, "rate " + (string)((integer)osGetHealRate("00000000-0000-0000-0000-000000005322")));
        llSay(0, "rate " + (string)((integer)osGetHealRate("not-a-uuid")));
    }
}
