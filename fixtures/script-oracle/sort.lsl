string F(float f)
{
    if (f != f) return "nan";
    string s = "+";
    if (f < 0.0)
    {
        s = "-";
        f = -f;
    }
    else if (f == 0.0)
    {
        if (llAtan2(0.0, f) > 1.0) s = "-";
        return s + "0";
    }
    if (f - f != 0.0) return s + "inf";
    integer e = 0;
    while (f >= 2.0)
    {
        f = f / 2.0;
        e = e + 1;
    }
    while (f < 1.0)
    {
        f = f * 2.0;
        e = e - 1;
    }
    return s + (string)((integer)(f * 8388608.0)) + "p" + (string)(e - 23);
}

string V(vector v)
{
    return "<" + F(v.x) + "," + F(v.y) + "," + F(v.z) + ">";
}

string Q(rotation q)
{
    return "<" + F(q.x) + "," + F(q.y) + "," + F(q.z) + "," + F(q.s) + ">";
}

string R(list l)
{
    integer n = llGetListLength(l);
    string s = (string)n;
    integer i = 0;
    integer t = 0;
    while (i < n)
    {
        t = llGetListEntryType(l, i);
        s = s + "|" + (string)t + ":";
        if (t == 1) s = s + (string)llList2Integer(l, i);
        else if (t == 2) s = s + F(llList2Float(l, i));
        else if (t == 5) s = s + V(llList2Vector(l, i));
        else if (t == 6) s = s + Q(llList2Rot(l, i));
        else s = s + llList2String(l, i);
        i = i + 1;
    }
    return s;
}

default
{
    state_entry()
    {
        llSay(0, "sort_empty " + R(llListSort([], 1, 1)));
        llSay(0, "sort_one " + R(llListSort([7], 1, 1)));
        llSay(0, "sort_stride_zero_is_one " + R(llListSort([3,1,2], 0, 1)));
        llSay(0, "sort_stride_negative_is_one " + R(llListSort([3,1,2], -3, 1)));
        llSay(0, "sort_stride_wider_than_source " + R(llListSort([1,2,3], 7, 1)));
        llSay(0, "sort_ints_ascending_1 " + R(llListSort([3,1,2], 1, 1)));
        llSay(0, "sort_ints_ascending_2 " + R(llListSort([3,1,2], 1, 2)));
        llSay(0, "sort_ints_ascending_negative " + R(llListSort([3,1,2], 1, -1)));
        llSay(0, "sort_ints_descending_0 " + R(llListSort([3,1,2], 1, 0)));
        llSay(0, "sort_mixed_ascending_1 " + R(llListSort([1,"a",2,"b",3], 1, 1)));
        llSay(0, "sort_mixed_ascending_2 " + R(llListSort([1,"a",2,"b",3], 1, 2)));
        llSay(0, "sort_mixed_descending " + R(llListSort([1,"a",2,"b",3], 1, 0)));
        llSay(0, "sort_numeric_strings " + R(llListSort(["10","9","100","1"], 1, 1)));
        llSay(0, "sort_grouped_number " + R(llListSort(["1,000","999","abc","10"], 1, 1)));
        llSay(0, "sort_words_ordinal " + R(llListSort(["beta","alpha","Gamma","Alpha"], 1, 1)));
        llSay(0, "sort_floats_and_ints " + R(llListSort([2.5,1,0.5,3,-1.5], 1, 1)));
        llSay(0, "sort_float_text_scientific " + R(llListSort([(float)"0.00001","0x"], 1, 1)));
        llSay(0, "sort_float_text_scientific_reversed " + R(llListSort(["0x",(float)"0.00001"], 1, 1)));
        llSay(0, "sort_float_text_parses_both " + R(llListSort([(float)"0.00001","1E-05"], 1, 1)));
        llSay(0, "sort_pairs_ascending " + R(llListSort([3,"c",1,"a",2,"b"], 2, 1)));
        llSay(0, "sort_pairs_descending " + R(llListSort([3,"c",1,"a",2,"b"], 2, 0)));
        llSay(0, "sort_ragged_tail_dropped " + R(llListSort([7,3,9,1,5,2,8], 2, 1)));
        llSay(0, "sort_ragged_tail_kept_when_stride_is_one " + R(llListSort([7,3,9,1,5,2,8], 1, 1)));
        llSay(0, "sort_equal_keys " + R(llListSort([5,"p0",5,"p1",5,"p2",5,"p3",5,"p4",5,"p5",5,"p6",5,"p7",5,"p8",5,"p9",5,"p10",5,"p11",5,"p12",5,"p13",5,"p14",5,"p15",5,"p16",5,"p17"], 2, 1)));
        llSay(0, "sort_equal_keys_descending " + R(llListSort([5,"p0",5,"p1",5,"p2",5,"p3",5,"p4",5,"p5",5,"p6",5,"p7",5,"p8",5,"p9",5,"p10",5,"p11",5,"p12",5,"p13",5,"p14",5,"p15",5,"p16",5,"p17"], 2, 0)));
        llSay(0, "sort_sixteen_equal_keys " + R(llListSort([5,"p0",5,"p1",5,"p2",5,"p3",5,"p4",5,"p5",5,"p6",5,"p7",5,"p8",5,"p9",5,"p10",5,"p11",5,"p12",5,"p13",5,"p14",5,"p15"], 2, 1)));
        llSay(0, "sort_forty_equal_keys " + R(llListSort([5,"p0",5,"p1",5,"p2",5,"p3",5,"p4",5,"p5",5,"p6",5,"p7",5,"p8",5,"p9",5,"p10",5,"p11",5,"p12",5,"p13",5,"p14",5,"p15",5,"p16",5,"p17",5,"p18",5,"p19",5,"p20",5,"p21",5,"p22",5,"p23",5,"p24",5,"p25",5,"p26",5,"p27",5,"p28",5,"p29",5,"p30",5,"p31",5,"p32",5,"p33",5,"p34",5,"p35",5,"p36",5,"p37",5,"p38",5,"p39"], 2, 1)));
        llSay(0, "sort_forty_equal_keys_descending " + R(llListSort([5,"p0",5,"p1",5,"p2",5,"p3",5,"p4",5,"p5",5,"p6",5,"p7",5,"p8",5,"p9",5,"p10",5,"p11",5,"p12",5,"p13",5,"p14",5,"p15",5,"p16",5,"p17",5,"p18",5,"p19",5,"p20",5,"p21",5,"p22",5,"p23",5,"p24",5,"p25",5,"p26",5,"p27",5,"p28",5,"p29",5,"p30",5,"p31",5,"p32",5,"p33",5,"p34",5,"p35",5,"p36",5,"p37",5,"p38",5,"p39"], 2, 0)));
        llSay(0, "sort_branch_mix " + R(llListSort(["10","9","abc","10","9","abc","10","9","abc","10","9","abc","10","9","abc","10","9","abc"], 1, 1)));
        llSay(0, "sort_branch_mix_descending " + R(llListSort(["10","9","abc","10","9","abc","10","9","abc","10","9","abc","10","9","abc","10","9","abc"], 1, 0)));
        llSay(0, "sort_width_past_the_significand " + R(llListSort(["33554433","33554432","33554433","33554432","33554433","33554432","33554433","33554432","33554433","33554432","33554433","33554432","33554433","33554432","33554433","33554432","33554433","33554432"], 1, 1)));
        llSay(0, "sort_nan_key_sorts_first " + R(llListSort(["5","NaN","3","NaN"], 1, 1)));
        llSay(0, "strided_ragged_length_unchanged " + R(llListSortStrided([1,2,3,4,5], 2, 1, 1)));
        llSay(0, "strided_ragged_length_unchanged_via_phlox " + R(llSortListStrided([1,2,3,4,5], 2, 1, 1)));
        llSay(0, "strided_index_at_the_stride " + R(llListSortStrided([1,2,3,4,5,6], 3, 3, 1)));
        llSay(0, "strided_index_at_the_stride_via_phlox " + R(llSortListStrided([1,2,3,4,5,6], 3, 3, 1)));
        llSay(0, "strided_index_past_negative_stride " + R(llListSortStrided([1,2,3,4,5,6], 3, -4, 1)));
        llSay(0, "strided_index_past_negative_stride_via_phlox " + R(llSortListStrided([1,2,3,4,5,6], 3, -4, 1)));
        llSay(0, "strided_stride_zero_delegates " + R(llListSortStrided([3,1,2], 0, 0, 1)));
        llSay(0, "strided_stride_zero_delegates_via_phlox " + R(llSortListStrided([3,1,2], 0, 0, 1)));
        llSay(0, "strided_stride_negative_delegates " + R(llListSortStrided([3,1,2], -3, -1, 1)));
        llSay(0, "strided_stride_negative_delegates_via_phlox " + R(llSortListStrided([3,1,2], -3, -1, 1)));
        llSay(0, "strided_index_negative_counts_from_the_end " + R(llListSortStrided([2,"c",3,"b",1,"a"], 2, -1, 1)));
        llSay(0, "strided_index_negative_counts_from_the_end_via_phlox " + R(llSortListStrided([2,"c",3,"b",1,"a"], 2, -1, 1)));
        llSay(0, "strided_index_zero_ascending_2 " + R(llListSortStrided([3,"c",1,"a",2,"b"], 2, 0, 2)));
        llSay(0, "strided_index_zero_ascending_2_via_phlox " + R(llSortListStrided([3,"c",1,"a",2,"b"], 2, 0, 2)));
        llSay(0, "strided_index_zero_ascending_0 " + R(llListSortStrided([3,"c",1,"a",2,"b"], 2, 0, 0)));
        llSay(0, "strided_index_zero_ascending_0_via_phlox " + R(llSortListStrided([3,"c",1,"a",2,"b"], 2, 0, 0)));
        llSay(0, "strided_ascending_1 " + R(llListSortStrided([3,"c",1,"a",2,"b"], 2, 1, 1)));
        llSay(0, "strided_ascending_1_via_phlox " + R(llSortListStrided([3,"c",1,"a",2,"b"], 2, 1, 1)));
        llSay(0, "strided_ascending_2 " + R(llListSortStrided([3,"c",1,"a",2,"b"], 2, 1, 2)));
        llSay(0, "strided_ascending_2_via_phlox " + R(llSortListStrided([3,"c",1,"a",2,"b"], 2, 1, 2)));
        llSay(0, "strided_ascending_0 " + R(llListSortStrided([3,"c",1,"a",2,"b"], 2, 1, 0)));
        llSay(0, "strided_ascending_0_via_phlox " + R(llSortListStrided([3,"c",1,"a",2,"b"], 2, 1, 0)));
        llSay(0, "strided_ascending_negative " + R(llListSortStrided([3,"c",1,"a",2,"b"], 2, 1, -1)));
        llSay(0, "strided_ascending_negative_via_phlox " + R(llSortListStrided([3,"c",1,"a",2,"b"], 2, 1, -1)));
        llSay(0, "strided_ints_by_value " + R(llListSortStrided(["x",10,"y",9,"z",100], 2, 1, 1)));
        llSay(0, "strided_ints_by_value_via_phlox " + R(llSortListStrided(["x",10,"y",9,"z",100], 2, 1, 1)));
        llSay(0, "strided_floats_by_value " + R(llListSortStrided(["a",10.5,"b",9.5,"c",2.5], 2, 1, 1)));
        llSay(0, "strided_floats_by_value_via_phlox " + R(llSortListStrided(["a",10.5,"b",9.5,"c",2.5], 2, 1, 1)));
        llSay(0, "strided_float_and_int " + R(llListSortStrided(["p",2.5,"q",10,"r",1.5], 2, 1, 1)));
        llSay(0, "strided_float_and_int_via_phlox " + R(llSortListStrided(["p",2.5,"q",10,"r",1.5], 2, 1, 1)));
        llSay(0, "strided_float_text_scientific " + R(llListSortStrided(["p",(float)"0.00001","q","0x","r",1.5], 2, 1, 1)));
        llSay(0, "strided_float_text_scientific_via_phlox " + R(llSortListStrided(["p",(float)"0.00001","q","0x","r",1.5], 2, 1, 1)));
        llSay(0, "strided_vector_keys " + R(llListSortStrided([1,<10,0,0>,2,<2,0,0>,3,<1,0,0>], 2, 1, 1)));
        llSay(0, "strided_vector_keys_via_phlox " + R(llSortListStrided([1,<10,0,0>,2,<2,0,0>,3,<1,0,0>], 2, 1, 1)));
        llSay(0, "strided_vector_keys_descending " + R(llListSortStrided([1,<10,0,0>,2,<2,0,0>,3,<1,0,0>], 2, 1, 0)));
        llSay(0, "strided_vector_keys_descending_via_phlox " + R(llSortListStrided([1,<10,0,0>,2,<2,0,0>,3,<1,0,0>], 2, 1, 0)));
        llSay(0, "strided_rotation_keys " + R(llListSortStrided([1,<0,0,0,10>,2,<0,0,0,2>,3,<0,0,0,1>], 2, 1, 1)));
        llSay(0, "strided_rotation_keys_via_phlox " + R(llSortListStrided([1,<0,0,0,10>,2,<0,0,0,2>,3,<0,0,0,1>], 2, 1, 1)));
    }
}
