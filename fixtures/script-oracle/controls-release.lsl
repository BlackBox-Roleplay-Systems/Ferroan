// Q475 (P4.G9.1): the controls recording script, the release. The take
// registers, llReleaseControls ends it inside the same state_entry —
// the Control record goes, the registration goes, the grant bit ends
// and the granter zeroes with it — and the key read after answers
// the zero key. The fire after the release posts nothing.
default
{
    state_entry()
    {
        llSay(0, "key0 " + (string)llGetPermissionsKey());
        llTakeControls(0x00000001, TRUE, FALSE);
        llReleaseControls();
        llSay(0, "after-release");
        llSay(0, "key1 " + (string)llGetPermissionsKey());
    }
    control(key id, integer held, integer chg)
    {
        llSay(0, "control " + (string)id + " " + (string)held + " " + (string)chg);
    }
}
