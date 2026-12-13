string LSN()
{
    return (string)llGetListLength(llGetObjectAnimationNames()) + "/" + llDumpList2String(llGetObjectAnimationNames(), ",");
}

string START(string n)
{
    llStartObjectAnimation(n);
    return LSN();
}

string STOP(string n)
{
    llStopObjectAnimation(n);
    return LSN();
}

default
{
    state_entry()
    {
        llSay(0, "empty0 " + LSN());
        llSay(0, "start_walk " + START("Q477Walk"));
        llSay(0, "start_walk_again " + START("Q477Walk"));
        llSay(0, "start_sit " + START("Q477Sit"));
        llSay(0, "start_run " + START("Q477Run"));
        llSay(0, "stop_missing " + STOP("Q477Nope"));
        llSay(0, "stop_case_fold " + STOP("q477sit"));
        llSay(0, "start_hop " + START("Q477Hop"));
        llSay(0, "start_hexname " + START("3c59f7fe9dc847f98aafa9dd1fbc3bef"));
        llSay(0, "stop_hex_arg_is_key " + STOP("3c59f7fe9dc847f98aafa9dd1fbc3bef"));
        llSay(0, "stop_walk_by_uuid " + STOP("00000000-0000-0000-0000-0000477000a1"));
        llSay(0, "stop_hop_by_simple_uuid " + STOP("000000000000000000000000477000a4"));
        llSay(0, "stop_nil_uuid " + STOP("00000000-0000-0000-0000-000000000000"));
        llSay(0, "stop_run_by_name " + STOP("Q477Run"));
        llSay(0, "stop_hex_by_name_is_key " + STOP("3c59f7fe9dc847f98aafa9dd1fbc3bef"));
        llSay(0, "stop_hex_by_uuid " + STOP("00000000-0000-0000-0000-0000477000a5"));
        llSay(0, "stop_empty_when_nothing " + STOP(""));
        llSay(0, "stop_space_when_nothing " + STOP(" "));
        llSay(0, "stop_garbage " + STOP("not-a-uuid"));
    }
}
