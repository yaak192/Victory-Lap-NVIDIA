//! Lets the pages of mapped files go from the process's memory, again and
//! again: `VICTORY_MAPPED_TRIM=<seconds>` (unset or `0`: off; `1`: every
//! 60 s; 10 at least).
//!
//! The memory map of two sessions shows "files and other mappings at host
//! addresses 7,386 MB (3,817 MB in memory)" beside a working set of
//! 21.5 GB on a PC of 32 GB with 2.5 to 3.7 GB free: the driver's own cache
//! files, the pipeline library's file, and what else the host maps. The
//! library's pages are let go once, after the early loads
//! (`pipeline::library::trim`); the others stay until Windows takes them,
//! and Windows takes pages by age, the title's own among them.
//!
//! A page of a file that is let go stays in Windows' file cache while
//! nothing else wants the memory (it then counts as available), and comes
//! back without the disk on the next read. Only views of files at host
//! addresses go: a section without a file (the title's pages, a shared
//! heap) would have to be written to the paging file first, and programs
//! and libraries are left to Windows.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Console addresses lie below this (the title's own mappings: not ours
/// to judge).
const HOST: usize = 1 << 40;

/// What `VICTORY_MAPPED_TRIM` says: seconds between passes, 0 for none.
pub(crate) fn period(value: Option<&str>) -> u64 {
    match value.map(str::trim) {
        None | Some("") | Some("0") => 0,
        Some(v) => match v.parse::<u64>() {
            Ok(1) => 60,
            Ok(n) => n.max(10),
            Err(_) => 0,
        },
    }
}

fn every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        let every = period(std::env::var("VICTORY_MAPPED_TRIM").ok().as_deref());
        if every > 0 {
            tracing::info!(every, "mapped files' pages are let go from memory every {every} s (VICTORY_MAPPED_TRIM)");
        }
        every
    })
}

/// Whether a region's pages are let go: committed, a mapping (no program
/// or library, no private memory), of a file. (The walk begins at the
/// host's addresses, [`HOST`]: the title's own mappings lie below.)
pub(crate) fn goes(committed: bool, mapping: bool, file: bool) -> bool {
    committed && mapping && file
}

/// Passes made, and bytes of views let go in the last pass and in all
/// (our fork also puts them on its memory account line, which this base has
/// not: the pass's own line says them).
static DONE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// One pass over the address space from `from` on: the views of files
/// there are let go from memory. Says how many views and bytes.
pub(crate) fn pass(from: usize) -> (u64, u64) {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery, VirtualUnlock,
    };
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let (mut views, mut bytes) = (0u64, 0u64);
    // The last allocation asked about, and whether it is a file's.
    let mut last = (usize::MAX, false);
    let mut at = from;
    loop {
        // SAFETY: plain data filled in by the query.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        if unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) } == 0 {
            break;
        }
        let base = m.AllocationBase as usize;
        let (committed, mapping) = (m.State == MEM_COMMIT, m.Type == MEM_MAPPED);
        if committed && mapping {
            if last.0 != base {
                let mut name = [0u16; 520];
                // SAFETY: our own process and a buffer of that many
                // characters (a section without a file has no name).
                let n = unsafe {
                    K32GetMappedFileNameW(GetCurrentProcess(), base as *const _, name.as_mut_ptr(), name.len() as u32)
                };
                last = (base, n != 0);
            }
            if goes(committed, mapping, last.1) {
                // SAFETY: a committed region of a view, as just asked.
                // Unlocking pages that are not locked fails, as expected,
                // and takes them out of the working set: the documented
                // way to let pages of a mapped file go. A view unmapped
                // meanwhile makes the call fail and nothing else.
                unsafe { VirtualUnlock(m.BaseAddress, m.RegionSize) };
                views += 1;
                bytes += m.RegionSize as u64;
            }
        }
        let next = (m.BaseAddress as usize).saturating_add(m.RegionSize);
        if next <= at {
            break;
        }
        at = next;
    }
    (views, bytes)
}

/// `VICTORY_MAPPED_TRIM_FLOOR_MB=<MiB>` (unset or `0`: off; 512 at
/// least): while the PC has less memory free than this, a pass runs at
/// once, at most every [`FLOOR_EVERY_MS`], beside (or without) the period
/// of `VICTORY_MAPPED_TRIM`.
///
/// Ticket 255 (round 2, Jon's drive jon-t1opt3-notwin-1127-2053-2): the
/// dips of free memory there are bursts of the working set (+1.4 to
/// +2.6 GB in 5 s) with private bytes and commit flat, and the 30 s pass
/// took 1.1 to 2.3 GB of it out again within 42 ms (05:09:24 UTC: 22,566
/// -> 20,271 MB, free 551 -> 3,696 MB). The pages are the files the
/// driver and the pipeline library map, read back within 10 to 25 s of a
/// pass. They are clean: letting them go writes nothing, and while free
/// memory is low it spares Windows from trimming the title's written pages
/// to the paging file instead. Nothing the card reads is touched.
pub(crate) fn floor_mb(value: Option<&str>) -> u64 {
    match value.map(str::trim).and_then(|v| v.parse::<u64>().ok()) {
        None | Some(0) => 0,
        Some(mb) => mb.max(512),
    }
}

/// Passes for the floor are at least this far apart.
pub(crate) const FLOOR_EVERY_MS: u64 = 3_000;

fn floor() -> u64 {
    static FLOOR: OnceLock<u64> = OnceLock::new();
    *FLOOR.get_or_init(|| {
        let mb = floor_mb(std::env::var("VICTORY_MAPPED_TRIM_FLOOR_MB").ok().as_deref());
        if mb > 0 {
            tracing::info!(mb, "mapped files' pages are let go from memory whenever the PC has under {mb} MB free, every {} s at most (VICTORY_MAPPED_TRIM_FLOOR_MB)", FLOOR_EVERY_MS / 1000);
        }
        mb << 20
    })
}

/// Whether the floor asks for a pass now: `free` bytes the PC has free,
/// `floor` the floor in bytes (0: off), `last` the moment of the last pass
/// the floor asked for (0: none yet).
pub(crate) fn floor_due(free: Option<u64>, floor: u64, now: u64, last: u64) -> bool {
    floor > 0 && (last == 0 || now >= last + FLOOR_EVERY_MS) && free.is_some_and(|free| free < floor)
}

/// Passes the floor asked for (for the pass's line).
static FLOORED: AtomicU64 = AtomicU64::new(0);

/// Called once a second by the host's sweep: starts a pass on a thread of
/// its own when one is due (the period's, or the floor's).
pub(crate) fn tick() {
    let (every, floor) = (every(), floor());
    if every == 0 && floor == 0 {
        return;
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    static LAST_FLOOR: AtomicU64 = AtomicU64::new(0);
    static BUSY: AtomicBool = AtomicBool::new(false);
    let now = crate::host::now_ms();
    let mut periodic = false;
    if every > 0 {
        let next = NEXT.load(Relaxed);
        // (The first pass after the first period: the start reads its files.)
        if next == 0 {
            NEXT.store(now + every * 1000, Relaxed);
        } else {
            periodic = now >= next;
        }
    }
    let sample = if floor > 0 { crate::host::ram_sample() } else { None };
    let free = sample.map(|s| s.2);
    let pressed = !periodic && floor_due(free, floor, now, LAST_FLOOR.load(Relaxed));
    if !(periodic || pressed) || BUSY.swap(true, Relaxed) {
        return;
    }
    if periodic {
        NEXT.store(now + every * 1000, Relaxed);
    }
    if pressed {
        LAST_FLOOR.store(now, Relaxed);
        FLOORED.fetch_add(1, Relaxed);
    }
    let work = move || {
        let started = std::time::Instant::now();
        let before = crate::host::ram_sample();
        let (views, bytes) = pass(HOST);
        let after = crate::host::ram_sample();
        DONE[0].fetch_add(1, Relaxed);
        DONE[1].store(bytes, Relaxed);
        DONE[2].fetch_add(bytes, Relaxed);
        let mb = |b: u64| b >> 20;
        let (ws0, ws1, free0) = match (before, after) {
            (Some(b), Some(a)) => (mb(b.0), mb(a.0), mb(b.2)),
            _ => (0, 0, 0),
        };
        tracing::info!(
            "mapped files let go from memory (VICTORY_MAPPED_TRIM): {views} views of {} MB in {} ms; \
             the working set {ws0} -> {ws1} MB, the PC had {free0} MB free; asked by {} \
             (VICTORY_MAPPED_TRIM_FLOOR_MB passes so far: {})",
            bytes >> 20,
            started.elapsed().as_millis(),
            if pressed { "the floor" } else { "the period" },
            FLOORED.load(Relaxed),
        );
        BUSY.store(false, Relaxed);
    };
    if std::thread::Builder::new().name("victory-mapped-trim".into()).spawn(work).is_err() {
        BUSY.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_gives_a_period_and_unset_is_off() {
        assert_eq!(period(None), 0);
        assert_eq!(period(Some("0")), 0);
        assert_eq!(period(Some("off")), 0);
        assert_eq!(period(Some("1")), 60);
        assert_eq!(period(Some("5")), 10);
        assert_eq!(period(Some(" 120 ")), 120);
    }

    #[test]
    fn the_floor_is_off_unset_and_512_at_least() {
        assert_eq!(floor_mb(None), 0);
        assert_eq!(floor_mb(Some("0")), 0);
        assert_eq!(floor_mb(Some("off")), 0);
        assert_eq!(floor_mb(Some("100")), 512);
        assert_eq!(floor_mb(Some(" 3072 ")), 3072);
    }

    #[test]
    fn the_floor_asks_for_a_pass_under_it_and_not_too_often() {
        const M: u64 = 1 << 20;
        let floor = 3072 * M;
        assert!(floor_due(Some(551 * M), floor, 10_000, 0), "under the floor, the first time");
        assert!(!floor_due(Some(3696 * M), floor, 10_000, 0), "over it");
        assert!(!floor_due(Some(551 * M), 0, 10_000, 0), "off");
        assert!(!floor_due(None, floor, 10_000, 0), "not sampled");
        assert!(!floor_due(Some(551 * M), floor, 10_000 + FLOOR_EVERY_MS - 1, 10_000), "too soon");
        assert!(floor_due(Some(551 * M), floor, 10_000 + FLOOR_EVERY_MS, 10_000), "again");
    }

    #[test]
    fn only_views_of_files_go() {
        assert!(goes(true, true, true));
        assert!(!goes(false, true, true), "reserved");
        assert!(!goes(true, false, true), "private memory, programs and libraries");
        assert!(!goes(true, true, false), "a section without a file");
    }

    /// A file's view that was read is in memory; after a pass it is not,
    /// and reads the same again. A section without a file stays.
    #[test]
    fn a_pass_lets_a_file_s_pages_go_and_they_read_the_same() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, PAGE_READONLY, PAGE_READWRITE,
        };
        use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        const LEN: usize = 1 << 20;
        let path = std::env::temp_dir().join(format!("victory-mapped-trim-{}.bin", std::process::id()));
        let bytes: Vec<u8> = (0..LEN).map(|i| (i / 4096) as u8 ^ 0x5a).collect();
        std::fs::write(&path, &bytes).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let in_memory = |at: usize| {
            let mut asked = [at, 0usize];
            // SAFETY: our own process and one entry of two words.
            assert_ne!(unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), asked.as_mut_ptr().cast(), 16) }, 0);
            asked[1] & 1 != 0
        };
        // SAFETY: a view of a file of ours and one of a section of ours,
        // read and written inside their lengths.
        unsafe {
            let section = CreateFileMappingW(file.as_raw_handle() as _, std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null());
            assert!(!section.is_null());
            let view = MapViewOfFile(section, FILE_MAP_READ, 0, 0, LEN).Value as usize;
            assert_ne!(view, 0);
            let plain = CreateFileMappingW(-1isize as _, std::ptr::null(), PAGE_READWRITE, 0, LEN as u32, std::ptr::null());
            let other = MapViewOfFile(plain, FILE_MAP_WRITE, 0, 0, LEN).Value as usize;
            assert_ne!(other, 0);
            (other as *mut u8).write_volatile(7);
            let read = || std::slice::from_raw_parts(view as *const u8, LEN).to_vec();
            assert_eq!(read(), bytes);
            assert!(in_memory(view) && in_memory(view + LEN - 4096) && in_memory(other));
            let (views, let_go) = pass(0);
            assert!(views >= 1 && let_go >= LEN as u64, "{views} views, {let_go} bytes");
            assert!(!in_memory(view) && !in_memory(view + LEN - 4096), "the file's pages are let go");
            assert!(in_memory(other), "a section without a file stays");
            assert_eq!(read(), bytes);
            assert_eq!((other as *const u8).read_volatile(), 7);
        }
        drop(file);
        let _ = std::fs::remove_file(&path);
    }
}
