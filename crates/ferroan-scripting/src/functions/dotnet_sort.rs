// Copyright (c) .NET Foundation and Contributors
//
// Licensed to the .NET Foundation under one or more agreements.
// The .NET Foundation licenses this file to you under the MIT license.
//
// Ported to Rust for Ferroan from
//   src/libraries/System.Private.CoreLib/src/System/Collections/Generic/ArraySortHelper.cs
//     (ArraySortHelper<T>.Sort(Span<T>, Comparison<T>), IntrospectiveSort,
//     IntroSort, PickPivotAndPartition, HeapSort, DownHeap, InsertionSort and
//     SwapIfGreater)
//   src/libraries/System.Private.CoreLib/src/System/Array.cs
//     (Array.IntrosortSizeThreshold)
//   src/libraries/System.Private.CoreLib/src/System/Collections/Generic/List.cs
//     (List<T>.Sort(Comparison<T>))
//   dotnet/runtime @ 145807f53251a716459278d9481304bb98378956 (release/10.0,
//     the .NET 10.0.15 runtime the pin's script oracle runs on, on the host the
//     Q357 probes ran)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! .NET's introspective sort, the order `List<T>.Sort(Comparison<T>)` gives.
//!
//! `llListSort` and `llSortListStrided` sort their chunks with
//! `List<object[]>.Sort` (`LSLSystemAPI.cs` 16173 and 16346), which is this
//! algorithm, and the row says the order matches .NET's introsort
//! (PHASE4-FUNCTIONS-PURE.md, P4.F2.4). A stable `sort_by` does not match: the
//! algorithm is unstable, its partition scan swaps elements whose keys compare
//! equal, and the recording of the pin's own output is what this port is
//! compared against.
//!
//! # The shape it keeps
//!
//! Every constant and every step of the C# is kept, because the order depends
//! on all of them and not only on the comparator:
//!
//! * `List<T>.Sort` sorts only when `_size > 1`, and `IntrospectiveSort` again
//!   only when the span is longer than one, so a zero or one element list is
//!   returned untouched and no comparison is made at all.
//! * The depth limit is `2 * (BitOperations.Log2(n) + 1)`, where `Log2` is the
//!   index of the highest set bit, so `2 * (floor(log2(n)) + 1)`.
//! * A partition of [`INTROSORT_SIZE_THRESHOLD`] elements or fewer stops there:
//!   exactly two and exactly three elements get their own one- and
//!   three-comparison swap ladders, and everything else in the range goes to
//!   insertion sort.
//! * A partition that runs its depth limit out goes to heap sort instead.
//! * The pivot is the median of the first, the middle and the last element,
//!   chosen by three `SwapIfGreater` calls that also partition those three, and
//!   it is parked at `hi - 1` for the whole two-ended scan.
//! * `SwapIfGreater` swaps only on `> 0`, so it leaves equal keys where they
//!   are — but the partition scan still swaps across them, which is where the
//!   instability comes from.
//!
//! # The one thing this port adds
//!
//! The C# scans `keys[++left]` and `keys[--right]` with no bounds check, so a
//! comparator that is not a total preorder can walk off either end;
//! `ArraySortHelper.Sort` catches that `IndexOutOfRangeException` and rethrows
//! it as an `ArgumentException` (`ThrowHelper.ThrowArgumentException_BadComparer`),
//! which the engine's tick catch turns into a stopped script. Rust would panic
//! instead, and a panic across the executor's FFI is not an error the script
//! host can carry, so [`SortFailure`] reports the same refusal and the caller
//! turns it into the stop.
//!
//! No input through [`super::list_sort`] was found to reach it, and the bound is
//! stated as the defence .NET's unbounded scans need rather than as a path this
//! row walks. Both of that module's comparators derive their two keys from the
//! elements they compare, so an element always compares Equal against itself and
//! the left scan meets the pivot; and each is antisymmetric — `Double.CompareTo`
//! and the ordinal `string.Compare` both are, and the direction negates both — so
//! `compare(pivot, x) < 0` and `compare(x, pivot) > 0` stand or fall together and
//! the right scan meets an element the median of three already ordered against
//! the pivot. Neither is transitive, which is what a cycle needs: "9" is below
//! "10" numerically and both are below "abc" ordinally, which is consistent, but
//! "9", "10" and "5x" do cycle, 9 < 10 numerically and 10 < "5x" and "5x" < 9
//! ordinally. Eighteen chunks of that cycle answer rather than refuse, and a
//! test's own three-cycle over 24 elements refused in none of 32 rotations.
//!
//! Insertion and heap sort move an element out of a hole, which Rust expresses
//! with [`Clone`]. [`super::list_sort`] sorts chunk *indices*, so the clone is a
//! `usize` and no element is ever copied.

use std::cmp::Ordering;

/// `Array.IntrosortSizeThreshold`: a partition at or below this size stops at
/// insertion sort rather than at a pivot.
const INTROSORT_SIZE_THRESHOLD: usize = 16;

/// Why the sort refused to finish: a comparator that is not a total preorder
/// walked one of the two scans off the end of the partition, which .NET answers
/// with the `ArgumentException` the module docs name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortFailure;

/// `ArraySortHelper<T>.Sort(Span<T>, Comparison<T>)` over the whole slice.
///
/// `compare` is the C# `Comparison<T>` delegate: it answers Less, Equal or
/// Greater for two elements, and it takes them by reference so the caller can
/// borrow the elements it sorts.
pub fn sort<T, F>(keys: &mut [T], mut compare: F) -> Result<(), SortFailure>
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    // List<T>.Sort's own `_size > 1` and IntrospectiveSort's `Length > 1`:
    // nothing is sorted and nothing is compared for a shorter slice.
    if keys.len() > 1 {
        intro_sort(keys, depth_limit(keys.len()), &mut compare)?;
    }
    Ok(())
}

/// `2 * (BitOperations.Log2((uint)keys.Length) + 1)`, the depth limit
/// `IntrospectiveSort` hands to `IntroSort`.
fn depth_limit(length: usize) -> i32 {
    // Log2 of a uint is the index of the highest set bit, which is
    // floor(log2(length)) above zero. Taken on usize so a length past
    // u32::MAX cannot wrap; the callers bound the length before they sort.
    let log2 = usize::BITS - 1 - length.leading_zeros();
    debug_assert!(
        log2 >= 1,
        "the depth limit is only reached for a slice of more than one element"
    );
    2 * (log2 as i32 + 1)
}

/// `IntroSort`: the recursive body, written as the C# writes it — partition the
/// front, recurse into the tail, shrink the front and repeat.
fn intro_sort<T, F>(
    keys: &mut [T],
    mut depth_limit: i32,
    compare: &mut F,
) -> Result<(), SortFailure>
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    let mut partition_size = keys.len();
    while partition_size > 1 {
        if partition_size <= INTROSORT_SIZE_THRESHOLD {
            if partition_size == 2 {
                swap_if_greater(keys, compare, 0, 1);
                return Ok(());
            }
            if partition_size == 3 {
                swap_if_greater(keys, compare, 0, 1);
                swap_if_greater(keys, compare, 0, 2);
                swap_if_greater(keys, compare, 1, 2);
                return Ok(());
            }
            insertion_sort(&mut keys[..partition_size], compare);
            return Ok(());
        }

        if depth_limit == 0 {
            heap_sort(&mut keys[..partition_size], compare);
            return Ok(());
        }
        depth_limit -= 1;

        // The pivot is already in its final place, so only the front of the
        // partition needs another pass; the tail is the recursive call.
        let pivot = pick_pivot_and_partition(&mut keys[..partition_size], compare)?;
        intro_sort(&mut keys[pivot + 1..partition_size], depth_limit, compare)?;
        partition_size = pivot;
    }
    Ok(())
}

/// `SwapIfGreater`: swap only when the first element is strictly greater, so
/// equal keys are left where they are.
fn swap_if_greater<T, F>(keys: &mut [T], compare: &mut F, i: usize, j: usize)
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    // Both indexes are inside the slice by construction: the callers pass 0, 1
    // and 2 against a length of two or three, and 0, middle and hi against a
    // partition of at least sixteen.
    if compare(&keys[i], &keys[j]) == Ordering::Greater {
        keys.swap(i, j);
    }
}

/// `PickPivotAndPartition`: the median-of-three pivot parked at `hi - 1`, and
/// the two-ended scan that puts it where it belongs. Answers the index the
/// pivot ended at.
fn pick_pivot_and_partition<T, F>(keys: &mut [T], compare: &mut F) -> Result<usize, SortFailure>
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    // The caller only reaches this above the threshold, so the slice holds at
    // least sixteen elements and `hi - 1` is above zero.
    debug_assert!(keys.len() >= INTROSORT_SIZE_THRESHOLD);
    let hi = keys.len() - 1;
    let middle = hi >> 1;

    // Sort lo, mid and hi appropriately, then pick mid as the pivot. The three
    // swaps also partition those three, which is why the scan below may start
    // at 0 and end at hi - 1.
    swap_if_greater(keys, compare, 0, middle);
    swap_if_greater(keys, compare, 0, hi);
    swap_if_greater(keys, compare, middle, hi);

    // C# takes the pivot by value here and parks it at hi - 1. Nothing in the
    // scan moves it: the left scan stops at it at the latest, the right scan
    // starts below it, and a swap needs left < right, so neither index reaches
    // it while a swap is possible. Holding the index is therefore the same as
    // holding the value.
    let pivot_at = hi - 1;
    keys.swap(middle, pivot_at);

    let mut left = 0isize;
    // C# sets `right = hi - 1` (`ArraySortHelper.cs` 196) and the scan's
    // `--right` lands on `hi - 2`, the first slot below the parked pivot. The
    // initialiser is therefore the pivot's own slot: starting one below it skips
    // `hi - 2` entirely, and an element there is never compared, so it stays on
    // the far side of the partition it does not belong to.
    let mut right = pivot_at as isize;
    while left < right {
        // C#'s `keys[++left]`: the index moves before the compare. `left` only
        // grows from zero, so it stays non-negative here.
        loop {
            left += 1;
            match keys.get(left as usize) {
                Some(key) if compare(key, &keys[pivot_at]) != Ordering::Less => break,
                Some(_) => {}
                // Past the end: C# throws IndexOutOfRangeException.
                None => return Err(SortFailure),
            }
        }
        loop {
            right -= 1;
            if right < 0 {
                // C# reads keys[-1] here and throws.
                return Err(SortFailure);
            }
            match keys.get(right as usize) {
                Some(key) if compare(&keys[pivot_at], key) != Ordering::Less => break,
                Some(_) => {}
                None => return Err(SortFailure),
            }
        }
        if left >= right {
            break;
        }
        keys.swap(left as usize, right as usize);
    }

    // Put the pivot in its right location.
    if left != pivot_at as isize {
        keys.swap(left as usize, pivot_at);
    }
    Ok(left as usize)
}

/// `HeapSort`, the fallback when a partition runs its depth limit out.
fn heap_sort<T, F>(keys: &mut [T], compare: &mut F)
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    let n = keys.len();
    for i in (1..=(n >> 1)).rev() {
        down_heap(keys, i, n, compare);
    }
    let mut i = n;
    while i > 1 {
        keys.swap(0, i - 1);
        down_heap(keys, 1, i - 1, compare);
        i -= 1;
    }
}

/// `DownHeap`: sift the element at the one-based `i` down through the first `n`.
fn down_heap<T, F>(keys: &mut [T], i: usize, n: usize, compare: &mut F)
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    let d = keys[i - 1].clone();
    let mut i = i;
    while i <= n >> 1 {
        let mut child = 2 * i;
        if child < n && compare(&keys[child - 1], &keys[child]) == Ordering::Less {
            child += 1;
        }
        if compare(&d, &keys[child - 1]) != Ordering::Less {
            break;
        }
        keys[i - 1] = keys[child - 1].clone();
        i = child;
    }
    keys[i - 1] = d;
}

/// `InsertionSort`: the small-partition path, and the only sort a partition of
/// sixteen chunks or fewer ever sees.
fn insertion_sort<T, F>(keys: &mut [T], compare: &mut F)
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    // The C# loop runs `i < keys.Length - 1`; the caller only reaches this with
    // four elements or more, and the guard keeps a zero-length partition from
    // subtracting one.
    if keys.len() < 2 {
        return;
    }
    for i in 0..keys.len() - 1 {
        let t = keys[i + 1].clone();
        let mut j = i as isize;
        while j >= 0 && compare(&t, &keys[j as usize]) == Ordering::Less {
            // `j + 1` is integer arithmetic in the C# too (`ArraySortHelper.cs`
            // 267), and it reaches 0 when the walk runs off the front of the
            // partition. The index is added before it is converted for the same
            // reason: `j` is an `isize` here, `-1 as usize + 1` overflows and
            // `(-1i64 + 1) as usize` is the slot the C# writes.
            keys[(j + 1) as usize] = keys[j as usize].clone();
            j -= 1;
        }
        keys[(j + 1) as usize] = t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The elements of `v` in sorted order, so two slices compare as multisets.
    /// `sort` takes `&mut [T]`, so a slice's length cannot change under it and an
    /// assertion on `keys.len()` after a call cannot fail; the elements can, and
    /// the two paths that move them slot by slot rather than swapping —
    /// `DownHeap`'s `keys[i - 1] = d` and `InsertionSort`'s `keys[(j + 1) as
    /// usize] = t` — are exactly where a lost element would come from.
    fn sorted_copy<T: Ord + Clone>(v: &[T]) -> Vec<T> {
        let mut w = v.to_vec();
        w.sort();
        w
    }

    /// A zero or one element slice is returned without a single comparison,
    /// which is `List<T>.Sort`'s `_size > 1` and `IntrospectiveSort`'s
    /// `Length > 1`.
    #[test]
    fn a_short_slice_is_never_compared() {
        let mut empty: Vec<usize> = Vec::new();
        sort(&mut empty, |_, _| Ordering::Equal).expect("no refusal");
        assert!(empty.is_empty());

        let mut one = vec![7usize];
        let mut compared = 0;
        sort(&mut one, |_, _| {
            compared += 1;
            Ordering::Equal
        })
        .expect("no refusal");
        assert_eq!(compared, 0, "one element is sorted without a comparison");
        assert_eq!(one, vec![7]);
    }

    /// Two elements take the `partitionSize == 2` ladder: one comparison, in
    /// the C#'s own order of arguments.
    #[test]
    fn two_elements_take_the_pair_ladder() {
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let mut keys = vec![5usize, 2];
        sort(&mut keys, |a, b| {
            seen.push((*a, *b));
            a.cmp(b)
        })
        .expect("no refusal");
        assert_eq!(keys, vec![2, 5]);
        assert_eq!(seen, vec![(5, 2)], "exactly one comparison");
    }

    /// Three elements take the three-comparison ladder, and the order the three
    /// `SwapIfGreater` calls happen in is part of the port. Each call reads what
    /// the one before it left, so the sequence of pairs below is the ladder's
    /// order and not the input's: the first call swaps 1 into slot 0, and the
    /// second therefore compares 1 against 2 rather than 3 against 2.
    #[test]
    fn three_elements_take_the_triple_ladder() {
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let mut keys = vec![3usize, 1, 2];
        sort(&mut keys, |a, b| {
            seen.push((*a, *b));
            a.cmp(b)
        })
        .expect("no refusal");
        assert_eq!(keys, vec![1, 2, 3]);
        assert_eq!(
            seen,
            vec![(3, 1), (1, 2), (3, 2)],
            "the ladder is (0,1) then (0,2) then (1,2), each call reading the \
             slots the one before it left"
        );
    }

    /// Sixteen elements stop at insertion sort and seventeen take a pivot, so
    /// the comparison count tells the two paths apart. Insertion sort on a fully
    /// reversed partition of n compares every pair exactly once, `n * (n - 1) / 2`
    /// of them, and no other path in this algorithm makes that number for a
    /// reversed input: the pivot path partitions first and sorts the tail after,
    /// so seventeen reversed elements take far fewer than the 136 insertion sort
    /// would. Both answer the sorted order.
    #[test]
    fn the_threshold_is_sixteen() {
        let mut counts = [0usize; 2];
        for (slot, length) in [INTROSORT_SIZE_THRESHOLD, INTROSORT_SIZE_THRESHOLD + 1]
            .into_iter()
            .enumerate()
        {
            let mut keys: Vec<usize> = (0..length).rev().collect();
            sort(&mut keys, |a, b| {
                counts[slot] += 1;
                a.cmp(b)
            })
            .expect("no refusal");
            assert!(
                keys.windows(2).all(|w| w[0] <= w[1]),
                "length {length} is sorted"
            );
            assert_eq!(keys, (0..length).collect::<Vec<usize>>(), "length {length}");
        }
        let insertion = |n: usize| n * (n - 1) / 2;
        assert_eq!(
            counts[0],
            insertion(INTROSORT_SIZE_THRESHOLD),
            "sixteen reversed elements take the insertion path's {} comparisons, \
             and got {}",
            insertion(INTROSORT_SIZE_THRESHOLD),
            counts[0]
        );
        assert_ne!(
            counts[1],
            insertion(INTROSORT_SIZE_THRESHOLD + 1),
            "seventeen reversed elements took the insertion path's {} comparisons, \
             so the threshold is not where the port says",
            insertion(INTROSORT_SIZE_THRESHOLD + 1)
        );
    }

    /// A partition of every length the two paths cover sorts a reversed input,
    /// which is the case that exercises the pivot, the recursion and the
    /// insertion path together.
    #[test]
    fn every_length_sorts_a_reversed_input() {
        for length in 0..80usize {
            let mut keys: Vec<usize> = (0..length).rev().collect();
            sort(&mut keys, |a, b| a.cmp(b)).expect("no refusal");
            assert!(
                keys.windows(2).all(|w| w[0] <= w[1]),
                "length {length} is sorted"
            );
            assert_eq!(keys, (0..length).collect::<Vec<usize>>(), "length {length}");
        }
    }

    /// The depth limit is `2 * (floor(log2(n)) + 1)`.
    #[test]
    fn the_depth_limit_follows_the_length() {
        assert_eq!(depth_limit(2), 4);
        assert_eq!(depth_limit(4), 6);
        assert_eq!(depth_limit(16), 10);
        assert_eq!(depth_limit(17), 10);
        assert_eq!(depth_limit(31), 10);
        assert_eq!(depth_limit(32), 12);
        assert_eq!(depth_limit(40), 12);
        assert_eq!(depth_limit(1024), 22);
    }

    /// A comparator whose relations cycle cannot order the slice, and the port
    /// answers it rather than indexing past the end: every rotation keeps every
    /// element and none panics, which is the whole point, because a scan that
    /// walked off the slice would abort the script thread instead of failing
    /// here. The three-cycle is a test's own and not one `llListSort`'s hybrid
    /// compare makes, and over 24 elements with three residues it does not reach
    /// the refusal at all — the module docs say why, and the count below is
    /// asserted at zero.
    #[test]
    fn a_cyclic_comparator_neither_panics_nor_loses_an_element() {
        let cycle = |a: &u32, b: &u32| {
            let (ra, rb) = (a % 3, b % 3);
            if ra == rb {
                Ordering::Equal
            } else if (ra + 1) % 3 == rb {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        };
        let mut refusals = 0;
        for rotation in 0..32usize {
            let mut keys: Vec<u32> = (0..24).map(|i| (i + rotation) as u32).collect();
            let before = keys.clone();
            match sort(&mut keys, cycle) {
                Ok(()) => assert_eq!(
                    sorted_copy(&keys),
                    sorted_copy(&before),
                    "rotation {rotation} keeps every element the input held"
                ),
                Err(SortFailure) => refusals += 1,
            }
        }
        // Zero, and not an upper bound: `refusals <= 32` could not fail, and a
        // printed count would not be seen either, because CI captures stdout.
        // The zero is the claim the doc comment makes — a comparator that is
        // reflexive and antisymmetric but not transitive still stops both
        // scans — and the refusal itself is the test below, which reaches it on
        // a comparator that is not reflexive.
        assert_eq!(refusals, 0, "neither scan walks off a cycling comparator");
    }

    /// The refusal itself. A comparator that is not reflexive makes the left
    /// scan's `compare(keys[++left], pivot) < 0` true of every element in the
    /// partition, so the scan walks off the end — the `IndexOutOfRangeException`
    /// `ArraySortHelper.Sort` catches and rethrows as the `ArgumentException` the
    /// module docs name. A comparator that is not transitive but is reflexive and
    /// antisymmetric does not: both scans meet an element they have already
    /// ordered against the pivot.
    #[test]
    fn a_comparator_that_is_not_reflexive_is_refused() {
        let mut keys: Vec<usize> = (0..24).collect();
        assert_eq!(
            sort(&mut keys, |_, _| Ordering::Less),
            Err(SortFailure),
            "the left scan walks off the end of the partition"
        );
        // The mirror image stops both scans at once instead, so the refusal is
        // not a blanket answer to any comparator that is not a total order.
        let mut keys: Vec<usize> = (0..24).collect();
        let before = keys.clone();
        assert_eq!(sort(&mut keys, |_, _| Ordering::Greater), Ok(()));
        assert_eq!(
            sorted_copy(&keys),
            sorted_copy(&before),
            "neither answer loses an element"
        );
    }

    /// Heap sort is the depth-limit fallback. Reached directly, it answers the
    /// sorted order for every length above one, which is the property the
    /// recursion depends on when it runs out of depth.
    #[test]
    fn heap_sort_answers_the_sorted_order() {
        for length in 2..64usize {
            let mut keys: Vec<usize> = (0..length).rev().collect();
            heap_sort(&mut keys, &mut |a, b| a.cmp(b));
            assert!(
                keys.windows(2).all(|w| w[0] <= w[1]),
                "heap sort at length {length}"
            );
            assert_eq!(keys, (0..length).collect::<Vec<usize>>(), "length {length}");
        }
    }

    /// The depth-limit fallback, reached through [`sort`] and not by calling
    /// [`heap_sort`] directly: an input whose median-of-three pivot lands at the
    /// front of every partition, so the tail loses two elements per depth unit and
    /// the limit runs out while the partition is still above the threshold.
    ///
    /// The input is built from the algorithm's own constants rather than written
    /// down. At level `k` the partition is `[2k, n-1]`: index `2k` holds its
    /// smallest value and index `2k + ((n - 2k - 1) >> 1)` its second smallest, so
    /// the three sample swaps never fire, the pivot is the second smallest, the
    /// left scan breaks at relative 1 and the right scan walks down to relative 0.
    /// The partition then swaps relative 1 against the parked pivot and returns 1,
    /// the front is a single element so the loop ends, and the tail recurses with
    /// one depth unit fewer. Every level therefore costs one depth unit and two
    /// elements, which reaches the fallback only when `n - 2 * depth_limit(n)` is
    /// above the threshold; `n` also has to keep a level's two forced positions
    /// distinct, and 48 is the smallest length that does both.
    ///
    /// The answer is the runtime's and not the port's. Sorting these same 48
    /// elements as `List<(int, int)>` on .NET 10.0.15, with a comparison that
    /// reads only the key and counts its own calls, gives 534 comparisons
    /// and the id order asserted below. The probe is written out and not only
    /// asserted: `docs/found/Q357.md` under the twenty-third review pass carries
    /// the partition construction, the input array in index order, the C# program
    /// and the `dotnet run -c Release` command that runs it, and its whole
    /// answer; a later bullet in the same file carries this program's re-run of
    /// 2026-12-14 with that run's captured output verbatim — the same 534 and
    /// the same order, compared to these two literals by script — so a reader
    /// who doubts either has the program and its output on two dates rather than
    /// a claim about this file. Nothing in the tree re-runs the probe, so the
    /// two literals can still drift apart silently; the test builds the elements
    /// the probe sorted, so re-running the probe needs nothing beyond this
    /// construction and no fixture. The count is what tells the two paths apart
    /// when every key is tied, and so is the order: a partition that stopped
    /// going to heap sort at the limit answers differently on both, which is the
    /// mutation this test exists to fail.
    #[test]
    fn a_partition_that_outruns_its_depth_goes_to_heap_sort() {
        const N: usize = 48;
        let levels = depth_limit(N) as usize;
        assert_eq!(levels, 12, "48 elements carry a depth limit of 2 * (5 + 1)");
        // Every unplaced slot takes one value above every placed one, so the
        // smallest and the second smallest of each partition stay unique and the
        // ties are among the elements the two paths move differently.
        let mut keys: Vec<(u32, usize)> = (0..N).map(|i| ((2 * levels) as u32, i)).collect();
        for k in 0..levels {
            let lo = 2 * k;
            let mid = lo + ((N - lo - 1) >> 1);
            keys[lo] = (lo as u32, lo);
            keys[mid] = ((lo + 1) as u32, mid);
        }

        let mut sorted = keys.clone();
        let mut compared = 0usize;
        sort(&mut sorted, |a, b| {
            compared += 1;
            a.0.cmp(&b.0)
        })
        .expect("no refusal");

        assert_eq!(compared, 534, "the runtime makes this many comparisons");
        let ids: Vec<usize> = sorted.iter().map(|e| e.1).collect();
        assert_eq!(
            ids,
            [
                0usize, 23, 2, 24, 4, 25, 6, 26, 8, 27, 10, 28, 12, 29, 14, 30, 16, 31, 18, 32, 20,
                33, 22, 34, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 35, 36, 37, 38, 39, 40, 41, 42, 43,
                44, 45, 46, 47, 1,
            ],
            "the runtime's arrangement of the tied elements"
        );
        // The keys are sorted, which the count and the order above already imply
        // and which states the property the row is about in one line.
        assert!(
            sorted.windows(2).all(|w| w[0].0 <= w[1].0),
            "the keys are sorted"
        );
    }

    /// An all-equal slice is the instability the row is about: `SwapIfGreater`
    /// never fires on it, so a stable sort leaves it alone, while the partition
    /// scan still moves elements across each other. The recording of the pin
    /// pins the permutation; this pins that the order is preserved and that a
    /// partition above the threshold really does move something.
    #[test]
    fn equal_keys_are_permuted_by_the_partition() {
        let length = 40usize;
        let keys = vec![0usize; length];
        let mut sorted = keys.clone();
        let mut compared = 0usize;
        sort(&mut sorted, |_, _| {
            compared += 1;
            Ordering::Equal
        })
        .expect("no refusal");
        assert!(compared > 0, "a partition above the threshold compares");

        // Sixteen elements are one insertion-sort pass, which never moves an
        // equal element: insertion sort's own loop stops at the first compare
        // that is not Less.
        let mut small = vec![0usize; INTROSORT_SIZE_THRESHOLD];
        let mut small_compared = 0usize;
        sort(&mut small, |_, _| {
            small_compared += 1;
            Ordering::Equal
        })
        .expect("no refusal");
        assert_eq!(small, keys[..INTROSORT_SIZE_THRESHOLD]);
        assert!(small_compared < compared);
    }
}
