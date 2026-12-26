// Q371's link-message cases: the sender's state_entry fires them in order.
default
{
    state_entry()
    {
        llSay(0, "sender entry");
        llSay(0, "fire this LINK_THIS 301");
        llMessageLinked(LINK_THIS, 301, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire others LINK_ALL_OTHERS 302");
        llMessageLinked(LINK_ALL_OTHERS, 302, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire children LINK_ALL_CHILDREN 303");
        llMessageLinked(LINK_ALL_CHILDREN, 303, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire set LINK_SET 304");
        llMessageLinked(LINK_SET, 304, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "sender fired");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(0, "sender got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
