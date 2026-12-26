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
        llSay(0, "mouselook_off");
        llForceMouselook(0);
        llSay(0, "control_scale");
        llSetScale(<2.0,2.0,2.0>);
        llSay(0, "entry_done");
    }
    changed(integer mask)
    {
        llSay(0, "changed " + (string)mask);
    }
}
