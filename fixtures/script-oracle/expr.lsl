default
{
    state_entry()
    {
        llSay(0, "sin_zero " + (string)(llSin(0.0)));
        llSay(0, "sin_half " + (string)(llSin(0.5)));
        llSay(0, "sin_pi2 " + (string)(llSin(1.5707963267948966)));
        llSay(0, "sin_pos_inf " + (string)(llSin(llPow(0.0,-1.0))));
        llSay(0, "sin_neg_inf " + (string)(llSin(llLog(0.0))));
        llSay(0, "sin_nan " + (string)(llSin(llSqrt(-1.0))));
        llSay(0, "cos_zero " + (string)(llCos(0.0)));
        llSay(0, "cos_one " + (string)(llCos(1.0)));
        llSay(0, "cos_pos_inf " + (string)(llCos(llPow(0.0,-1.0))));
        llSay(0, "cos_pi2_scaled " + (string)(llCos(1.5707963267948966) * 1.0e7));
        llSay(0, "tan_zero " + (string)(llTan(0.0)));
        llSay(0, "tan_one " + (string)(llTan(1.0)));
        llSay(0, "tan_pi2_sum " + (string)(llTan(1.5707963267948966) + 22877332.0));
        llSay(0, "atan2_one_one " + (string)(llAtan2(1.0,1.0)));
        llSay(0, "atan2_inf_inf " + (string)(llAtan2(llPow(0.0,-1.0),llPow(0.0,-1.0))));
        llSay(0, "atan2_inf_ninf " + (string)(llAtan2(llPow(0.0,-1.0),llLog(0.0))));
        llSay(0, "atan2_neg0_neg0 " + (string)(llAtan2(0.0 * -1.0,0.0 * -1.0)));
        llSay(0, "sqrt_zero " + (string)(llSqrt(0.0)));
        llSay(0, "sqrt_two " + (string)(llSqrt(2.0)));
        llSay(0, "sqrt_neg " + (string)(llSqrt(-1.0)));
        llSay(0, "sqrt_inf " + (string)(llSqrt(llPow(0.0,-1.0))));
        llSay(0, "pow_two_ten " + (string)(llPow(2.0,10.0)));
        llSay(0, "pow_half_two " + (string)(llPow(0.5,2.0)));
        llSay(0, "pow_zero_zero " + (string)(llPow(0.0,0.0)));
        llSay(0, "pow_zero_neg1 " + (string)(llPow(0.0,-1.0)));
        llSay(0, "pow_neg_frac " + (string)(llPow(-2.0,0.5)));
        llSay(0, "pow_neg1_inf " + (string)(llPow(-1.0,llPow(0.0,-1.0))));
        llSay(0, "pow_neg1_ninf " + (string)(llPow(-1.0,llLog(0.0))));
        llSay(0, "acos_one " + (string)(llAcos(1.0)));
        llSay(0, "acos_half " + (string)(llAcos(0.5)));
        llSay(0, "acos_out " + (string)(llAcos(2.0)));
        llSay(0, "asin_half " + (string)(llAsin(0.5)));
        llSay(0, "asin_neg_one " + (string)(llAsin(-1.0)));
        llSay(0, "asin_out " + (string)(llAsin(-2.0)));
        llSay(0, "log_one " + (string)(llLog(1.0)));
        llSay(0, "log_e " + (string)(llLog(2.7182817)));
        llSay(0, "log_zero " + (string)(llLog(0.0)));
        llSay(0, "log_neg " + (string)(llLog(-1.0)));
        llSay(0, "log_inf " + (string)(llLog(llPow(0.0,-1.0))));
        llSay(0, "log10_100 " + (string)(llLog10(100.0)));
        llSay(0, "log10_1000 " + (string)(llLog10(1000.0)));
        llSay(0, "log10_zero " + (string)(llLog10(0.0)));
        llSay(0, "log10_neg " + (string)(llLog10(-1.0)));
        llSay(0, "fabs_neg " + (string)(llFabs(-2.5)));
        llSay(0, "fabs_neg_zero " + (string)(llFabs(-0.0)));
        llSay(0, "abs_zero " + (string)(llAbs(0)));
        llSay(0, "abs_neg " + (string)(llAbs(-5)));
        llSay(0, "abs_min " + (string)(llAbs(-2147483648)));
    }
}
