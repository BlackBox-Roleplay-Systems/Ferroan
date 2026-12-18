default
{
    state_entry()
    {
        llSay(0, "approx_float " + (string)osApproxEquals(1.0, 1.0));
        llSay(0, "approx_float_margin " + (string)osApproxEquals(1.0, 1.0, 0.5));
        llSay(0, "approx_vector " + (string)osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0>));
        llSay(0, "approx_vector_margin " + (string)osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0>,1.0));
        llSay(0, "approx_rotation " + (string)osApproxEquals(<1.0,0.0,0.0,0.0>,<1.0,0.0,0.0,0.0>));
        llSay(0, "approx_rotation_margin " + (string)osApproxEquals(<1.0,0.0,0.0,0.0>,<1.0,0.0,0.0,0.0>,0.01));
        llSay(0, "min " + (string)osMin(1.5, 2.5));
        llSay(0, "round " + (string)osRound(2.5, 0));
        llSay(0, "not_valid " + (string)osIsNotValidNumber(1.5));
        llSay(0, "is_uuid " + (string)osIsUUID("550e8400-e29b-41d4-a716-446655440000"));
        llSay(0, "timestamp " + osUnixTimeToTimestamp(0));
    }
}
