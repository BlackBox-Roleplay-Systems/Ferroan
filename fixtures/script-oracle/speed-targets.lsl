// Q533 (P4.G18.4): the targeted call's argument rules. A takes 2.5
// and then 8.0 - osSetSpeed has no cap, so the last write stands as
// the number it is; B takes -1.5; the unparseable text and the absent
// id are the two silent returns. The speeds are read off the
// presences after the run.
string AVATAR_A = "00000000-0000-0000-0000-000005330002";
string AVATAR_B = "00000000-0000-0000-0000-000005330003";
string ABSENT = "00000000-0000-0000-0000-000005330004";

default
{
    state_entry()
    {
        llSay(0, "before");
        osSetSpeed(AVATAR_A, 2.5);
        osSetSpeed(AVATAR_B, -1.5);
        osSetSpeed("not a key", 3.5);
        osSetSpeed(ABSENT, 4.5);
        osSetSpeed(AVATAR_A, 8.0);
        llSay(0, "after");
    }
}
