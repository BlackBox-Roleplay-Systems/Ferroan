string NUM(list d)
{
    return "n" + (string)llGetListLength(d) + " i" + (string)llList2Integer(d, 0);
}

string NUM3(list d)
{
    return "n" + (string)llGetListLength(d)
         + " i" + (string)llList2Integer(d, 0)
         + " i" + (string)llList2Integer(d, 1)
         + " i" + (string)llList2Integer(d, 2);
}

string TIME(list d)
{
    float f = llList2Float(d, 0);
    string w = "zero";
    if (f > 0.0) w = "positive";
    else if (f < 0.0) w = "negative";
    return "n" + (string)llGetListLength(d) + " v" + w;
}

string USED(list d)
{
    integer i = llList2Integer(d, 0);
    string w = "zero";
    if (i > 0) w = "positive";
    else if (i < 0) w = "negative";
    return "n" + (string)llGetListLength(d) + " v" + w;
}

default
{
    state_entry()
    {
        llSay(0, "acc_running_count " + NUM(llGetObjectDetails((key)"00000000-0000-0000-0000-000000008888", [9])));
        llSay(0, "acc_total_count " + NUM(llGetObjectDetails((key)"00000000-0000-0000-0000-000000008888", [10])));
        llSay(0, "acc_script_memory " + NUM(llGetObjectDetails((key)"00000000-0000-0000-0000-000000008888", [11])));
        llSay(0, "acc_counts " + NUM3(llGetObjectDetails((key)"00000000-0000-0000-0000-000000008888", [9, 10, 11])));
        llSay(0, "acc_script_time " + TIME(llGetObjectDetails((key)"00000000-0000-0000-0000-000000008888", [12])));
        llSay(0, "acc_memory_used " + USED(llGetObjectDetails((key)"00000000-0000-0000-0000-000000008888", [10001])));
    }
}
