default
{
    state_entry()
    {
        llSay(0, "find_int " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [2.5])));
        llSay(0, "find_tostring_down " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1.0])));
        llSay(0, "find_tostring_up " + (string)(llListFindList([1.0, 1], [1])));
        llSay(0, "find_tostring_pair " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1, 1.0])));
        llSay(0, "find_string " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], ["z"])));
        llSay(0, "find_vector " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [<4,5,6>])));
        llSay(0, "find_vector_text " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], ["<4, 5, 6>"])));
        llSay(0, "find_sixdigit_text " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], ["<4.000000, 5.000000, 6.000000>"])));
        llSay(0, "find_rotation " + (string)(llListFindList([<1,2,3,4>, 7], [<1,2,3,4>])));
        llSay(0, "find_negative_float " + (string)(llListFindList([-1.5, 2.5], [-1.5])));
        llSay(0, "find_negative_text " + (string)(llListFindList([-1.5], ["-1.5"])));
        llSay(0, "find_exponential_text " + (string)(llListFindList([-0.00001], ["-1E-05"])));
        llSay(0, "find_padded_text " + (string)(llListFindList([123456789.0], ["123456790"])));
        llSay(0, "find_fixed_below_one " + (string)(llListFindList([0.5], ["0.5"])));
        llSay(0, "find_fixed_four_places " + (string)(llListFindList([0.0001], ["0.0001"])));
        llSay(0, "find_fixed_upper_bound " + (string)(llListFindList([100000000.0], ["100000000"])));
        llSay(0, "find_exponential_upper_bound " + (string)(llListFindList([1000000000.0], ["1E+09"])));
        llSay(0, "find_small_hit " + (string)(llListFindList([1, 2, 3], [2])));
        llSay(0, "find_small_miss " + (string)(llListFindList([1, 2, 3], [9])));
        llSay(0, "findnext_offset_one " + (string)(llListFindListNext([1, 2, 1], [1], 1)));
        llSay(0, "find_key_pair " + (string)(llListFindList([(key)"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f", 1], [(key)"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f"])));
        llSay(0, "find_key_text_lower " + (string)(llListFindList([(key)"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f"], ["67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f"])));
        llSay(0, "find_key_text_upper " + (string)(llListFindList([(key)"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f"], ["67453DF5-B1A1-4C75-9E0F-0A1B2C3D4E5F"])));
        llSay(0, "find_key_leading_zero " + (string)(llListFindList([(key)"001b2c3d-4e5f-6789-abcd-ef0123456789"], ["001b2c3d-4e5f-6789-abcd-ef0123456789"])));
        llSay(0, "find_nan_text " + (string)(llListFindList([llSqrt(-1.0)], ["NaN"])));
        llSay(0, "find_infinity_text " + (string)(llListFindList([llPow(0.0,-1.0)], ["Infinity"])));
        llSay(0, "find_negative_infinity_text " + (string)(llListFindList([0.0 - llPow(0.0,-1.0)], ["-Infinity"])));
        llSay(0, "find_last " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [8])));
        llSay(0, "find_missing " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [9])));
        llSay(0, "find_partial " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1.0, "x"])));
        llSay(0, "find_empty_test " + (string)(llListFindList([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [])));
        llSay(0, "find_longer_test " + (string)(llListFindList([1, 2], [1, 2, 3])));
        llSay(0, "find_empty_src " + (string)(llListFindList([], [1])));
        llSay(0, "find_both_empty " + (string)(llListFindList([], [])));
        llSay(0, "findnext_zero " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [2.5], 0)));
        llSay(0, "findnext_negative " + (string)(llListFindListNext([1, 2, 1], [1], -5)));
        llSay(0, "findnext_clamped " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1.0], -3)));
        llSay(0, "findnext_skips " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1.0], 1)));
        llSay(0, "findnext_pair " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], ["x", <4,5,6>], 1)));
        llSay(0, "findnext_past " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1.0], 9)));
        llSay(0, "findnext_at_bound " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [8], 6)));
        llSay(0, "findnext_missing " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [9], 0)));
        llSay(0, "findnext_empty_test " + (string)(llListFindListNext([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [], 0)));
        llSay(0, "findnext_longer_test " + (string)(llListFindListNext([1, 2], [1, 2, 3], 0)));
        llSay(0, "findstrided_stride_zero " + (string)(llListFindStrided([1, 2, 3, 4, 5], [2], 0, 4, 0)));
        llSay(0, "findstrided_stride " + (string)(llListFindStrided([1, 2, 3, 4, 5], [3], 0, 4, 2)));
        llSay(0, "findstrided_off_multiple " + (string)(llListFindStrided([1, 2, 3, 4, 5], [4], 1, 4, 2)));
        llSay(0, "findstrided_pair " + (string)(llListFindStrided([1, 2, 3, 4, 5], [1, 2], 0, 4, 2)));
        llSay(0, "findstrided_stride_skips " + (string)(llListFindStrided([1, 2, 3, 4, 5], [2], 0, 4, 2)));
        llSay(0, "findstrided_test_longer " + (string)(llListFindStrided([1, 2, 3, 4, 5], [1, 2], 0, 4, 1)));
        llSay(0, "findstrided_negative_start " + (string)(llListFindStrided([1, 2, 3, 4, 5], [5], -2, 4, 1)));
        llSay(0, "findstrided_neg_start_past " + (string)(llListFindStrided([1, 2, 3, 4, 5], [1], -1, 4, 1)));
        llSay(0, "findstrided_negative_end " + (string)(llListFindStrided([1, 2, 3, 4, 5], [4], 0, -2, 1)));
        llSay(0, "findstrided_end_before_start " + (string)(llListFindStrided([1, 2, 3, 4, 5], [3], 3, -3, 1)));
        llSay(0, "findstrided_start_past " + (string)(llListFindStrided([1, 2, 3, 4, 5], [1], 9, 9, 1)));
        llSay(0, "findstrided_end_past " + (string)(llListFindStrided([1, 2, 3, 4, 5], [1], 0, 9, 1)));
        llSay(0, "findstrided_empty_test " + (string)(llListFindStrided([1, 2, 3, 4, 5], [], 0, 4, 1)));
        llSay(0, "findstrided_empty_src " + (string)(llListFindStrided([], [1], 0, 0, 1)));
        llSay(0, "findstrided_missing " + (string)(llListFindStrided([1, 2, 3, 4, 5], [9], 0, 4, 1)));
        llSay(0, "findstrided_tostring " + (string)(llListFindStrided([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [1.0], 0, 6, 1)));
        llSay(0, "findstrided_vector " + (string)(llListFindStrided([1, 1.0, "x", <4,5,6>, 2.5, "z", 8], [<4,5,6>], 3, 6, 1)));
    }
}
