default
{
    state_entry()
    {
        llSay(0, "link_all_children_first");
        llSetLinkCamera(-3, <41.0,42.0,43.0>, <44.0,45.0,46.0>);
        llSay(0, "link_set_last");
        llSetLinkCamera(-1, <51.0,52.0,53.0>, <54.0,55.0,56.0>);
    }
}
