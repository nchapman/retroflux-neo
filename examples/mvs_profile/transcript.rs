use super::{Machine, Result, check};
use retroflux_core::{
    AudioSink, AvInfo, AvSink, Host, PixelFormat, Session, StereoSample, VideoFrame, VideoSink,
};
use retroflux_recording::Frame;
use std::cell::RefCell;

// bench::replay_digest only loads default options without firmware. Encode its
// native-bench.v1 transcript here so verification uses the same MVS startup.
struct Transcript<'a>(&'a RefCell<blake3::Hasher>);
impl Transcript<'_> {
    fn event(&self, tag: u8, parts: &[&[u8]]) {
        let mut hash = self.0.borrow_mut();
        hash.update(&[tag]);
        for bytes in parts {
            hash.update(bytes);
        }
    }
}
impl AvSink for Transcript<'_> {
    fn configure(&mut self, av: AvInfo) -> bool {
        if !av.is_valid() {
            return false;
        }
        let g = av.geometry;
        self.event(
            b'M',
            &[
                &g.width.to_le_bytes(),
                &g.height.to_le_bytes(),
                &g.aspect_ratio.unwrap_or_default().to_le_bytes(),
                &av.frames_per_second.to_le_bytes(),
                &av.sample_rate_hz.to_le_bytes(),
            ],
        );
        true
    }
}
impl VideoSink for Transcript<'_> {
    fn supports_repeat(&self) -> bool {
        true
    }
    fn repeat_frame(&mut self) -> bool {
        self.event(b'R', &[]);
        true
    }
    fn submit_frame(&mut self, image: VideoFrame<'_>) {
        let format = match image.format {
            PixelFormat::Xrgb1555 => 0,
            PixelFormat::Rgb565 => 1,
            PixelFormat::Xrgb8888 => 2,
        };
        self.event(
            b'V',
            &[
                &[format],
                &image.width.to_le_bytes(),
                &image.height.to_le_bytes(),
                &(image.pitch as u64).to_le_bytes(),
            ],
        );
        let width = image.width as usize * if format == 2 { 4 } else { 2 };
        let mut hash = self.0.borrow_mut();
        for row in image.data.chunks(image.pitch) {
            hash.update(&row[..width]);
        }
    }
}
impl AudioSink for Transcript<'_> {
    fn write_samples(&mut self, batch: &[StereoSample]) -> usize {
        self.event(b'A', &[&(batch.len() as u64).to_le_bytes()]);
        let mut hash = self.0.borrow_mut();
        for pair in batch {
            for channel in [pair.left, pair.right] {
                hash.update(&channel.to_le_bytes());
            }
        }
        batch.len()
    }
}
pub(super) fn digest(mut machine: Machine, frames: &[Frame]) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    hash.update(b"retroflux.native-bench.v1");
    let stream = RefCell::new(hash);
    for mut input in frames.iter().copied() {
        stream.borrow_mut().update(b"S");
        check(machine.step(&mut Host {
            input: &mut input,
            audio: &mut Transcript(&stream),
            video: &mut Transcript(&stream),
            av: &mut Transcript(&stream),
        })?)?;
    }
    let mut hash = stream.into_inner();
    hash.update(b"F");
    let mut append = |bytes: &[u8]| {
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    let mut state = vec![0; machine.state_bytes()];
    if !state.is_empty() {
        machine.serialize(&mut state)?;
    }
    append(&state);
    for cells in [machine.battery(), machine.rtc()] {
        let bytes: Vec<_> = cells.iter().map(|byte| byte.get()).collect();
        append(&bytes);
    }
    Ok(hash.finalize().to_string())
}
