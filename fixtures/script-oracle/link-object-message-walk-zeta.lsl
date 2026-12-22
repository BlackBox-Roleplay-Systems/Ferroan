default
{
    state_entry()
    {
        llSay(101, "zeta entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(101, "zeta got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
