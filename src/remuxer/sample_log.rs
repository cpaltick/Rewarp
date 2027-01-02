//! The samples of one track of a live recording, kept on disk: one fixed
//! record for each sample, so that the memory stays the same however long the
//! recording runs. The MP4 tables are made from these files when it stops.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::MuxedSample;

/// Place (8), size (4), length in ticks (4), flags (4).
const RECORD: usize = 20;
const FLAG_SYNC: u32 = 1;
/// Room to gather records before they go to the file, and to read them back.
const BUFFER: usize = 64 << 10;
/// Windows deletes them when the last handle is closed, also after a crash.
const DELETE_ON_CLOSE: u32 = 0x0400_0000;
const NOT_INDEXED: u32 = 0x2000;
const SHARE_DELETE: u32 = 4;
const SHARE_READ: u32 = 1;

static MADE: AtomicU64 = AtomicU64::new(0);

/// An incomplete sample table: it would give a file with wrong tables.
fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the sample table is not complete")
}

pub(super) struct SampleLog {
    path: PathBuf,
    out: BufWriter<File>,
    len: usize,
    ticks: u64,
    syncs: usize,
    max_offset: u64,
}

impl SampleLog {
    pub(super) fn new() -> io::Result<Self> {
        let (path, file) = scratch()?;
        let out = BufWriter::with_capacity(BUFFER, file);
        Ok(Self { path, out, len: 0, ticks: 0, syncs: 0, max_offset: 0 })
    }

    /// Adds one sample to the end. There is no `ctts_offset`: live ones are 0.
    pub(super) fn push(&mut self, offset: u64, size: u32, duration_ticks: u32, is_sync: bool) -> io::Result<()> {
        let mut record = [0u8; RECORD];
        record[..8].copy_from_slice(&offset.to_le_bytes());
        record[8..12].copy_from_slice(&size.to_le_bytes());
        record[12..16].copy_from_slice(&duration_ticks.to_le_bytes());
        record[16..20].copy_from_slice(&if is_sync { FLAG_SYNC } else { 0 }.to_le_bytes());
        self.out.write_all(&record)?;
        self.len += 1;
        self.ticks += u64::from(duration_ticks);
        self.syncs += usize::from(is_sync);
        self.max_offset = self.max_offset.max(offset);
        Ok(())
    }

    /// Puts what is still in memory into the file, so that it can be read.
    pub(super) fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// How long the track is, in ticks: the sum of all samples.
    pub(super) fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Number of samples a player can start at.
    pub(super) fn syncs(&self) -> usize {
        self.syncs
    }

    /// Whether every place fits into 32 bits, as `stco` needs it.
    pub(super) fn fits_stco(&self) -> bool {
        self.max_offset <= u64::from(u32::MAX)
    }

    /// Calls `f` for every sample, in order. The log must be flushed.
    pub(super) fn for_each(&self, mut f: impl FnMut(&MuxedSample) -> io::Result<()>) -> io::Result<()> {
        let mut file = File::open(&self.path)?;
        let mut buf = vec![0u8; BUFFER / RECORD * RECORD];
        let (mut filled, mut seen) = (0usize, 0usize);
        loop {
            let read = file.read(&mut buf[filled..])?;
            if read == 0 {
                break;
            }
            filled += read;
            let whole = filled / RECORD * RECORD;
            for record in buf[..whole].chunks_exact(RECORD) {
                let at = |from: usize, len: usize| {
                    let mut bytes = [0u8; 8];
                    bytes[..len].copy_from_slice(&record[from..from + len]);
                    u64::from_le_bytes(bytes)
                };
                let sample = MuxedSample {
                    offset: at(0, 8),
                    size: at(8, 4) as u32,
                    duration_ticks: at(12, 4) as u32,
                    cts_offset: 0,
                    is_sync: at(16, 4) & u64::from(FLAG_SYNC) != 0,
                };
                f(&sample)?;
                seen += 1;
            }
            buf.copy_within(whole..filled, 0);
            filled -= whole;
        }
        if filled != 0 || seen != self.len {
            return Err(broken());
        }
        Ok(())
    }
}

/// A new file for a sample table, gone when no one holds it any more.
fn scratch() -> io::Result<(PathBuf, File)> {
    let folder = std::env::temp_dir();
    loop {
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("rewarp-live-{}-{made}.tbl", std::process::id()));
        let opened = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(SHARE_READ | SHARE_DELETE)
            .attributes(NOT_INDEXED)
            .custom_flags(DELETE_ON_CLOSE)
            .open(&path);
        match opened {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}
