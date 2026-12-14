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

default
{
    state_entry()
    {
        llSay(0, "approx_float_equal " + (string)(osApproxEquals(1.0,1.0)));
        llSay(0, "approx_float_inside " + (string)(osApproxEquals(1.0,1.0000005)));
        llSay(0, "approx_float_outside " + (string)(osApproxEquals(1.0,1.000002)));
        llSay(0, "approx_float_margin_at " + (string)(osApproxEquals(0.0,1.0e-6)));
        llSay(0, "approx_float_margin_over " + (string)(osApproxEquals(0.0,2.0e-6)));
        llSay(0, "approx_float_margin_under " + (string)(osApproxEquals(0.0,0.0 - 2.0e-6)));
        llSay(0, "approx_float_margin_negative " + (string)(osApproxEquals(1.0,1.000002,-1.0e-6)));
        llSay(0, "approx_float_margin_negative_inside " + (string)(osApproxEquals(1.0,1.0000005,-1.0e-6)));
        llSay(0, "approx_float_margin_wide " + (string)(osApproxEquals(1.0,2.0,1.5)));
        llSay(0, "approx_float_margin_zero " + (string)(osApproxEquals(1.0,1.0000005,0.0)));
        llSay(0, "approx_float_integers " + (string)(osApproxEquals(1,2)));
        llSay(0, "approx_float_integers_equal " + (string)(osApproxEquals(1,1)));
        llSay(0, "approx_float_nan " + (string)(osApproxEquals(llSqrt(-1.0),llSqrt(-1.0))));
        llSay(0, "approx_float_nan_one " + (string)(osApproxEquals(llSqrt(-1.0),1.0)));
        llSay(0, "approx_float_one_nan " + (string)(osApproxEquals(1.0,llSqrt(-1.0))));
        llSay(0, "approx_float_inf_same " + (string)(osApproxEquals(llPow(0.0,-1.0),llPow(0.0,-1.0))));
        llSay(0, "approx_float_inf_opposite " + (string)(osApproxEquals(llPow(0.0,-1.0),0.0 - llPow(0.0,-1.0))));
        llSay(0, "approx_float_neg_zero " + (string)(osApproxEquals((-1.0 * llSqrt(0.0)),0.0)));
        llSay(0, "approx_vector_equal " + (string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0>)));
        llSay(0, "approx_vector_inside " + (string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0000005>)));
        llSay(0, "approx_vector_outside " + (string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.000002>)));
        llSay(0, "approx_vector_same_length " + (string)(osApproxEquals(<1.0,0.0,0.0>,<0.0,1.0,0.0>)));
        llSay(0, "approx_vector_margin " + (string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.5>,1.0)));
        llSay(0, "approx_vector_margin_outside " + (string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,4.5>,1.0)));
        llSay(0, "approx_vector_margin_negative " + (string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.5>,-1.0)));
        llSay(0, "approx_vector_nan " + (string)(osApproxEquals(<llSqrt(-1.0),0.0,0.0>,<llSqrt(-1.0),0.0,0.0>)));
        llSay(0, "approx_vector_inf " + (string)(osApproxEquals(<llPow(0.0,-1.0),0.0,0.0>,<llPow(0.0,-1.0),0.0,0.0>)));
        llSay(0, "approx_rotation_equal " + (string)(osApproxEquals(ZERO_ROTATION,ZERO_ROTATION)));
        llSay(0, "approx_rotation_inside " + (string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.9999995>)));
        llSay(0, "approx_rotation_outside " + (string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.999>)));
        llSay(0, "approx_rotation_w_only " + (string)(osApproxEquals(<1.0,0.0,0.0,0.0>,<1.0,0.0,0.0,0.0>)));
        llSay(0, "approx_rotation_margin " + (string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.999>,0.01)));
        llSay(0, "approx_rotation_margin_negative " + (string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.999>,-0.01)));
        llSay(0, "max_plain " + F(osMax(1.0,2.0)));
        llSay(0, "max_reversed " + F(osMax(2.0,1.0)));
        llSay(0, "max_equal " + F(osMax(1.5,1.5)));
        llSay(0, "max_negative " + F(osMax(-1.0,-2.0)));
        llSay(0, "max_nan_first " + F(osMax(llSqrt(-1.0),1.0)));
        llSay(0, "max_nan_second " + F(osMax(1.0,llSqrt(-1.0))));
        llSay(0, "max_nan_both " + F(osMax(llSqrt(-1.0),llSqrt(-1.0))));
        llSay(0, "max_inf " + F(osMax(llPow(0.0,-1.0),0.0 - llPow(0.0,-1.0))));
        llSay(0, "max_neg_inf " + F(osMax(0.0 - llPow(0.0,-1.0),0.0 - llPow(0.0,-1.0))));
        llSay(0, "max_zero_signs " + F(osMax(0.0,(-1.0 * llSqrt(0.0)))));
        llSay(0, "max_zero_signs_reversed " + F(osMax((-1.0 * llSqrt(0.0)),0.0)));
        llSay(0, "min_plain " + F(osMin(1.0,2.0)));
        llSay(0, "min_reversed " + F(osMin(2.0,1.0)));
        llSay(0, "min_equal " + F(osMin(1.5,1.5)));
        llSay(0, "min_negative " + F(osMin(-1.0,-2.0)));
        llSay(0, "min_nan_first " + F(osMin(llSqrt(-1.0),1.0)));
        llSay(0, "min_nan_second " + F(osMin(1.0,llSqrt(-1.0))));
        llSay(0, "min_inf " + F(osMin(0.0,llPow(0.0,-1.0))));
        llSay(0, "min_neg_inf " + F(osMin(llPow(0.0,-1.0),0.0 - llPow(0.0,-1.0))));
        llSay(0, "min_zero_signs " + F(osMin(0.0,(-1.0 * llSqrt(0.0)))));
        llSay(0, "round_ndigits_neg_one " + F(osRound(2.5,-1)));
        llSay(0, "round_ndigits_neg_five " + F(osRound(2.5,-5)));
        llSay(0, "round_ndigits_zero " + F(osRound(2.5,0)));
        llSay(0, "round_ndigits_zero_half " + F(osRound(0.5,0)));
        llSay(0, "round_ndigits_zero_neg_half " + F(osRound(-0.5,0)));
        llSay(0, "round_ndigits_one " + F(osRound(12.34,1)));
        llSay(0, "round_ndigits_two " + F(osRound(123.456,2)));
        llSay(0, "round_ndigits_two_half " + F(osRound(0.125,2)));
        llSay(0, "round_ndigits_two_neg_half " + F(osRound(-0.125,2)));
        llSay(0, "round_ndigits_two_third " + F(osRound(0.135,2)));
        llSay(0, "round_float_widening " + F(osRound(1.005,2)));
        llSay(0, "round_ndigits_big " + F(osRound(12345678.0,2)));
        llSay(0, "round_ndigits_fifteen " + F(osRound(0.1,15)));
        llSay(0, "round_ndigits_sixteen " + F(osRound(0.1,16)));
        llSay(0, "round_ndigits_twenty " + F(osRound(0.1,20)));
        llSay(0, "round_ndigits_twenty_small " + F(osRound(0.000123456789,20)));
        llSay(0, "round_ndigits_twenty_negative " + F(osRound(-0.1,20)));
        llSay(0, "round_nan " + F(osRound(llSqrt(-1.0),2)));
        llSay(0, "round_pos_inf " + F(osRound(llPow(0.0,-1.0),2)));
        llSay(0, "round_neg_inf " + F(osRound(0.0 - llPow(0.0,-1.0),2)));
        llSay(0, "round_zero " + F(osRound(0.0,2)));
        llSay(0, "not_valid_finite " + (string)(osIsNotValidNumber(1.5)));
        llSay(0, "not_valid_neg_finite " + (string)(osIsNotValidNumber(-1.5)));
        llSay(0, "not_valid_zero " + (string)(osIsNotValidNumber(0.0)));
        llSay(0, "not_valid_neg_zero " + (string)(osIsNotValidNumber((-1.0 * llSqrt(0.0)))));
        llSay(0, "not_valid_nan " + (string)(osIsNotValidNumber(llSqrt(-1.0))));
        llSay(0, "not_valid_pos_inf " + (string)(osIsNotValidNumber(llPow(0.0,-1.0))));
        llSay(0, "not_valid_neg_inf " + (string)(osIsNotValidNumber(0.0 - llPow(0.0,-1.0))));
        llSay(0, "is_uuid_real " + (string)(osIsUUID("550e8400-e29b-41d4-a716-446655440000")));
        llSay(0, "is_uuid_empty " + (string)(osIsUUID("")));
        llSay(0, "is_uuid_36_bad " + (string)(osIsUUID("xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx")));
        llSay(0, "is_uuid_undashed " + (string)(osIsUUID("550e8400e29b41d4a716446655440000")));
        llSay(0, "is_uuid_undashed_short " + (string)(osIsUUID("550e8400e29b41d4a7164466554400")));
        llSay(0, "is_uuid_braced " + (string)(osIsUUID("{550e8400-e29b-41d4-a716-446655440000}")));
        llSay(0, "is_uuid_upper " + (string)(osIsUUID("550E8400-E29B-41D4-A716-446655440000")));
        llSay(0, "is_uuid_padded " + (string)(osIsUUID("  550e8400-e29b-41d4-a716-446655440000  ")));
        llSay(0, "is_uuid_nil " + (string)(osIsUUID("00000000-0000-0000-0000-000000000000")));
        llSay(0, "is_uuid_short " + (string)(osIsUUID("550e8400-e29b-41d4-a716")));
        llSay(0, "is_uuid_bad_hex " + (string)(osIsUUID("550e8400-e29b-41d4-a716-44665544000g")));
        llSay(0, "perlin_zero_octaves " + F(osPerlinNoise2D(0.5,0.5,0,0.5)));
        llSay(0, "perlin_neg_octaves " + F(osPerlinNoise2D(0.5,0.5,-3,0.5)));
        llSay(0, "perlin_one_octave " + F(osPerlinNoise2D(0.5,0.5,1,0.5)));
        llSay(0, "perlin_two_octaves " + F(osPerlinNoise2D(0.5,0.5,2,0.5)));
        llSay(0, "perlin_three_octaves " + F(osPerlinNoise2D(1.25,-3.75,3,0.25)));
        llSay(0, "perlin_origin " + F(osPerlinNoise2D(0.0,0.0,2,0.5)));
        llSay(0, "perlin_persistence_one " + F(osPerlinNoise2D(2.5,7.5,3,1.0)));
        llSay(0, "perlin_persistence_irregular " + F(osPerlinNoise2D(0.5,0.5,2,0.3)));
        llSay(0, "perlin_persistence_irregular_deep " + F(osPerlinNoise2D(0.5,0.5,4,0.3)));
        llSay(0, "perlin_large " + F(osPerlinNoise2D(1000.5,-2000.25,2,0.5)));
        llSay(0, "perlin_negative_point " + F(osPerlinNoise2D(-0.75,12.5,2,0.5)));
        llSay(0, "perlin_eight_octaves " + F(osPerlinNoise2D(0.5,0.5,8,0.5)));
        llSay(0, "perlin_sixteen_octaves " + F(osPerlinNoise2D(0.5,0.5,16,0.5)));
        llSay(0, "perlin_thirty_two_octaves " + F(osPerlinNoise2D(0.5,0.5,32,0.5)));
        llSay(0, "perlin_at_the_cap " + F(osPerlinNoise2D(0.5,0.5,1024,0.5)));
        llSay(0, "perlin_boundary_upper " + F(osPerlinNoise2D(1.0,1.0,33,0.5)));
        llSay(0, "perlin_boundary_lower " + F(osPerlinNoise2D(-1.0,1.0,33,0.5)));
        llSay(0, "perlin_boundary_unit_amplitude " + F(osPerlinNoise2D(1.0,1.0,32,1.0)));
        llSay(0, "timestamp_epoch " + osUnixTimeToTimestamp(0));
        llSay(0, "timestamp_neg_one " + osUnixTimeToTimestamp(-1));
        llSay(0, "timestamp_day " + osUnixTimeToTimestamp(86400));
        llSay(0, "timestamp_modern " + osUnixTimeToTimestamp(1700000000));
        llSay(0, "timestamp_2038 " + osUnixTimeToTimestamp(2147483647));
        llSay(0, "timestamp_int_min " + osUnixTimeToTimestamp(-2147483647 - 1));
        llSay(0, "clamp_int_equal " + (string)(iwClampInt(5,3,3)));
        llSay(0, "clamp_int_inside " + (string)(iwClampInt(5,1,10)));
        llSay(0, "clamp_int_below " + (string)(iwClampInt(0,1,10)));
        llSay(0, "clamp_int_above " + (string)(iwClampInt(20,1,10)));
        llSay(0, "clamp_int_reversed " + (string)(iwClampInt(5,7,2)));
        llSay(0, "clamp_int_reversed_above " + (string)(iwClampInt(100,7,2)));
        llSay(0, "clamp_int_reversed_below " + (string)(iwClampInt(0,7,2)));
        llSay(0, "clamp_int_reversed_equal " + (string)(iwClampInt(5,2,2)));
        llSay(0, "clamp_int_negative_range " + (string)(iwClampInt(-5,-10,-1)));
        llSay(0, "clamp_int_int_min " + (string)(iwClampInt(-2147483647 - 1,-2147483647 - 1,2147483647)));
        llSay(0, "clamp_int_int_max " + (string)(iwClampInt(2147483647,-2147483647 - 1,2147483647)));
        llSay(0, "clamp_int_reversed_bounds " + (string)(iwClampInt(2147483647,2147483647,-2147483647 - 1)));
        llSay(0, "clamp_float_equal " + F(iwClampFloat(5.0,3.0,3.0)));
        llSay(0, "clamp_float_inside " + F(iwClampFloat(5.0,1.0,10.0)));
        llSay(0, "clamp_float_below " + F(iwClampFloat(0.0,1.0,10.0)));
        llSay(0, "clamp_float_above " + F(iwClampFloat(20.0,1.0,10.0)));
        llSay(0, "clamp_float_reversed " + F(iwClampFloat(5.0,7.0,2.0)));
        llSay(0, "clamp_float_reversed_above " + F(iwClampFloat(100.0,7.0,2.0)));
        llSay(0, "clamp_float_reversed_below " + F(iwClampFloat(0.0,7.0,2.0)));
        llSay(0, "clamp_float_nan_value " + F(iwClampFloat(llSqrt(-1.0),1.0,2.0)));
        llSay(0, "clamp_float_nan_min " + F(iwClampFloat(1.0,llSqrt(-1.0),2.0)));
        llSay(0, "clamp_float_nan_bounds " + F(iwClampFloat(1.0,llSqrt(-1.0),llSqrt(-1.0))));
        llSay(0, "clamp_float_zero_signs " + F(iwClampFloat(0.0,(-1.0 * llSqrt(0.0)),(-1.0 * llSqrt(0.0)))));
        llSay(0, "clamp_float_inf_above " + F(iwClampFloat(llPow(0.0,-1.0),1.0,2.0)));
        llSay(0, "clamp_float_inf_bounds " + F(iwClampFloat(1.5,0.0 - llPow(0.0,-1.0),llPow(0.0,-1.0))));
        llSay(0, "verify_integer " + (string)(iwVerifyType("42",1)));
        llSay(0, "verify_integer_plus " + (string)(iwVerifyType("+42",1)));
        llSay(0, "verify_integer_padded " + (string)(iwVerifyType("  42  ",1)));
        llSay(0, "verify_integer_overflow " + (string)(iwVerifyType("2147483648",1)));
        llSay(0, "verify_integer_thousands " + (string)(iwVerifyType("1,024",1)));
        llSay(0, "verify_integer_float_text " + (string)(iwVerifyType("4.5",1)));
        llSay(0, "verify_float " + (string)(iwVerifyType("4.5",2)));
        llSay(0, "verify_float_integer_text " + (string)(iwVerifyType("42",2)));
        llSay(0, "verify_float_thousands " + (string)(iwVerifyType("1,024",2)));
        llSay(0, "verify_float_exponent " + (string)(iwVerifyType("1e5",2)));
        llSay(0, "verify_float_word " + (string)(iwVerifyType("NaN",2)));
        llSay(0, "verify_string " + (string)(iwVerifyType("anything",3)));
        llSay(0, "verify_string_empty " + (string)(iwVerifyType("",3)));
        llSay(0, "verify_key " + (string)(iwVerifyType("550e8400-e29b-41d4-a716-446655440000",4)));
        llSay(0, "verify_key_undashed " + (string)(iwVerifyType("550e8400e29b41d4a716446655440000",4)));
        llSay(0, "verify_key_bad " + (string)(iwVerifyType("not-a-key",4)));
        llSay(0, "verify_vector " + (string)(iwVerifyType("<1.0,2.0,3.0>",5)));
        llSay(0, "verify_vector_bare " + (string)(iwVerifyType("1.0,2.0,3.0",5)));
        llSay(0, "verify_vector_one_comma " + (string)(iwVerifyType("<1.0,2.0>",5)));
        llSay(0, "verify_vector_three_commas " + (string)(iwVerifyType("<1.0,2.0,3.0,4.0>",5)));
        llSay(0, "verify_vector_bad_components " + (string)(iwVerifyType("<a,b,c>",5)));
        llSay(0, "verify_vector_two_commas_bad " + (string)(iwVerifyType("<,,>",5)));
        llSay(0, "verify_rotation " + (string)(iwVerifyType("<1.0,2.0,3.0,4.0>",6)));
        llSay(0, "verify_rotation_bare " + (string)(iwVerifyType("1.0,2.0,3.0,4.0",6)));
        llSay(0, "verify_rotation_two_commas " + (string)(iwVerifyType("<1.0,2.0,3.0>",6)));
        llSay(0, "verify_rotation_four_commas " + (string)(iwVerifyType("1,2,3,4,5",6)));
        llSay(0, "verify_rotation_bad_components " + (string)(iwVerifyType("<a,b,c,d>",6)));
        llSay(0, "verify_auto_integer " + (string)(iwVerifyType("42",0)));
        llSay(0, "verify_auto_float " + (string)(iwVerifyType("4.5",0)));
        llSay(0, "verify_auto_key " + (string)(iwVerifyType("550e8400-e29b-41d4-a716-446655440000",0)));
        llSay(0, "verify_auto_vector " + (string)(iwVerifyType("<1.0,2.0,3.0>",0)));
        llSay(0, "verify_auto_rotation " + (string)(iwVerifyType("<1.0,2.0,3.0,4.0>",0)));
        llSay(0, "verify_auto_string " + (string)(iwVerifyType("hello",0)));
        llSay(0, "verify_auto_empty " + (string)(iwVerifyType("",0)));
        llSay(0, "verify_auto_thousands " + (string)(iwVerifyType("1,024",0)));
        llSay(0, "verify_unknown_type " + (string)(iwVerifyType("42",7)));
        llSay(0, "verify_negative_type " + (string)(iwVerifyType("42",-1)));
        llSay(0, "verify_large_type " + (string)(iwVerifyType("42",2147483647)));
    }
}
