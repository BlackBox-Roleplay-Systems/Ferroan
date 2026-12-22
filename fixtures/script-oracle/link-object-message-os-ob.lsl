// Q371's os-owner-line section: the grant names owner A's key, so this
// script runs under whichever owner's prim it sits in.
default
{
    state_entry()
    {
        llSay(0, "ob entry");
        osMessageObject("00000000-0000-0000-0000-000003710005", "owner ds");
        llSay(0, "ob done");
    }
}
