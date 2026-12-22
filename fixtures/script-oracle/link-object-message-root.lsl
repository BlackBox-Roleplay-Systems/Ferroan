// Q371's link-message cases: the sender's state_entry fires them in order.
default
{
    state_entry()
    {
        llSay(0, "sender entry");
        llSay(0, "fire this LINK_THIS 101");
        llMessageLinked(LINK_THIS, 101, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire set LINK_SET 102");
        llMessageLinked(LINK_SET, 102, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire others LINK_ALL_OTHERS 103");
        llMessageLinked(LINK_ALL_OTHERS, 103, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire children LINK_ALL_CHILDREN 104");
        llMessageLinked(LINK_ALL_CHILDREN, 104, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire zero 0 105");
        llMessageLinked(0, 105, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire rootlink LINK_ROOT 106");
        llMessageLinked(LINK_ROOT, 106, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire link2 2 107");
        llMessageLinked(2, 107, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire link3 3 108");
        llMessageLinked(3, 108, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire past 4 109");
        llMessageLinked(4, 109, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire unknown -5 110");
        llMessageLinked(-5, 110, "s", "00000000-0000-0000-0000-00000371c001");
        llSay(0, "fire nullkey 2 111");
        llMessageLinked(2, 111, "text", NULL_KEY);
        llSay(0, "fire emptys 2 112");
        llMessageLinked(2, 112, "", NULL_KEY);
        llSay(0, "fire order1 2 201");
        llMessageLinked(2, 201, "first", NULL_KEY);
        llSay(0, "fire order2 2 202");
        llMessageLinked(2, 202, "second", NULL_KEY);
        llSay(0, "sender fired");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(0, "sender got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
