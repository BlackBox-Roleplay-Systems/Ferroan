default
{
    state_entry()
    {
        llSay(0, "link_this");
        llSetLinkCamera(-4, <1.0,2.0,3.0>, <4.0,5.0,6.0>);
        llSay(0, "link_all_others");
        llSetLinkCamera(-2, <7.0,8.0,9.0>, <10.0,11.0,12.0>);
        llSay(0, "link_root");
        llSetLinkCamera(1, <13.0,14.0,15.0>, <16.0,17.0,18.0>);
        llSay(0, "link_second_child");
        llSetLinkCamera(3, <19.0,20.0,21.0>, <22.0,23.0,24.0>);
    }
}
