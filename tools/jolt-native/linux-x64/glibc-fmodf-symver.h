/* Copyright (c) 2026 Legion Builds
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Derived for Ferroan from
 *   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/native/linux-x64/
 *   glibc-fmodf-symver.h (its lines 1-6 are the notice above)
 *   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
 * The one directive below is that file's; the ported part stays available
 * under MPL-2.0 (docs/PORTING.md's MPL-2.0 row and D162, which keeps every
 * Ferroan SPDX identifier MIT and so puts this notice in comments beside that
 * line).
 * Ferroan changes: Copyright (c) 2026 Ferroan contributors.
 * SPDX-License-Identifier: MIT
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
