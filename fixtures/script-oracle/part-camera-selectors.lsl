default
{
    state_entry()
    {
        llSay(0, "link_set");
        llSetLinkCamera(-1, <1.0,2.0,3.0>, <4.0,5.0,6.0>);
        llSay(0, "link_all_children");
        llSetLinkCamera(-3, <7.0,8.0,9.0>, <10.0,11.0,12.0>);
        llSay(0, "link_past_the_count");
        llSetLinkCamera(9, <90.0,90.0,90.0>, <91.0,91.0,91.0>);
        llSay(0, "link_unknown_negative");
        llSetLinkCamera(-9, <80.0,80.0,80.0>, <81.0,81.0,81.0>);
    }
}
