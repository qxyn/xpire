//! xpire's call recorder: the mixed call audio, as it is heard,
//! written to a local WAV file. Off until asked; the microphone is
//! never part of it. Frames arrive on the call thread, so tapping
//! one never blocks: a full queue drops the frame.

use std::{
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static SENDER: Mutex<Option<SyncSender<Vec<i16>>>> = Mutex::new(None);

/// Whether a recording is being written now.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// One mixed frame of the call, 48 kHz interleaved stereo. Called
/// on the call thread; dropped when not recording or when the
/// writer is behind.
pub fn tap(frame: &[i16]) {
    if !active() {
        return;
    }
    if let Ok(sender) = SENDER.lock()
        && let Some(sender) = sender.as_ref()
    {
        let _ = sender.try_send(frame.to_vec());
    }
}

/// Start recording into `<data>/xpire-recordings/call-<ms>.wav`.
/// The file is opened here, so a failure means nothing records.
/// The header is finalized when [`stop`] ends the writer.
pub fn start(data_dir: &Path, now_ms: u64) -> Result<PathBuf, String> {
    if active() {
        return Err("already recording".into());
    }
    let dir = data_dir.join("xpire-recordings");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(format!("call-{now_ms}.wav"));
    let mut file = std::fs::File::create(&path).map_err(|error| error.to_string())?;
    file.write_all(&wav_header(0))
        .map_err(|error| error.to_string())?;
    let (sender, receiver) = sync_channel::<Vec<i16>>(100);
    std::thread::spawn(move || {
        let mut bytes: u64 = 0;
        while let Ok(frame) = receiver.recv() {
            let mut raw = Vec::with_capacity(frame.len() * 2);
            for sample in frame {
                raw.extend_from_slice(&sample.to_le_bytes());
            }
            if file.write_all(&raw).is_err() {
                break;
            }
            bytes += raw.len() as u64;
        }
        // Finalize: the real sizes into the header written at start.
        let _ = file.seek(SeekFrom::Start(0));
        let _ = file.write_all(&wav_header(bytes.min(u64::from(u32::MAX - 36)) as u32));
        let _ = file.flush();
    });
    *SENDER.lock().unwrap_or_else(|error| error.into_inner()) = Some(sender);
    ACTIVE.store(true, Ordering::Relaxed);
    Ok(path)
}

/// Stop recording; the writer finalizes the file's header as its
/// queue drains. Whether one was running.
pub fn stop() -> bool {
    let was = ACTIVE.swap(false, Ordering::Relaxed);
    if let Ok(mut sender) = SENDER.lock() {
        *sender = None;
    }
    was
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
        assert!(stop());
        assert!(!active());
        // The writer finalizes as it drains; wait for the header.
        let mut bytes = Vec::new();
        for _ in 0..100 {
            bytes = std::fs::read(&path).unwrap_or_default();
            if bytes.len() == 44 + 16 && &bytes[40..44] == 16u32.to_le_bytes() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(bytes.len(), 44 + 16);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[22..24], 2u16.to_le_bytes());
        assert_eq!(&bytes[24..28], 48_000u32.to_le_bytes());
        assert_eq!(&bytes[44..46], 100i16.to_le_bytes());
        let _ = std::fs::remove_dir_all(dir);
    }
}
