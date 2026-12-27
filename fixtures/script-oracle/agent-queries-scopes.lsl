string dump(list l)
{
    return "[" + llDumpList2String(l, "|") + "]";
}

default
{
    state_entry()
    {
        llSay(0, "list_region " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_parcel " + dump(iwGetAgentList(1, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_parcel_owner " + dump(iwGetAgentList(2, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_parcel_excludenpc " + dump(iwGetAgentList(67108865, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_parcel_owner_excludenpc " + dump(iwGetAgentList(67108866, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_box_inside " + dump(iwGetAgentList(4, <35.0, 35.0, 0.0>, <55.0, 55.0, 0.0>, [])));
        llSay(0, "list_box_outside " + dump(iwGetAgentList(4, <200.0, 200.0, 0.0>, <230.0, 230.0, 0.0>, [])));
        llSay(0, "list_box_one_corner_zero " + dump(iwGetAgentList(4, ZERO_VECTOR, <230.0, 230.0, 0.0>, [])));
        llSay(0, "list_box_reversed " + dump(iwGetAgentList(4, <55.0, 55.0, 0.0>, <35.0, 35.0, 0.0>, [])));
        llSay(0, "list_invalid_scope_six " + dump(iwGetAgentList(6, <35.0, 35.0, 0.0>, <55.0, 55.0, 0.0>, [OBJECT_NAME])));
    }
}
