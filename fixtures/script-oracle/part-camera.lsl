default
{
    state_entry()
    {
        llSay(0, "eye_offset");
        llSetCameraEyeOffset(<1.5,2.5,3.5>);
        llSay(0, "at_offset");
        llSetCameraAtOffset(<4.5,5.5,6.5>);
        llSay(0, "mouselook");
        llForceMouselook(1);
        llSay(0, "entry_done");
    }
}
