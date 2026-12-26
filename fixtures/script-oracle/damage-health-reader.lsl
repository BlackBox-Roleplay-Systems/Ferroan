default
{
    state_entry()
    {
        llSay(0, "target " + (string)((integer)llGetHealth("00000000-0000-0000-0000-000000005801")));
        llSay(0, "bad " + (string)((integer)llGetHealth("not-a-key")));
        llSay(0, "absent " + (string)((integer)llGetHealth("00000000-0000-0000-0000-000000005802")));
    }
    touch_start(integer number)
    {
        llSay(0, "touch " + (string)((integer)llGetHealth("00000000-0000-0000-0000-000000005801")));
    }
}
