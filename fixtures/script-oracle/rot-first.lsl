default
{
    state_entry()
    {
        llSay(0, "rot2euler_zero_quat " + (string)(llRot2Euler(<0, 0, 0, 0>) + <0.0, 0.0, 0.0>));
        llSay(0, "rot2euler_identity " + (string)(llRot2Euler(<0, 0, 0, 1>) + <0.0, 0.0, 0.0>));
        llSay(0, "rot2euler_x90 " + (string)(llRot2Euler(llEuler2Rot(<1.5707963267948966, 0.0, 0.0>))));
        llSay(0, "rot2euler_z90 " + (string)(llRot2Euler(<0, 0, 0.7071067811865476, 0.7071067811865476>) + <0.0, 0.0, 0.0>));
        llSay(0, "rot2euler_180diag " + (string)(llRot2Euler(<0.7071067811865476, 0.7071067811865476, 0, 0>)));
        llSay(0, "rot2euler_m0 " + (string)(llRot2Euler(<0.5, 0.5, 0, 0>)));
        llSay(0, "rot2euler_ypole " + (string)(llRot2Euler(<0, 0.7071067811865476, 0, 0.7071067811865476>) + <0.0, 0.0, 0.0>));
        llSay(0, "euler2rot_zero " + (string)(llEuler2Rot(<0, 0, 0>)));
        llSay(0, "euler2rot_z90 " + (string)(llEuler2Rot(<0, 0, 1.5707963267948966>)));
        llSay(0, "axes2rot_unit " + (string)(llAxes2Rot(<1, 0, 0>, <0, 1, 0>, <0, 0, 1>)));
        llSay(0, "axes2rot_scaled " + (string)(llAxes2Rot(<2, 0, 0>, <0, 1, 0>, <0, 0, 1>)));
        llSay(0, "axes2rot_180y " + (string)(llAxes2Rot(<-1, 0, 0>, <0, 1, 0>, <0, 0, -1>)));
        llSay(0, "axes2rot_xbranch " + (string)(llAxes2Rot(<0.9, 0, 0>, <0, -0.5, 0>, <0, 0, -0.5>)));
        llSay(0, "axes2rot_zbranch " + (string)(llAxes2Rot(<0.8, 0, 0>, <0, -1.7, 0>, <0, 0, 0.8>)));
        llSay(0, "fwd_identity " + (string)(llRot2Fwd(<0, 0, 0, 1>)));
        llSay(0, "fwd_z90 " + (string)(llRot2Fwd(<0, 0, 0.7071067811865476, 0.7071067811865476>)));
        llSay(0, "left_identity " + (string)(llRot2Left(<0, 0, 0, 1>)));
        llSay(0, "left_z90 " + (string)(llRot2Left(<0, 0, 0.7071067811865476, 0.7071067811865476>)));
        llSay(0, "up_identity " + (string)(llRot2Up(<0, 0, 0, 1>)));
        llSay(0, "up_z90 " + (string)(llRot2Up(<0, 0, 0.7071067811865476, 0.7071067811865476>)));
        llSay(0, "rotbetween_zero_pair " + (string)(llRotBetween(<0, 0, 0>, <0, 0, 0>)));
        llSay(0, "rotbetween_parallel " + (string)(llRotBetween(<1, 0, 0>, <2, 0, 0>)));
        llSay(0, "rotbetween_nan_cross " + (string)(llRotBetween(<1e30, 1e30, 1e30>, <1e30, 1e30, 1e30>)));
        llSay(0, "rotbetween_inf_cross " + (string)(llRotBetween(<0, 1e30, 0>, <0, 0, 1e30>)));
        llSay(0, "axisangle_zero_axis " + (string)(llAxisAngle2Rot(<0, 0, 0>, 1.5707963267948966)));
        llSay(0, "axisangle_z90 " + (string)(llAxisAngle2Rot(<0, 0, 1>, 1.5707963267948966)));
    }
}
