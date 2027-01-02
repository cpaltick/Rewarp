//! A recording that is a finished MP4 the moment it stops: its pictures lie in
//! the file as an MP4 wants them, its sound is encoded while it runs, and only
//! the tables are missing at the end. Knows where things are, writes nothing.
//!
//! It must come out as the slow way would make it. Whatever does not fit gives
//! it up, and the recording is saved from its packets instead.

use std::fs::File;
use std::io::{self, BufWriter, Write};

use super::aac::{AacEncoder, BEST_BYTES_PER_SEC};
use super::mp4_boxes::{begin_mdat, box_bytes, build_aac_stsd, build_video_stsd, file_type, finish_mdat, write_moov, Kind, LiveTrack, MDAT_START, SOUND_RATE};
use super::mp4_mux::{FrameTicks, SHORTEST_LAST_FRAME, SHORTEST_SOUND, SHORTEST_SPAN, VIDEO_TIMESCALE};
use super::pcm::{frames_in, place_in, FRAME_BYTES, JITTER};
use super::sample_log::SampleLog;
use super::sound::{can_be_heard, name_of};
use super::video_nals::ParamSets;
use super::{MuxedSample, MIX_TRACK_NAME};
use crate::config::{AppNames, VideoCodec};
use crate::mf::MediaFoundation;
use crate::ring_buffer::{is_pause, same_setup, EncodedPacket, PacketData, PacketTrack, StreamFormat};

/// Samples in an AAC packet.
const PACKET: usize = 1024;
/// Samples handled at a time, 0.17 s.
const BLOCK: usize = 8 * PACKET;
/// Sound is encoded this long after its picture, so that it has surely arrived.
const DELAY: i64 = 2 * SOUND_RATE as i64;
/// How much louder the mix may get again per block after a loud moment.
const RECOVERY: f32 = 0.05;

/// A silent packet of AAC in stereo. That of the encoder is 512 bytes long,
/// which makes 86 MB in an hour.
const SILENCE: [u8; 9] = [0x21, 0x00, 0x49, 0x90, 0x02, 0x19, 0x00, 0x23, 0x80];
/// How many of them go into one record: far less than the most a record may hold.
const MOST_SILENCE: usize = 100_000;

/// Between the place of `mdat` and the first packet.
pub(crate) const GAP: u64 = MDAT_START;

type Given<T> = Result<T, &'static str>;

/// Writes the beginning of the file. Gives the place of `mdat`.
pub(crate) fn begin_file(w: &mut BufWriter<File>) -> io::Result<u64> {
    let kind = box_bytes(*b"ftyp", &file_type());
    w.write_all(&kind)?;
    begin_mdat(w)?;
    Ok(kind.len() as u64)
}

/// How many bytes at the start of a file are not its packets.
pub(crate) fn head_len() -> u64 {
    box_bytes(*b"ftyp", &file_type()).len() as u64 + MDAT_START
}

/// Encoded sound that has to be written in one piece.
pub(crate) struct Batch {
    owner: Owner,
    sizes: Vec<u32>,
    pub(crate) bytes: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Mix,
    Track(PacketTrack),
    /// The newest picture, when it lies in the file in another form.
    Picture,
}

/// An encoder and where its packets went.
struct Encoded {
    aac: AacEncoder,
    /// Packets of silence still to come before the first one. Each lies in the
    /// file by itself: Windows plays nothing when they share one place.
    late: usize,
    samples: SampleLog,
}

impl Encoded {
    fn new(done: usize) -> Given<Self> {
        let aac = AacEncoder::new(BEST_BYTES_PER_SEC).ok_or("Windows has no AAC encoder")?;
        let samples = SampleLog::new().map_err(|_| "the sample table could not be made")?;
        Ok(Self { aac, late: done / PACKET, samples })
    }

    fn push(&mut self, owner: Owner, pcm: &[u8], last: bool, out: &mut Vec<Batch>) -> Given<()> {
        let mut late = std::mem::take(&mut self.late);
        while late > 0 {
            let count = late.min(MOST_SILENCE);
            late -= count;
            out.push(Batch { owner, sizes: vec![SILENCE.len() as u32; count], bytes: SILENCE.repeat(count) });
        }
        let mut packets = Vec::new();
        self.aac.push(pcm, &mut packets);
        if last {
            self.aac.finish(&mut packets);
            if !self.aac.is_whole() {
                return Err("the AAC encoder left something out");
            }
        }
        out.extend(batch(owner, &packets));
        Ok(())
    }
}

fn batch(owner: Owner, packets: &[Vec<u8>]) -> Option<Batch> {
    let sizes = packets.iter().map(|p| p.len() as u32).collect();
    (!packets.is_empty()).then(|| Batch { owner, sizes, bytes: packets.concat() })
}

/// One source of sound.
struct Source {
    kind: PacketTrack,
    /// What is still to be encoded, by its first sample.
    waiting: Vec<(i64, PacketData)>,
    end: i64,
    /// The first sample that is not from before the clip.
    first: i64,
    /// The first one that can be heard.
    first_heard: i64,
    own: Option<Encoded>,
}

/// Turns the mix down before it would clip and slowly up again. One block
/// behind, to see what comes.
struct Limiter {
    gain: f32,
    waiting: Option<Vec<i32>>,
}

fn fitting(sum: &[i32]) -> f32 {
    let peak = sum.iter().fold(0, |peak, v| v.abs().max(peak));
    if peak > i32::from(i16::MAX) { f32::from(i16::MAX) / peak as f32 } else { 1.0 }
}

impl Limiter {
    /// Gives back the block before this one.
    fn next(&mut self, sum: Option<Vec<i32>>) -> Option<Vec<u8>> {
        let coming = sum.as_deref().map_or(1.0, fitting);
        let ready = std::mem::replace(&mut self.waiting, sum);
        let Some(ready) = ready else {
            self.gain = coming;
            return None;
        };
        let to = (self.gain + RECOVERY).min(fitting(&ready)).min(coming);
        let (from, count) = (self.gain, ready.len());
        self.gain = to;
        let plain = from >= 1.0 && to >= 1.0;
        let samples = ready.into_iter().enumerate().flat_map(|(i, v)| {
            let gain = from + (to - from) * (i as f32 / count as f32);
            let v = if plain { v } else { (v as f32 * gain).round() as i32 };
            (v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16).to_le_bytes()
        });
        Some(samples.collect())
    }
}

pub(crate) struct LiveClip {
    format: StreamFormat,
    /// The names of the programs, when every sound gets a track of its own.
    separate: Option<AppNames>,
    params: ParamSets,
    first: Option<EncodedPacket>,
    /// Where the picture track begins, in 100 ns; 0 before the first picture.
    start_100ns: i64,
    /// How long the pictures that are in the file last so far, in ticks.
    ticks: Option<FrameTicks>,
    /// The newest picture in the file. The next one sets how long it lasts.
    pending: Option<MuxedSample>,
    /// When the newest picture began and how long the encoder said it shows.
    last_frame: (i64, i64),
    /// Every picture in the file, without its data. Lies on disk, so that the
    /// memory does not grow with the length of the recording.
    pictures: SampleLog,
    video_end: i64,
    /// The encoder began anew: only a key frame can go on.
    began_anew: bool,
    sources: Vec<Source>,
    mix: Option<Encoded>,
    limiter: Limiter,
    /// Samples that are encoded.
    done: usize,
    /// Goes last: the encoders need it.
    _session: MediaFoundation,
}

/// One track of a finished recording: its small boxes and its tables on disk.
struct Part {
    /// Name and whether it is on; `None` for video.
    sound: Option<(String, bool)>,
    size: (u32, u32),
    timescale: u32,
    stsd: Vec<u8>,
    samples: SampleLog,
}

impl Part {
    fn live(&self) -> LiveTrack<'_> {
        let kind = match &self.sound {
            Some((name, on)) => Kind::Sound { name, on: *on },
            None => Kind::Video { width: self.size.0, height: self.size.1, turned: None },
        };
        LiveTrack { kind, timescale: self.timescale, ticks: self.samples.ticks(), stsd: &self.stsd, samples: &self.samples }
    }
}

/// What is known of the finished clip.
pub(crate) struct Finished {
    pub format: StreamFormat,
    pub start_100ns: i64,
    pub end_100ns: i64,
    pub tracks: usize,
    parts: Vec<Part>,
}

impl LiveClip {
    pub fn new(format: StreamFormat, separate: Option<AppNames>) -> Option<Self> {
        Some(Self {
            format,
            separate,
            params: ParamSets::default(),
            first: None,
            start_100ns: 0,
            ticks: None,
            pending: None,
            last_frame: (0, 0),
            pictures: SampleLog::new().ok()?,
            video_end: 0,
            began_anew: true,
            sources: Vec::new(),
            mix: None,
            limiter: Limiter { gain: 1.0, waiting: None },
            done: 0,
            _session: MediaFoundation::start().ok()?,
        })
    }

    pub fn begin_stream(&mut self, format: StreamFormat) -> Given<()> {
        if self.first.is_some() && format != self.format {
            return Err("the picture changed its format");
        }
        self.format = format;
        self.began_anew = true;
        Ok(())
    }

    /// A picture that is in the file as `stored`, at `offset`.
    pub fn picture(&mut self, packet: &EncodedPacket, stored: &[u8], offset: u64) -> Given<Vec<Batch>> {
        let codec = self.format.codec;
        if self.began_anew {
            if !packet.opens_video() {
                return Ok(Vec::new());
            }
            match &self.first {
                Some(first) if !same_setup(first, packet, codec) => return Err("the encoder changed its setup"),
                Some(_) => {}
                None => self.first = Some(packet.clone()),
            }
            self.began_anew = false;
        }
        if self.pending.is_some() {
            let last = self.last_frame.0;
            if packet.pts_100ns <= last {
                return Err("the pictures are not in order");
            }
            if is_pause(self.video_end, packet.pts_100ns) {
                return Err("there was a long pause");
            }
        }
        let data = packet.data.read().map_err(|_| "a picture could not be read")?;
        let (sample, key) = self.params.convert_packet_data(codec, packet, &data);
        if sample.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        if !stored.ends_with(&sample) {
            // The first one has the setup of the decoder in between, which goes into
            // the tables. All others are taken as they are.
            if self.pending.is_some() {
                return Err("a picture has an unusual form");
            }
            out.extend(batch(Owner::Picture, std::slice::from_ref(&sample)));
        }
        if self.ticks.is_none() {
            self.start_100ns = packet.pts_100ns;
            self.ticks = Some(FrameTicks::new(packet.pts_100ns));
        }
        if let Some(previous) = self.pending.take() {
            let length = self.ticks.as_mut().map_or(1, |ticks| ticks.until(packet.pts_100ns));
            let placed = self.pictures.push(previous.offset, previous.size, length, previous.is_sync);
            placed.map_err(|_| "the sample table could not be written")?;
        }
        self.pending = Some(MuxedSample {
            offset: offset + stored.len().saturating_sub(sample.len()) as u64,
            size: sample.len() as u32,
            duration_ticks: 0,
            cts_offset: 0,
            is_sync: key,
        });
        self.video_end = self.video_end.max(packet.end_100ns());
        self.last_frame = (packet.pts_100ns, packet.duration_100ns);
        self.encode_until(place_in(packet.pts_100ns, self.start()) - DELAY, &mut out)?;
        Ok(out)
    }

    fn start(&self) -> i64 {
        self.start_100ns
    }

    pub fn sound(&mut self, packet: &EncodedPacket) -> Given<()> {
        if self.pending.is_none() {
            return Err("sound came before the first picture");
        }
        if is_pause(self.video_end, packet.pts_100ns) {
            // It would pile up until the next picture.
            return Err("the pictures stopped");
        }
        let own = place_in(packet.pts_100ns, self.start());
        let index = match self.sources.iter().position(|s| s.kind == packet.track) {
            Some(index) => index,
            None => {
                let own = self.separate.is_some().then(|| Encoded::new(self.done)).transpose()?;
                if self.mix.is_none() {
                    self.mix = Some(Encoded::new(self.done)?);
                }
                self.sources.push(Source { kind: packet.track, waiting: Vec::new(), end: i64::MIN, first: i64::MAX, first_heard: i64::MAX, own });
                self.sources.len() - 1
            }
        };
        let source = &mut self.sources[index];
        let begin = if own.saturating_sub(source.end).saturating_abs() <= JITTER { source.end } else { own };
        let end = begin.saturating_add((packet.data.len() / FRAME_BYTES) as i64);
        if begin < self.done as i64 && end > 0 && self.done > 0 && can_be_heard(packet) {
            return Err("sound came too late");
        }
        source.end = end;
        if end > 0 {
            source.first = source.first.min(begin);
            if source.first_heard > begin && can_be_heard(packet) {
                source.first_heard = begin;
            }
        }
        let at = source.waiting.partition_point(|(other, _)| *other <= begin);
        source.waiting.insert(at, (begin, packet.data.clone()));
        Ok(())
    }

    fn encode_until(&mut self, sample: i64, out: &mut Vec<Batch>) -> Given<()> {
        while (self.done + BLOCK) as i64 <= sample {
            self.block(BLOCK, false, out)?;
        }
        Ok(())
    }

    /// Encodes the next `count` samples of every track.
    fn block(&mut self, count: usize, last: bool, out: &mut Vec<Batch>) -> Given<()> {
        let (from, until) = (self.done as i64, (self.done + count) as i64);
        let mut sum = vec![0_i32; count * 2];
        for source in &mut self.sources {
            let mut pcm = vec![0_u8; count * FRAME_BYTES];
            for (begin, data) in source.waiting.iter().take_while(|(begin, _)| *begin < until) {
                let data = data.read().map_err(|_| "sound could not be read")?;
                let whole = data.len() / FRAME_BYTES * FRAME_BYTES;
                let (a, b) = ((*begin).max(from), (begin + (whole / FRAME_BYTES) as i64).min(until));
                if a < b {
                    let bytes = |sample: i64| sample as usize * FRAME_BYTES;
                    pcm[bytes(a - from)..bytes(b - from)].copy_from_slice(&data[bytes(a - begin)..bytes(b - begin)]);
                }
            }
            source.waiting.retain(|(begin, data)| begin + (data.len() / FRAME_BYTES) as i64 > until);
            for (s, b) in sum.iter_mut().zip(pcm.as_chunks::<2>().0) {
                *s += i32::from(i16::from_le_bytes(*b));
            }
            if let Some(own) = &mut source.own {
                own.push(Owner::Track(source.kind), &pcm, last, out)?;
            }
        }
        if let Some(mix) = &mut self.mix {
            let ready = self.limiter.next(Some(sum));
            mix.push(Owner::Mix, &ready.unwrap_or_default(), false, out)?;
            if last {
                let rest = self.limiter.next(None);
                mix.push(Owner::Mix, &rest.unwrap_or_default(), true, out)?;
            }
        }
        self.done += count;
        Ok(())
    }

    /// The batch is in the file, at `offset`.
    pub fn placed(&mut self, batch: &Batch, mut offset: u64) -> Given<()> {
        if batch.owner == Owner::Picture {
            if let Some(sample) = &mut self.pending {
                sample.offset = offset;
            }
            return Ok(());
        }
        let log = match batch.owner {
            Owner::Picture => return Ok(()),
            Owner::Mix => self.mix.as_mut().map(|mix| &mut mix.samples),
            Owner::Track(kind) => self.sources.iter_mut().find(|s| s.kind == kind).and_then(|s| s.own.as_mut()).map(|own| &mut own.samples),
        };
        let Some(log) = log else { return Ok(()) };
        for &size in &batch.sizes {
            log.push(offset, size, PACKET as u32, true).map_err(|_| "the sample table could not be written")?;
            offset += u64::from(size);
        }
        Ok(())
    }

    /// Encodes the rest. These batches have to be placed before `finish`.
    pub fn last_sound(&mut self) -> Given<Vec<Batch>> {
        let length = self.video_end.saturating_sub(self.start()).max(SHORTEST_SPAN);
        let total = frames_in(length).max(SHORTEST_SOUND) as usize;
        let mut out = Vec::new();
        // What only came after the last picture is not in the clip.
        self.sources.retain(|source| source.first < total as i64);
        if self.sources.is_empty() {
            self.mix = None;
            return Ok(out);
        }
        while self.done + BLOCK < total {
            self.block(BLOCK, false, &mut out)?;
        }
        // Never empty: what is done lies two seconds back.
        self.block(total.checked_sub(self.done).ok_or("the sound is longer than the video")?, true, &mut out)?;
        Ok(out)
    }

    /// The tables. `None` without a picture, or when they cannot be made.
    pub fn finish(mut self) -> Option<Finished> {
        let (start, format) = (self.start(), self.format);
        let last = self.pending.take()?;
        let (last_pts, last_duration) = self.last_frame;
        let end = last_pts.saturating_add(last_duration.max(SHORTEST_LAST_FRAME));
        let length = self.ticks.as_mut()?.until(end);
        self.pictures.push(last.offset, last.size, length, last.is_sync).ok()?;
        self.pictures.flush().ok()?;
        let video_stsd = build_video_stsd(format.codec, format.width, format.height, &self.params);
        let mut parts = vec![Part {
            sound: None,
            size: (format.width, format.height),
            timescale: VIDEO_TIMESCALE,
            stsd: video_stsd,
            samples: self.pictures,
        }];
        if let Some(mut mix) = self.mix.take() {
            mix.samples.flush().ok()?;
            let stsd = build_aac_stsd(&mix.aac.config);
            let sound = Some((MIX_TRACK_NAME.to_string(), true));
            parts.push(Part { sound, size: (0, 0), timescale: SOUND_RATE, stsd, samples: mix.samples });
        }
        if self.sources.len() > 1 {
            // As in the slow way: nobody needs a track of nothing.
            let total = self.done as i64;
            self.sources.retain(|s| s.kind != PacketTrack::OtherAudio || s.first_heard < total);
        }
        self.sources.sort_by_key(|s| match s.kind {
            PacketTrack::AppAudio(slot) => 1 + u32::from(slot),
            PacketTrack::OtherAudio => 1000,
            PacketTrack::MicAudio => 1001,
            _ => 0,
        });
        if let Some(names) = &self.separate {
            for source in self.sources {
                let mut own = source.own?;
                own.samples.flush().ok()?;
                let stsd = build_aac_stsd(&own.aac.config);
                let sound = Some((name_of(source.kind, names).to_string(), false));
                parts.push(Part { sound, size: (0, 0), timescale: SOUND_RATE, stsd, samples: own.samples });
            }
        }
        let tracks = parts.len();
        Some(Finished { format, start_100ns: start, end_100ns: self.video_end, tracks, parts })
    }
}

/// 64-bit FNV-1a, as `files::sum_of` hashes the tables of a recording.
const SUM_START: u64 = 0xcbf2_9ce4_8422_2325;
const SUM_FACTOR: u64 = 0x100_0000_01b3;

/// Passes on what it is given and counts it and hashes it on the way.
struct Hashed<W: Write> {
    inner: W,
    sum: u64,
    len: u64,
}

impl<W: Write> Write for Hashed<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.inner.write_all(bytes)?;
        self.sum = bytes.iter().fold(self.sum, |sum, b| (sum ^ u64::from(*b)).wrapping_mul(SUM_FACTOR));
        self.len += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl Finished {
    /// Behind everything else in the file, which began with [`begin_file`].
    /// Gives the length of the tables and their FNV, as `files::sum_of` makes it.
    pub fn write_tables(&mut self, w: &mut BufWriter<File>, mdat: u64) -> Result<(u64, u64), String> {
        finish_mdat(w, mdat)?;
        let mut hashed = Hashed { inner: w, sum: SUM_START, len: 0 };
        let tracks: Vec<_> = self.parts.iter().map(Part::live).collect();
        write_moov(&mut hashed, &tracks).map_err(|e| format!("write moov: {e}"))?;
        Ok((hashed.len, hashed.sum))
    }
}

/// Codecs whose pictures have a length before each piece in an MP4, where an
/// encoder puts start codes.
pub(crate) fn has_lengths(codec: VideoCodec) -> bool {
    codec != VideoCodec::Av1
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_mix_never_clips_and_quiet_sound_stays_the_same() {
        let mut limiter = Limiter { gain: 1.0, waiting: None };
        let quiet = vec![12_345_i32, -9_876].repeat(BLOCK);
        let loud = vec![60_000_i32, -60_000].repeat(BLOCK);
        let mut out = Vec::new();
        let blocks = [&quiet, &quiet, &loud, &quiet];
        for block in blocks.into_iter().chain(std::iter::repeat_n(&quiet, 20)) {
            out.extend(limiter.next(Some(block.clone())));
        }
        out.extend(limiter.next(None));
        assert_eq!(out.len(), 24);
        let peak = |pcm: &[u8]| pcm.as_chunks::<2>().0.iter().map(|b| i32::from(i16::from_le_bytes(*b)).abs()).max().unwrap();
        assert_eq!(peak(&out[0]), 12_345);
        assert!((30_000..=32_767).contains(&peak(&out[2])), "{}", peak(&out[2]));
        assert!(peak(&out[4]) < 9_000, "still quieter right after it");
        assert_eq!(out[23], out[0], "back to normal");
    }
}
