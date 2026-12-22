/* SPDX-License-Identifier: MIT
 *
 * Ferroan contributors.
 *
 * Forced in with -include. Pins fmodf to the glibc 2.2.5 symbol so a
 * rebuilt joltc loads on the same glibc floor as the JoltPhysics.Native
 * package library. One inclusion per translation unit; the guard keeps a
 * second include quiet.
 */
#ifndef JOLTC_GLIBC_FMODF_SYMVER_H
#define JOLTC_GLIBC_FMODF_SYMVER_H
__asm__(".symver fmodf,fmodf@GLIBC_2.2.5");
#endif
