//! xpire's call recorder: the mixed call audio, as it is heard,
//! written to a local WAV file. Off until asked; the microphone is
//! never part of it. Frames arrive on the call thread, so tapping
//! one never blocks: a full queue drops the frame.

use std::{
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    thread::JoinHandle,
};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static FRAMES: AtomicU64 = AtomicU64::new(0);
/// The last writer failure nobody has been told about yet.
static FAILURE: Mutex<Option<String>> = Mutex::new(None);
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

struct Live {
    sender: SyncSender<Vec<i16>>,
    writer: JoinHandle<Result<(), String>>,
}

/// Whether a recording is being written now. False again the
/// moment the writer dies, so nothing claims a recording that
/// has already ended in failure.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Frames that reached the recorder since it started. Zero a few
/// seconds in means no call audio is reaching it: deafened, or no
/// output device for the mix to be made for.
pub fn frames() -> u64 {
    FRAMES.load(Ordering::Relaxed)
}

/// The writer failure waiting to be shown, if any. Taken once.
pub fn take_failure() -> Option<String> {
    FAILURE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
}

fn note_failure(error: &str) {
    let mut failure = FAILURE.lock().unwrap_or_else(|error| error.into_inner());
    if failure.is_none() {
        *failure = Some(error.to_owned());
    }
}

/// One mixed frame of the call, 48 kHz interleaved stereo. Called
/// on the call thread; dropped when not recording or when the
/// writer is behind.
pub fn tap(frame: &[i16]) {
    if !active() {
        return;
    }
    FRAMES.fetch_add(1, Ordering::Relaxed);
    if let Ok(live) = LIVE.lock()
        && let Some(live) = live.as_ref()
    {
        let _ = live.sender.try_send(frame.to_vec());
    }
}

/// Start recording into `<data>/xpire-recordings/call-<ms>.wav`.
/// The file is opened here, so a failure means nothing records.
/// The header is finalized when [`stop`] ends the writer.
pub fn start(data_dir: &Path, now_ms: u64) -> Result<PathBuf, String> {
    {
        let mut live = LIVE.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(running) = live.as_ref() {
            if !running.writer.is_finished() {
                return Err("already recording".into());
            }
            // The writer died on its own. Its failure is reported
            // instead of silently starting over it; the next press
            // starts clean.
            let dead = live.take().unwrap();
            drop(dead.sender);
            let _ = dead.writer.join();
            ACTIVE.store(false, Ordering::Relaxed);
            if let Some(error) = take_failure() {
                return Err(format!("the last recording failed: {error}"));
            }
        }
    }
    let dir = data_dir.join("xpire-recordings");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(format!("call-{now_ms}.wav"));
    let mut file = std::fs::File::create(&path).map_err(|error| error.to_string())?;
    file.write_all(&wav_header(0))
        .map_err(|error| error.to_string())?;
    let (sender, receiver) = sync_channel::<Vec<i16>>(100);
    let writer = std::thread::spawn(move || {
        let mut bytes: u64 = 0;
        let mut failure: Option<String> = None;
        while let Ok(frame) = receiver.recv() {
            let mut raw = Vec::with_capacity(frame.len() * 2);
            for sample in frame {
                raw.extend_from_slice(&sample.to_le_bytes());
            }
            if let Err(error) = file.write_all(&raw) {
                failure = Some(error.to_string());
                break;
            }
            bytes += raw.len() as u64;
        }
        // Finalize: the real sizes into the header written at start,
        // even after a write failure, so what was written stays a
        // readable WAV.
        let finalized = file
            .seek(SeekFrom::Start(0))
            .and_then(|_| file.write_all(&wav_header(bytes.min(u64::from(u32::MAX - 36)) as u32)))
            .and_then(|_| file.flush());
        if failure.is_none()
            && let Err(error) = finalized
        {
            failure = Some(error.to_string());
        }
        ACTIVE.store(false, Ordering::Relaxed);
        match failure {
            Some(error) => {
                note_failure(&error);
                Err(error)
            }
            None => Ok(()),
        }
    });
    FRAMES.store(0, Ordering::Relaxed);
    *LIVE.lock().unwrap_or_else(|error| error.into_inner()) = Some(Live { sender, writer });
    ACTIVE.store(true, Ordering::Relaxed);
    Ok(path)
}

/// Stop recording and wait for the writer to finalize the file's
/// header. `Ok(true)` is a finished recording, `Ok(false)` none
/// was running, and `Err` is the writer's failure: the file may
/// hold only part of the call, and must not be reported as saved
/// whole.
pub fn stop() -> Result<bool, String> {
    let live = LIVE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    let Some(live) = live else {
        ACTIVE.store(false, Ordering::Relaxed);
        return Ok(false);
    };
    ACTIVE.store(false, Ordering::Relaxed);
    drop(live.sender);
    match live.writer.join() {
        Ok(Ok(())) => Ok(true),
        Ok(Err(error)) => {
            // The failure is this stop's answer; it is not also
            // left waiting to surface again later.
            let _ = take_failure();
            Err(error)
        }
        Err(_) => Err("the recording writer stopped unexpectedly".into()),
    }
}

/// A 44-byte WAV header for 48 kHz stereo 16-bit PCM holding
/// `data_bytes` of samples.
fn wav_header(data_bytes: u32) -> [u8; 44] {
    let mut header = [0u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&1u16.to_le_bytes());
    header[22..24].copy_from_slice(&2u16.to_le_bytes());
    header[24..28].copy_from_slice(&48_000u32.to_le_bytes());
    header[28..32].copy_from_slice(&192_000u32.to_le_bytes());
    header[32..34].copy_from_slice(&4u16.to_le_bytes());
    header[34..36].copy_from_slice(&16u16.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xpire_recorder_writes_a_finalized_wav() {
        let dir = std::env::temp_dir().join(format!("xpire-recorder-test-{}", std::process::id()));
        let path = start(&dir, 1234).unwrap();
        assert!(active());
        tap(&[100, -100, 200, -200]);
        tap(&[300, -300, 400, -400]);
        // Stop waits for the writer, so the header is final as
        // soon as it returns.
        assert_eq!(stop(), Ok(true));
        assert!(!active());
        assert_eq!(stop(), Ok(false));
        let bytes = std::fs::read(&path).unwrap_or_default();
        assert_eq!(bytes.len(), 44 + 16);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[22..24], 2u16.to_le_bytes());
        assert_eq!(&bytes[24..28], 48_000u32.to_le_bytes());
        assert_eq!(&bytes[44..46], 100i16.to_le_bytes());
        let _ = std::fs::remove_dir_all(dir);
    }
}
