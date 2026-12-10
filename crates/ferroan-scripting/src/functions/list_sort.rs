// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1–7 and 9–37. The full Halcyon terms
// are also in licenses/Halcyon.txt; NOTICE.md records the Phlox.ScriptEngine
// Apache-2.0 origin, licenses/Phlox.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 16159-16188 (llListSort),
//     16323-16362 (llSortListStrided) and 21554-21555 (llListSortStrided)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: it keeps those three bodies, their guards and their
// comparators. The sort itself is .NET's introsort, ported in dotnet_sort.rs;
// the .NET number and text rules the comparators read live in net.rs.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Phlox's list sort (P4.F2.4, Q357): [`ll_list_sort`],
//! [`ll_sort_list_strided`] and the [`ll_list_sort_strided`] alias.
//!
//! The three names the row delivers on the `ll` side. The two `osListSortInPlace`
//! names are the same row's `os` half and are not here: the pin's own builtin
//! table declares no `os*` name, the ones a Ferroan build compiles come from
//! `slua-patch/ossl-builtins.txt` 369-370 (Q418, appended by `build.rs`), and a
//! script calling one meets the placeholder until a row binds it.
//!
//! # What the pin does
//!
//! `llListSort` (16159-16188) does not call `LSLList.Sort`; TB169 records that
//! and [D124](../../../docs/DECISIONS.md) makes the API method the reference.
//! It cuts the source into `length / stride` chunks, drops the tail a stride
//! does not fill, sorts the chunks with `List<object[]>.Sort` and writes them
//! back at their own offsets. Its comparator never looks past element 0 of a
//! chunk: it stringifies that element, tries `double.TryParse` on both texts
//! under the en-US culture, and compares the numbers when both parse and the
//! ordinally compared strings otherwise. Any `ascending` other than zero sorts
//! ascending, including 2, and a stride under 1 becomes 1.
//!
//! `llSortListStrided` (16323-16362) is a different function. It returns the
//! source unchanged when the length is not a whole number of strides and the
//! stride is over 1, answers a new empty list when the stride index falls
//! outside `[-stride, stride)`, and delegates index 0 to `llListSort` — so
//! index 0 sorts ascending for any non-zero `ascending`, while every other
//! index sorts ascending only for `ascending == 1` and negates the comparison
//! otherwise, 2 and 0 included. Its comparator reads element `stride_index` of
//! each group and picks its rule by the two elements' types: ints and floats
//! compare by value, and everything else by the ordinal text of their
//! `ToString()`. `llListSortStrided` (21554-21555) forwards to it.
//!
//! Both sort with `List<T>.Sort`, which is .NET's introspective sort
//! ([`super::dotnet_sort`]) and is not stable. The order a stable sort gives is
//! not the pin's order wherever two keys compare equal, because the partition
//! scan swaps across them; the recording of the pin's engine output is what
//! [`crate`] compares this port against.
//!
//! # Bounds
//!
//! The source list is outside input: a script builds it and the engine's heap
//! is what stops it growing, and Phlox caps no list. [`SORT_ITEMS`] bounds it
//! before the chunk index vector or the result vector is allocated, on the same
//! heap reasoning `script.parse-list-entries` uses, and reports through
//! `script.sort-items`. No work bound is needed beside it: with the length
//! bounded the sort is `O(n log n)` comparisons — the depth limit caps the
//! recursion at `2 * (floor(log2 n) + 1)` and the fallback is heap sort — which
//! for 131,072 entries is a few million, milliseconds on the script thread, and
//! not the hours a naive scan leaves open.

use std::cmp::Ordering;

use ferroan_diag::{Kind, SCRIPT_SORT_ITEMS, refuse};

use super::LslValue;
use super::dotnet_sort::{self, SortFailure};
use super::net;

/// The entries one call sorts (`script.sort-items`). The same count
/// `script.parse-list-entries` uses and for the same reason: a list entry costs
/// 8 heap bytes (`LSL_Types.cs` 825) and 131,072 is the count that reasoning
/// scales to. The chunk index vector and the result are both bounded by it.
pub const SORT_ITEMS: u64 = 131_072;

/// Whether a list's entry count is inside [`SORT_ITEMS`], reporting the refusal
/// through `script.sort-items` when it is not.
///
/// The shim charges a list's length before it resizes the block it builds, so
/// the boundary reports the crossing once, here, and never hands an over-budget
/// list to the sort. [`charge_items`] inside the two sorts is the backstop for
/// a Rust caller that did not, and the two report the same id and the same
/// observed count.
pub fn sort_items_ok(entries: u64) -> bool {
    if entries > SORT_ITEMS {
        refuse(
            SCRIPT_SORT_ITEMS,
            Kind::Hard,
            SORT_ITEMS,
            entries,
            "script.sort",
        );
        return false;
    }
    true
}

/// Why a sort call did not answer a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListSortError {
    /// A Ferroan refusal, not a Phlox throw: Phlox caps no list and
    /// `script.sort-items` stands in for the heap that would otherwise bound
    /// it. The fields are the limit id and the observed count.
    OverBudget { id: &'static str, observed: u64 },
    /// The pin's comparator walked one of the partition's two scans off the end
    /// of the slice, which .NET answers with an `ArgumentException` from
    /// `ThrowHelper.ThrowArgumentException_BadComparer` and the engine's tick
    /// catch turns into a stopped script
    /// (`PhloxExecutionScheduler.cs` 1442-1452). [`super::dotnet_sort`] reports
    /// the same refusal instead of indexing past the slice, because a Rust panic
    /// cannot cross the executor's FFI. The field is the text the boundary
    /// writes into the throw, and it is a Ferroan explanation of the refusal
    /// rather than the pin's `ArgumentException` text: no fixture carries the
    /// runtime's wording, and docs/found/Q357.md records that.
    BadComparer { message: String },
}

impl std::fmt::Display for ListSortError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OverBudget { id, observed } => {
                write!(f, "the call was refused: {id} observed {observed}")
            }
            Self::BadComparer { message } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ListSortError {}

/// `llListSort` (`LSLSystemAPI.cs` 16159-16188) at the pin.
///
/// `src` is the source list, `stride` the chunk width and `ascending` the
/// direction: any value other than zero sorts ascending. A stride under 1
/// becomes 1, the tail a stride does not fill is dropped, and a source with no
/// whole chunk answers the empty list.
pub fn ll_list_sort(
    src: &[LslValue],
    stride: i32,
    ascending: i32,
) -> Result<Vec<LslValue>, ListSortError> {
    charge_items(src.len())?;
    // 16161: a null or empty source is the empty list. An LSL script cannot
    // hand a null list, so the null arm is the empty source.
    if src.is_empty() {
        return Ok(Vec::new());
    }
    // 16162: a stride under 1 becomes 1.
    let stride = if stride < 1 { 1 } else { stride as usize };
    // 16163-16172: the chunks, and the tail a stride does not fill is not one
    // of them. Sorting their positions answers the same order as sorting the
    // chunks, because the comparator reads the source and only the arrangement
    // moves; a `usize` also keeps the sort's element clone free.
    let chunks = src.len() / stride;
    let mut order: Vec<usize> = (0..chunks).collect();
    // 16173-16183: the numeric branch when both key texts parse, the ordinal
    // one otherwise, and any non-zero ascending reads as ascending.
    let numeric = ascending != 0;
    let sorted = dotnet_sort::sort(&mut order, |a, b| {
        let left = element_text_of(&src[*a * stride]);
        let right = element_text_of(&src[*b * stride]);
        match (net::try_parse_double(&left), net::try_parse_double(&right)) {
            (Some(da), Some(db)) => {
                if numeric {
                    net::compare_to_f64(da, db)
                } else {
                    net::compare_to_f64(db, da)
                }
            }
            _ => {
                if numeric {
                    ordinal(&left, &right)
                } else {
                    ordinal(&right, &left)
                }
            }
        }
    });
    match sorted {
        // 16184-16187: written back at each chunk's own offset, so the length
        // is the whole chunks times the stride and the dropped tail stays out.
        Ok(()) => Ok(gather(src, &order, stride)),
        Err(SortFailure) => Err(ListSortError::BadComparer {
            message: bad_comparer_message(),
        }),
    }
}

/// `llSortListStrided` (`LSLSystemAPI.cs` 16323-16362) at the pin.
///
/// `stride` is the group width, `stride_index` the element of each group the
/// comparison reads and `ascending` the direction. A stride under 1 is 1
/// (16327), before the guard below reads it. A length that is not a whole number
/// of strides comes back unchanged when the stride is over 1; a stride index
/// outside `[-stride, stride)` answers a new empty list; index 0 delegates to
/// [`ll_list_sort`], so it sorts ascending for any non-zero `ascending`.
/// Every other index sorts ascending only for `ascending == 1` and negates the
/// comparison otherwise.
///
/// The unchanged source is returned as a new list holding the same elements.
/// The C# returns the caller's own `LSLList`, which Phlox treats as immutable,
/// so nothing a script can observe tells the two apart.
pub fn ll_sort_list_strided(
    src: &[LslValue],
    stride: i32,
    stride_index: i32,
    ascending: i32,
) -> Result<Vec<LslValue>, ListSortError> {
    charge_items(src.len())?;
    if src.is_empty() {
        return Ok(Vec::new());
    }
    // 16327: a stride under 1 is 1, and it runs before the two guards below read
    // the stride, so it is load-bearing rather than cosmetic. With a stride of 0
    // unclamped, `stride_index` 0 fails the `>= stride` test at 16333 and answers
    // the empty list; clamped to 1 it passes that test and reaches the delegation
    // at 16335, and a negative index counts from 1 instead of from 0. The
    // recording carries both (`strided_stride_zero_delegates`,
    // `strided_stride_negative_delegates`) and `the_strided_clamp_makes_index_zero_delegate`
    // in this file's test module holds each half.
    let stride = if stride < 1 { 1 } else { stride as usize };
    let len = src.len();
    // 16330: a length that is not a whole number of strides, with a
    // stride over 1, is the source unchanged. This runs before the stride index
    // is read, so a bad index over a ragged length still answers the source.
    if stride > 1 && !len.is_multiple_of(stride) {
        return Ok(src.to_vec());
    }
    // 16332-16333: a negative index counts from the end, and one outside
    // [-stride, stride) is a new empty list.
    let mut index = stride_index;
    if index < 0 {
        // `index` is negative and `stride` is at most i32::MAX, so the sum
        // cannot overflow; saturating keeps that an invariant of this line
        // rather than of the arithmetic.
        index = index.saturating_add(stride as i32);
    }
    if index < 0 || index as usize >= stride {
        return Ok(Vec::new());
    }
    let index = index as usize;
    // 16335: index 0 delegates, so it takes llListSort's rule that any
    // non-zero ascending sorts ascending.
    if index == 0 {
        return ll_list_sort(src, stride as i32, ascending);
    }
    // 16337-16345: the groups, which are the source's own strides.
    let groups = len / stride;
    let mut order: Vec<usize> = (0..groups).collect();
    // 16346-16356: ints and floats compare by value, everything else by the
    // ordinal text of their ToString(), and only ascending == 1 ascends.
    let ascends = ascending == 1;
    let sorted = dotnet_sort::sort(&mut order, |a, b| {
        let left = &src[*a * stride + index];
        let right = &src[*b * stride + index];
        let compared = match (left, right) {
            (LslValue::Int(x), LslValue::Int(y)) => x.cmp(y),
            (LslValue::Float(x), LslValue::Float(y)) => net::compare_to_f32(*x, *y),
            // The C# has a `va is double` arm at 16354 that no LSL list can
            // reach: Phlox stores an int, a float, a string, a Vector3 or a
            // Quaternion ([`LslValue`] is those five), and never a double. It
            // is kept as a comment rather than an arm because there is no
            // element kind to match it against.
            _ => ordinal(&element_text_of(left), &element_text_of(right)),
        };
        if ascends {
            compared
        } else {
            compared.reverse()
        }
    });
    match sorted {
        Ok(()) => Ok(gather(src, &order, stride)),
        Err(SortFailure) => Err(ListSortError::BadComparer {
            message: bad_comparer_message(),
        }),
    }
}

/// `llListSortStrided` (`LSLSystemAPI.cs` 21554-21555), which is
/// [`ll_sort_list_strided`] under the SL name. The two are one body at the pin,
/// so this forwards rather than repeating it.
pub fn ll_list_sort_strided(
    src: &[LslValue],
    stride: i32,
    stride_index: i32,
    ascending: i32,
) -> Result<Vec<LslValue>, ListSortError> {
    ll_sort_list_strided(src, stride, stride_index, ascending)
}

/// The source bound, before any allocation (`script.sort-items`).
fn charge_items(len: usize) -> Result<(), ListSortError> {
    let items = len as u64;
    if !sort_items_ok(items) {
        return Err(ListSortError::OverBudget {
            id: SCRIPT_SORT_ITEMS,
            observed: items,
        });
    }
    Ok(())
}

/// Write the sorted groups back at their own offsets (16184-16187,
/// 16358-16360), which is the whole `groups * stride` elements.
fn gather(src: &[LslValue], order: &[usize], stride: usize) -> Vec<LslValue> {
    let mut out = Vec::with_capacity(order.len() * stride);
    for &start in order {
        let from = start * stride;
        out.extend_from_slice(&src[from..from + stride]);
    }
    out
}

/// One element as the pin's `ToString()` renders it: an int as its decimal, a
/// float by [`net::float_text`], a string as itself, and the two OpenMetaverse
/// kinds by their overrides, `<x, y, z>` and `<x, y, z, w>` with each component
/// written by the same float text (Q357's probe of `OpenMetaverse.Types` 1.2.9
/// read `<1E+20, 0, 0>`, `<NaN, ∞, -∞>` and `<-0, 0, 1E+20, 1E-05>`).
///
/// The `a[0]?.ToString() ?? string.Empty` null arm at 16175 and 16355 is not
/// here: Phlox's lists hold no null, and an LSL script cannot build one, so
/// there is no element to render as empty.
fn element_text_of(value: &LslValue) -> String {
    match value {
        LslValue::Int(int) => int.to_string(),
        LslValue::Float(float) => net::float_text(*float),
        LslValue::Str(text) => text.clone(),
        LslValue::Vector(v) => format!(
            "<{}, {}, {}>",
            net::float_text(v[0]),
            net::float_text(v[1]),
            net::float_text(v[2])
        ),
        LslValue::Rotation(q) => format!(
            "<{}, {}, {}, {}>",
            net::float_text(q[0]),
            net::float_text(q[1]),
            net::float_text(q[2]),
            net::float_text(q[3])
        ),
    }
}

/// `string.Compare(left, right, StringComparison.Ordinal)` (16180, 16181,
/// 16355): the UTF-16 code units in order, one being a prefix of the other
/// answering less.
///
/// Rust's `str` ordering is by UTF-8 bytes, which agrees with the code units
/// only while no astral character meets one below U+E000: a supplementary code
/// point's high surrogate (U+D800..=U+DBFF) orders below U+FFFD in UTF-16 and
/// above it by code point, so the two orders part company on an emoji against a
/// private-use or CJK character. The code units are what .NET compares.
fn ordinal(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

/// Ferroan's own explanation of the refusal, and not the runtime's wording.
/// The pin throws `ArgumentException(SR.Format(SR.Arg_BogusIComparer, comparer))`
/// from `ThrowHelper.ThrowArgumentException_BadComparer` (`ThrowHelper.cs`
/// 155-158), no fixture or probe on this host carries that string, and the
/// engine's tick catch carries whatever the boundary writes into
/// `TerminateWithError`'s shout, so a script that meets it stops. Capturing the
/// runtime's text needs a fixture of its own and is left to a row that
/// reproduces the stop; `docs/found/Q357.md` records the deviation.
fn bad_comparer_message() -> String {
    "The comparison implementation cannot be used to sort: the comparator is not \
     a total preorder, which the pin answers with an ArgumentException from \
     ArraySortHelper.Sort."
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ints(values: &[i32]) -> Vec<LslValue> {
        values.iter().map(|v| LslValue::Int(*v)).collect()
    }

    fn strs(values: &[&str]) -> Vec<LslValue> {
        values
            .iter()
            .map(|v| LslValue::Str((*v).to_string()))
            .collect()
    }

    /// Equal keys are permuted by the partition scan, which is what makes the
    /// pin's order unreachable by a stable sort: `SwapIfGreater` never fires on
    /// two elements that compare equal, but `PickPivotAndPartition` still swaps
    /// across them. The payloads differ so the permutation is visible; the exact
    /// sequence is what the recording pins, and this test pins only that the
    /// port is a permutation and not the input order.
    #[test]
    fn equal_keys_are_permuted_by_the_partition() {
        // Stride 2 keeps the key in element 0 and the payload in element 1, and
        // every key is the same 5, so every pair the comparator sees is Equal.
        let payloads: Vec<String> = (0..20).map(|i| format!("k{i}")).collect();
        let src: Vec<LslValue> = payloads
            .iter()
            .flat_map(|payload| vec![LslValue::Int(5), LslValue::Str(payload.clone())])
            .collect();
        let sorted = ll_list_sort(&src, 2, 1).expect("no refusal");
        assert_eq!(sorted.len(), src.len());

        let payloads_of = |values: &[LslValue]| -> Vec<String> {
            values
                .chunks(2)
                .map(|chunk| {
                    assert!(
                        chunk[0] == LslValue::Int(5),
                        "the key moved or changed: {:?}",
                        chunk[0]
                    );
                    match &chunk[1] {
                        LslValue::Str(text) => text.clone(),
                        other => panic!("a payload is missing: {other:?}"),
                    }
                })
                .collect()
        };

        let got = payloads_of(&sorted);
        // Both sides sorted the same way, or the check compares a lexicographic
        // order against the input's numeric one and can never pass.
        let mut sorted_payloads = got.clone();
        sorted_payloads.sort();
        let mut input_payloads = payloads.clone();
        input_payloads.sort();
        assert_eq!(
            sorted_payloads, input_payloads,
            "every payload survived the sort"
        );
        assert_ne!(got, payloads, "a stable sort would answer the input order");
    }

    /// A stride that does not divide the length drops the tail (16163,
    /// 16184-16187): seven elements at stride 2 answer six. The sort is over
    /// whole chunks, so the tail element is gone and the three chunks are ordered
    /// by their own first element — 5, 7, 9 — and not by their elements sorted
    /// between themselves. `sort_ragged_tail_dropped` in
    /// `fixtures/script-oracle/sort.txt` is the pin's answer to this exact input,
    /// `6|5|2|7|3|9|1`.
    ///
    /// (Q357: expected `[1, 2, 3, 5, 7, 8]` at the first pass, which is neither
    /// the chunk order nor the input without its tail.)
    #[test]
    fn a_ragged_stride_drops_the_tail() {
        let src = ints(&[7, 3, 9, 1, 5, 2, 8]);
        let out = ll_list_sort(&src, 2, 1).expect("no refusal");
        assert_eq!(
            out,
            ints(&[5, 2, 7, 3, 9, 1]),
            "the chunks in key order, and the 8 dropped"
        );
    }

    /// A stride under 1 becomes 1 (16161), and a stride wider than the source
    /// leaves no whole chunk, so the answer is the empty list.
    #[test]
    fn the_stride_clamp_and_the_empty_chunk_count() {
        let src = ints(&[3, 1, 2]);
        assert_eq!(
            ll_list_sort(&src, 0, 1).expect("no refusal"),
            ints(&[1, 2, 3]),
            "stride 0 becomes 1"
        );
        assert_eq!(
            ll_list_sort(&src, -5, 1).expect("no refusal"),
            ints(&[1, 2, 3]),
            "a negative stride becomes 1"
        );
        assert_eq!(
            ll_list_sort(&src, 7, 1).expect("no refusal"),
            Vec::<LslValue>::new(),
            "no whole chunk"
        );
    }

    /// The strided body clamps a stride under 1 the same way (16327), and the
    /// clamp is what makes index 0 delegate instead of answering the empty list:
    /// clamped to 1, `stride_index` 0 passes the `>= stride` test at 16333 and
    /// reaches 16335, while an unclamped stride of 0 fails it at once. A negative
    /// index counts from the clamped stride, so -1 becomes 0 and delegates too.
    /// The first four assertions answer the sorted source and not the empty list,
    /// so dropping the clamp turns each of them red; the last one is the other
    /// half of the same line and answers the empty list either way, pinning that
    /// the clamp narrows the stride without widening the index range.
    #[test]
    fn the_strided_clamp_makes_index_zero_delegate() {
        let src = ints(&[3, 1, 2]);
        assert_eq!(
            ll_sort_list_strided(&src, 0, 0, 1).expect("no refusal"),
            ints(&[1, 2, 3]),
            "stride 0 with index 0 delegates to ll_list_sort"
        );
        assert_eq!(
            ll_sort_list_strided(&src, 0, -1, 1).expect("no refusal"),
            ints(&[1, 2, 3]),
            "a negative index counts from the clamped stride"
        );
        assert_eq!(
            ll_sort_list_strided(&src, -3, -1, 1).expect("no refusal"),
            ints(&[1, 2, 3]),
            "a negative stride clamps to 1 as well"
        );
        assert_eq!(
            ll_sort_list_strided(&src, 0, 0, 2).expect("no refusal"),
            ints(&[1, 2, 3]),
            "the delegation takes llListSort's rule, so ascending 2 ascends"
        );
        // The clamp does not widen the index range: with stride 1 the only index
        // in [-1, 1) is -1, which becomes 0, so index 1 is still out of range.
        assert_eq!(
            ll_sort_list_strided(&src, 0, 1, 1).expect("no refusal"),
            Vec::<LslValue>::new(),
            "index 1 is outside [-stride, stride) at stride 1"
        );
    }

    /// An empty source is the empty list, whatever the stride (16161).
    #[test]
    fn an_empty_source_is_the_empty_list() {
        assert_eq!(
            ll_list_sort(&[], 3, 1).expect("no refusal"),
            Vec::<LslValue>::new()
        );
        assert_eq!(
            ll_sort_list_strided(&[], 3, 1, 1).expect("no refusal"),
            Vec::<LslValue>::new()
        );
    }

    /// Any non-zero `ascending` sorts ascending, including 2 and -1 (16180,
    /// 16181); zero sorts descending.
    #[test]
    fn only_zero_ascending_descends() {
        let src = ints(&[3, 1, 2]);
        for ascending in [1, 2, -1, 99] {
            assert_eq!(
                ll_list_sort(&src, 1, ascending).expect("no refusal"),
                ints(&[1, 2, 3]),
                "ascending {ascending} ascends"
            );
        }
        assert_eq!(
            ll_list_sort(&src, 1, 0).expect("no refusal"),
            ints(&[3, 2, 1]),
            "ascending 0 descends"
        );
    }

    /// The numeric branch: a key text that parses compares as a number, so
    /// "10" answers above "9" where an ordinal compare would answer below.
    #[test]
    fn numeric_key_texts_compare_as_numbers() {
        let src = strs(&["10", "9", "100", "1"]);
        assert_eq!(
            ll_list_sort(&src, 1, 1).expect("no refusal"),
            strs(&["1", "9", "10", "100"]),
            "ordinal text order would be 1, 10, 100, 9"
        );
    }

    /// The ordinal branch, and the culture the parse reads: en-US takes a
    /// grouping comma, so "1,000" parses and compares as one thousand.
    #[test]
    fn a_grouped_number_text_is_numeric_and_a_word_is_ordinal() {
        let src = strs(&["1,000", "999", "abc", "10"]);
        // "1,000" and "10" and "999" parse; "abc" does not, so it compares
        // ordinally against their text: 'a' is above every digit.
        let out = ll_list_sort(&src, 1, 1).expect("no refusal");
        assert_eq!(
            out,
            strs(&["10", "999", "1,000", "abc"]),
            "the numbers ascending, then the word"
        );
    }

    /// `llSortListStrided`'s guards: a ragged length is the source unchanged, a
    /// bad stride index is the empty list, and index 0 delegates
    /// (16330-16335).
    #[test]
    fn the_strided_guards() {
        let src = ints(&[1, 2, 3, 4, 5]);
        assert_eq!(
            ll_sort_list_strided(&src, 2, 1, 1).expect("no refusal"),
            src,
            "a length that is not a whole number of strides is unchanged"
        );
        // The index guards need a length that is a whole number of strides: the
        // ragged check at 16330 runs before the index is read, so a bad index
        // over a ragged length answers the source and not the empty list.
        let whole = ints(&[1, 2, 3, 4, 5, 6]);
        assert_eq!(
            ll_sort_list_strided(&whole, 3, 3, 1).expect("no refusal"),
            Vec::<LslValue>::new(),
            "an index at the stride is empty"
        );
        assert_eq!(
            ll_sort_list_strided(&whole, 3, -4, 1).expect("no refusal"),
            Vec::<LslValue>::new(),
            "an index past -stride is empty"
        );
        // A bad index over a ragged length is the source, because 16330 answers
        // first. `strided_ragged_length_unchanged` and
        // `strided_index_at_the_stride` in the recording are the pin's two halves.
        assert_eq!(
            ll_sort_list_strided(&src, 3, 5, 1).expect("no refusal"),
            src,
            "the ragged check answers before the index is read"
        );
        // Index 0 delegates, so ascending 2 ascends here and not at index 1. The
        // chunks are (3,1) and (1,2), whose keys 3 and 1 sort to 1 and 3, and the
        // answer is each chunk whole: 1,2,3,1.
        let pairs: Vec<LslValue> = vec![
            LslValue::Int(3),
            LslValue::Int(1),
            LslValue::Int(1),
            LslValue::Int(2),
        ];
        assert_eq!(
            ll_sort_list_strided(&pairs, 2, 0, 2).expect("no refusal"),
            vec![
                LslValue::Int(1),
                LslValue::Int(2),
                LslValue::Int(3),
                LslValue::Int(1)
            ],
            "index 0 delegates to llListSort, which ascends on any non-zero"
        );
    }

    /// A negative stride index counts from the end (16332), and index -1 of a
    /// stride of 2 reads the second element of each group.
    #[test]
    fn a_negative_index_counts_from_the_end() {
        let groups: Vec<LslValue> = vec![
            LslValue::Int(2),
            LslValue::Int(9),
            LslValue::Int(1),
            LslValue::Int(8),
            LslValue::Int(3),
            LslValue::Int(7),
        ];
        // -1 of stride 2 is index 1: sort by the second element, ascending 1.
        // The groups are (2,9), (1,8) and (3,7), whose keys 9, 8 and 7 sort to 7,
        // 8 and 9, so the answer is each group whole: 3,7,1,8,2,9.
        // `strided_index_negative_counts_from_the_end` in the recording is the
        // pin's answer to the same shape with string payloads.
        assert_eq!(
            ll_sort_list_strided(&groups, 2, -1, 1).expect("no refusal"),
            vec![
                LslValue::Int(3),
                LslValue::Int(7),
                LslValue::Int(1),
                LslValue::Int(8),
                LslValue::Int(2),
                LslValue::Int(9),
            ],
            "the groups ordered by their second element"
        );
    }

    /// Only `ascending == 1` ascends at an index other than zero; 2 and 0 both
    /// negate the comparison (16356).
    #[test]
    fn only_one_ascends_at_a_non_zero_index() {
        let groups: Vec<LslValue> = vec![
            LslValue::Int(1),
            LslValue::Int(3),
            LslValue::Int(2),
            LslValue::Int(2),
            LslValue::Int(3),
            LslValue::Int(1),
        ];
        assert_eq!(
            ll_sort_list_strided(&groups, 2, 0, 1).expect("no refusal")[0],
            LslValue::Int(1),
            "ascending, at the delegating index"
        );
        let by_second = ll_sort_list_strided(&groups, 2, 1, 1).expect("no refusal");
        assert_eq!(by_second[1], LslValue::Int(1), "ascending == 1 ascends");
        let down = ll_sort_list_strided(&groups, 2, 1, 2).expect("no refusal");
        assert_eq!(down[1], LslValue::Int(3), "ascending 2 descends");
        let zero = ll_sort_list_strided(&groups, 2, 1, 0).expect("no refusal");
        assert_eq!(zero[1], LslValue::Int(3), "ascending 0 descends too");
    }

    /// The type arms pick the rule by the two elements' types (16352-16355):
    /// two ints compare as ints, so 9 answers below 10, and an int against a
    /// string falls to the ordinal text, whose "10" is below "z".
    ///
    /// The arms run only at a non-zero index. `stride_index` 0 delegates to
    /// `ll_list_sort` (16335), and its hybrid compare answers the same 9, 10,
    /// "z" for these three keys, so a test reading index 0 passes with either
    /// comparator and proves nothing about which one ran.
    #[test]
    fn the_type_arms_pick_the_rule() {
        let groups: Vec<LslValue> = vec![
            LslValue::Int(1),
            LslValue::Int(10),
            LslValue::Int(2),
            LslValue::Int(9),
            LslValue::Int(3),
            LslValue::Str("z".into()),
        ];
        // The key is at index 1 and the call reads index 1, because index 0
        // delegates to `ll_list_sort` (16335) and never reaches the arms this
        // test is named for. The three keys are 10, 9 and "z": the two integers
        // take the `va is int` arm and compare 9 below 10 by value, and the
        // string takes the ordinal fall-through, whose text "10" is below "z"
        // because '1' (U+0031) is below 'z' (U+007A).
        //
        // Comparing the integer arm by the ordinal text of its two numbers would
        // answer 10, 9, "z" instead, because '1' is below '9', so the mutation
        // fails here rather than passing. (Q357: the first pass read index 0
        // over a layout whose key was at index 0, which is the delegation the
        // recording's six type-arm cases had to be moved off as well.)
        let out = ll_sort_list_strided(&groups, 2, 1, 1).expect("no refusal");
        assert_eq!(
            out,
            vec![
                LslValue::Int(2),
                LslValue::Int(9),
                LslValue::Int(1),
                LslValue::Int(10),
                LslValue::Int(3),
                LslValue::Str("z".into()),
            ],
            "the ints by value, the string ordinally above them, each group whole"
        );
    }

    /// A float key compares by value through `CompareTo`, so a NaN sorts below
    /// every value (16352, Q357's probe). The three keys are 1.0, NaN and -0.0
    /// and no two of them are equal to `CompareTo`, so the order is determined
    /// and not left to the algorithm the way two zeros would have been.
    ///
    /// (Q357: the first pass read `stride_index` 0, which delegates to
    /// `ll_list_sort` and never reaches this arm, and closed on
    /// `assert_eq!(rest.len(), 2)`, which cannot fail because `gather` preserves
    /// the length. Both are gone.)
    #[test]
    fn float_keys_compare_by_value_with_nan_below() {
        let groups: Vec<LslValue> = vec![
            LslValue::Int(1),
            LslValue::Float(1.0),
            LslValue::Int(2),
            LslValue::Float(f32::NAN),
            LslValue::Int(3),
            LslValue::Float(-0.0),
        ];
        // Index 1, for the reason `the_type_arms_pick_the_rule` gives.
        let out = ll_sort_list_strided(&groups, 2, 1, 1).expect("no refusal");
        // The group order is pinned by the payloads, which are ints and compare.
        // It is not pinned by comparing `out` against a vector holding the NaN:
        // `LslValue`'s `PartialEq` is derived, so that comparison reaches
        // `f32::PartialEq` and a NaN is not equal to the same NaN, and the
        // assertion fails with left and right printing as the same six elements.
        let payloads: Vec<i32> = out
            .chunks(2)
            .map(|group| match &group[0] {
                LslValue::Int(value) => *value,
                other => panic!("the payload should be an int, got {other:?}"),
            })
            .collect();
        assert_eq!(
            payloads,
            vec![2, 3, 1],
            "the NaN group first, then -0.0 below 1.0, each group whole"
        );
        // Each key is then checked on its own: the NaN by `is_nan`, the other
        // two by value, and the order is 2's group, 3's, 1's.
        let keys: Vec<&LslValue> = out.chunks(2).map(|group| &group[1]).collect();
        let LslValue::Float(nan) = keys[0] else {
            panic!("the first key should be a float, got {:?}", keys[0])
        };
        assert!(nan.is_nan(), "NaN sorts below every value, got {nan}");
        let LslValue::Float(negative_zero) = keys[1] else {
            panic!("the second key should be a float, got {:?}", keys[1])
        };
        assert_eq!(*negative_zero, -0.0, "-0.0 is below 1.0");
        let LslValue::Float(one) = keys[2] else {
            panic!("the third key should be a float, got {:?}", keys[2])
        };
        assert_eq!(*one, 1.0, "1.0 is above -0.0");
        // The NaN branch of `compare_to_f32` is what puts NaN first: Rust's
        // `partial_cmp` answers None for a NaN and an unguarded sort would panic,
        // so the arm answers Less and Greater by hand. Both directions are
        // checked because the sort above only ever asks one of them.
        assert!(
            net::compare_to_f32(f32::NAN, 1.0) == Ordering::Less
                && net::compare_to_f32(1.0, f32::NAN) == Ordering::Greater,
            "the arm answers both directions"
        );
    }

    /// `llListSortStrided` is `llSortListStrided` under the SL name
    /// (21554-21555): one body, so the two answer the same for every argument.
    #[test]
    fn the_strided_alias_answers_the_same() {
        let groups: Vec<LslValue> = vec![
            LslValue::Int(3),
            LslValue::Int(1),
            LslValue::Int(1),
            LslValue::Int(2),
        ];
        for (stride, index, ascending) in [(2, 0, 1), (2, 0, 2), (2, 1, 1), (2, 1, 0), (2, -1, 1)] {
            assert_eq!(
                ll_list_sort_strided(&groups, stride, index, ascending).expect("no refusal"),
                ll_sort_list_strided(&groups, stride, index, ascending).expect("no refusal"),
                "stride {stride} index {index} ascending {ascending}"
            );
        }
    }

    /// The vector and rotation elements take the ordinal fall-through, and the
    /// text is OpenMetaverse's override: `<x, y, z>` and `<x, y, z, w>`, each
    /// component by the same float text.
    #[test]
    fn the_openmetaverse_elements_render_their_override() {
        assert_eq!(
            element_text_of(&LslValue::Vector([1.0, 2.0, 3.0])),
            "<1, 2, 3>"
        );
        assert_eq!(
            element_text_of(&LslValue::Vector([1e20, 0.0, 0.0])),
            "<1E+20, 0, 0>",
            "the probe read exactly this"
        );
        assert_eq!(
            element_text_of(&LslValue::Rotation([0.0, 0.0, 0.0, 1.0])),
            "<0, 0, 0, 1>"
        );
        assert_eq!(
            element_text_of(&LslValue::Float(f32::NEG_INFINITY)),
            "-∞",
            "the en-US symbol, not the invariant word"
        );
        assert_eq!(element_text_of(&LslValue::Int(-2147483648)), "-2147483648");
    }

    /// The ordinal compare reads UTF-16 code units, not UTF-8 bytes, and the two
    /// orders part company on every supplementary character against a
    /// U+0800..U+FFFF one: a supplementary character's high surrogate is
    /// D800..DBFF, below the other's unit, while its UTF-8 starts with F0..F4,
    /// above the other's E0..EF.
    #[test]
    fn the_ordinal_compare_reads_code_units() {
        let astral = "\u{1F98A}"; // fox face, the surrogate pair D83E DD8A
        let private = "\u{FFFD}"; // one unit, EF BF BD in UTF-8
        assert!(
            ordinal(astral, private) == Ordering::Less,
            "U+D83E orders below U+FFFD in UTF-16"
        );
        assert!(
            astral.as_bytes() > private.as_bytes(),
            "while the UTF-8 bytes say the opposite: F0 is above EF"
        );
        // The same parting at the first code point of the supplementary planes.
        let high = "\u{10000}"; // D800 DC00 in UTF-16, F0 90 80 80 in UTF-8
        assert_eq!(
            ordinal(high, private),
            Ordering::Less,
            "U+D800 < U+FFFD in UTF-16"
        );
        assert!(
            high.as_bytes() > private.as_bytes(),
            "while the UTF-8 bytes say the opposite, which is why the port \
             compares code units"
        );
    }

    /// The source bound is charged before anything is allocated
    /// (`script.sort-items`).
    #[test]
    fn the_source_bound_is_charged_before_the_allocation() {
        let src = vec![LslValue::Int(1); (SORT_ITEMS as usize) + 1];
        let err = ll_list_sort(&src, 1, 1).expect_err("the refusal");
        assert_eq!(
            err,
            ListSortError::OverBudget {
                id: SCRIPT_SORT_ITEMS,
                observed: SORT_ITEMS + 1,
            }
        );
        assert_eq!(
            ll_sort_list_strided(&src, 2, 0, 1).expect_err("the refusal"),
            ListSortError::OverBudget {
                id: SCRIPT_SORT_ITEMS,
                observed: SORT_ITEMS + 1,
            }
        );
        // A source at the cap is kept.
        let at_cap = vec![LslValue::Int(1); SORT_ITEMS as usize];
        assert_eq!(
            ll_list_sort(&at_cap, 1, 1).expect("no refusal").len(),
            SORT_ITEMS as usize
        );
    }

    /// The hybrid compare's three relations on a mixed list are consistent and not
    /// a cycle: "9" is below "10" numerically and both are below "abc"
    /// ordinally, because '9' (U+0039) and '1' (U+0031) are below 'a' (U+0061).
    /// So the call answers, in that order, and insertion sort — which is what
    /// nine chunks route to, `INTROSORT_SIZE_THRESHOLD` being sixteen — keeps the
    /// three of each key in the order they came.
    ///
    /// This is not a refusal case and cannot be: nine elements never enter
    /// `pick_pivot_and_partition`, the only producer of `SortFailure`, and the
    /// relations are consistent besides. The refusal is
    /// `dotnet_sort::tests::a_comparator_that_is_not_reflexive_is_refused`, and
    /// `dotnet_sort.rs`'s module docs say why no input through this comparator
    /// was found to reach it. (Q357: named
    /// `a_cyclic_compare_is_refused_rather_than_panicking` at the first pass,
    /// over an input that neither cycles nor reaches the scan, and asserting
    /// neither outcome.)
    #[test]
    fn the_hybrid_compare_of_a_mixed_list_is_consistent() {
        let src = strs(&["10", "9", "abc", "10", "9", "abc", "10", "9", "abc"]);
        let out = ll_list_sort(&src, 1, 1).expect("a consistent comparator answers");
        let texts: Vec<&str> = out
            .iter()
            .map(|value| match value {
                LslValue::Str(text) => text.as_str(),
                other => panic!("the list answers strings, not {other:?}"),
            })
            .collect();
        assert_eq!(
            texts,
            vec!["9", "9", "9", "10", "10", "10", "abc", "abc", "abc"]
        );
    }
}
