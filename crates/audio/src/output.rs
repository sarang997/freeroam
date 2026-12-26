//! The way to the loudspeakers. A thread of its own makes the sounds, opens the device and opens it again if it goes away.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use super::library::Library;
use super::mixer::{desk, Desk};

/// Keeps the sound going until it is dropped. A machine without loudspeakers simply stays quiet.
pub struct Output {
    desks: Receiver<Desk>,
    _open: Sender<()>,
}

impl Output {
    pub fn open() -> Self {
        let (send, desks) = channel();
        let (open, quit) = channel::<()>();
        let work = move || {
            let library = Arc::new(Library::make());
            loop {
                let wait = match play(&library, &send) {
                    Ok((_stream, lost)) => loop {
                        match quit.recv_timeout(Duration::from_millis(400)) {
                            Err(RecvTimeoutError::Timeout) if lost.load(Ordering::Relaxed) => break Duration::from_millis(100),
                            Err(RecvTimeoutError::Timeout) => {}
                            _ => return,
                        }
                    },
                    Err(_) => Duration::from_secs(3),
                };
                if !matches!(quit.recv_timeout(wait), Err(RecvTimeoutError::Timeout)) {
                    return;
                }
            }
        };
        // Without a thread there is no sound, and the game goes on.
        let _ = std::thread::Builder::new().name("sound".into()).spawn(work);
        Self { desks, _open: open }
    }

    /// A new desk, whenever a device has been opened. What was held at the old one is gone.
    pub fn desk(&self) -> Option<Desk> {
        self.desks.try_iter().last()
    }
}

fn play(library: &Arc<Library>, send: &Sender<Desk>) -> anyhow::Result<(cpal::Stream, Arc<AtomicBool>)> {
    let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow::anyhow!("no loudspeakers"))?;
    let found = device.default_output_config()?;
    anyhow::ensure!(found.sample_format() == SampleFormat::F32, "the device wants another kind of sample");
    let config: StreamConfig = found.config();
    let channels = usize::from(config.channels).max(1);
    let (desk, mut mixer) = desk(library.clone(), config.sample_rate);
    let lost = Arc::new(AtomicBool::new(false));
    let flag = lost.clone();
    let stream = device.build_output_stream(
        config,
        move |out: &mut [f32], _: &cpal::OutputCallbackInfo| mixer.render(out, channels),
        move |e| {
            if matches!(e.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated) {
                flag.store(true, Ordering::Relaxed);
            }
        },
        None,
    )?;
    stream.play()?;
    send.send(desk)?;
    Ok((stream, lost))
}
