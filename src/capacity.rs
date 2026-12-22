// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Memory accounting is in 4 KiB pages. The wire record has 16 bytes,
//! the in-memory page has 14. Do not use the size of one for the other.
#![forbid(unsafe_code)]
use super::{data,system::Page};
use std::io;

pub const MAX_PAGES: u64 = 1 << 30; // 4 TiB in use. The PFN space can contain holes.
pub const RECORD_BYTES: u64 = 16;
pub const MAX_RVY: u64 = MAX_PAGES * RECORD_BYTES + (1 << 30);
pub const MAX_PATHS: usize = 2_000_000;
pub const MAX_OWNERS: usize = 200_000;
const MIB: u64 = 1 << 20;
const _: () = assert!(size_of::<Page>() == 14 && MAX_PAGES < u32::MAX as u64);

pub fn page_count(n: u64) -> io::Result<usize> {
    if n > MAX_PAGES {
        return Err(io::Error::new(io::ErrorKind::InvalidData,
            "Full page analysis is limited to 4 TiB of 4 KiB pages."));
    }
    Ok(n as usize)
}

// Leave headroom for the UI, the operating system and per-file metadata.
// This is an early refusal criterion. try_reserve_exact still checks the allocator.
fn fits(bytes: u64, commit: u64, available: u64) -> bool {
    bytes <= commit.saturating_sub(256 * MIB) &&
        (bytes < 128 * MIB || bytes <= available.saturating_sub(128 * MIB))
}

fn reserve<T>(v: &mut Vec<T>, count: usize) -> io::Result<()> {
    if count <= v.capacity() { return Ok(()) }
    let low = || io::Error::new(io::ErrorKind::OutOfMemory,
        "Insufficient memory for this view. Close other snapshots or clear the filter.");
    let additional = count.saturating_sub(v.capacity());
    let bytes = additional.checked_mul(size_of::<T>()).ok_or_else(low)? as u64;
    if bytes >= 16 * MIB {
        let (commit, physical) = data::available_memory()?;
        if !fits(bytes, commit, physical) { return Err(low()) }
    }
    v.try_reserve_exact(count - v.len()).map_err(|_| low())
}

pub fn reserve_pages(pages: &mut Vec<Page>, count: u64) -> io::Result<()> {
    reserve(pages, page_count(count)?)
}

pub fn reserve_indices(v: &mut Vec<u32>, count: usize) -> io::Result<()> {
    reserve(v, count)
}

// LVM_SETITEMCOUNT has a documented upper bound of 100,000,000 items.
// Only window the UI. Totals and export always use the full row sequence.
const ROWS: usize = 1 << 25;
const NATIVE_LIMIT: usize = 100_000_000;
#[derive(Clone, Copy, Default, Debug)]
pub struct Window { pub start: usize, pub len: usize }

impl Window {
    pub fn at(total: usize, row: usize) -> Self {
        if total <= NATIVE_LIMIT { return Self { start: 0, len: total } }
        let start = row.min(total - 1) / ROWS * ROWS;
        Self { start, len: ROWS.min(total - start) }
    }
    pub fn step(self, total: usize, next: bool) -> Self {
        Self::at(total, if next { self.start + self.len } else { self.start.saturating_sub(1) })
    }
    pub fn global(self, local: usize) -> Option<usize> {
        (local < self.len).then(|| self.start + local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_and_resident_sizes_do_not_wrap() {
        for gib in [384u64,512,1024,2048,4096] {
            let pages = page_count(gib << 18).unwrap();
            assert_eq!(pages as u64 * RECORD_BYTES, gib << 22);
            assert_eq!(pages as u64 * size_of::<Page>() as u64, gib * 14 << 18);
        }
        assert!(page_count(MAX_PAGES + 1).is_err());
        assert!(page_count(u64::MAX).is_err());
        assert_eq!(MAX_RVY, 17 << 30);
    }
    #[test]
    fn read_current_memory_budget_without_reserving_it(){
        let (commit,physical)=data::available_memory().unwrap();
        assert!(commit>0 && physical>0);
        assert!(!fits(u64::MAX,commit,physical));
    }
    #[test]
    fn low_memory_is_reported_before_large_reservations() {
        let large = 14 << 30;
        assert!(fits(large, 20 << 30, 16 << 30));
        assert!(!fits(large, 14 << 30, 20 << 30));
        assert!(!fits(large, 20 << 30, 1 << 30));
        assert!(!fits(large, 0, 0));
        assert!(reserve_pages(&mut Vec::new(), MAX_PAGES + 1).is_err());
        assert!(reserve_indices(&mut Vec::new(), usize::MAX).is_err());
    }
    #[test]
    fn every_row_is_reachable_even_with_a_large_expanded_file() {
        for total in [0,1,NATIVE_LIMIT,NATIVE_LIMIT+1,134_217_728,
                      268_435_456,MAX_PAGES as usize,MAX_PAGES as usize + MAX_PATHS] {
            let mut view=Window::at(total,0);
            let mut count=0;
            loop {
                assert!(view.len<=NATIVE_LIMIT);
                assert_eq!(view.start,count);
                assert_eq!(view.global(usize::MAX),None);
                assert_eq!(view.global(view.len),None);
                if view.len>0 {
                    assert_eq!(view.global(0),Some(count));
                    assert_eq!(view.global(view.len-1),Some(count+view.len-1));
                }
                count+=view.len;
                let next=view.step(total,true);
                if view.start==next.start {break}
                assert_eq!(next.step(total,false).start,view.start);
                view=next;
            }
            assert_eq!(count,total);
            assert_eq!(Window::at(total,usize::MAX).start,view.start);
        }
    }
}
