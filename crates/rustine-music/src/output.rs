//! Sortie audio de la plateforme.

use crate::Source;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

/// Joue une source jusqu'à sa destruction.
pub struct Output {
    quit: Arc<AtomicBool>,
    #[cfg(unix)]
    child: Arc<std::sync::Mutex<Option<std::process::Child>>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Output {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        #[cfg(unix)] // débloque une écriture en attente dans le tube
        if let Some(c) = &mut *self.child.lock().unwrap() {
            let _ = c.kill();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Un exécutable statique ne peut charger ni libpulse ni libasound : le son part dans un tube vers le lecteur du
/// système, ce qui marche avec PipeWire, PulseAudio et ALSA.
#[cfg(unix)]
mod system {
    use super::*;
    use crate::RATE;
    use rustine_core::session;
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::process::{Command, Stdio};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const PLAYERS: [&str; 3] = [
        "pacat --playback --raw --format=s16le --rate=44100 --channels=2 --latency-msec=60 --client-name=Rustine",
        "pw-cat --playback --raw --format=s16 --rate=44100 --channels=2 --latency=60ms -",
        "aplay -q -t raw -f S16_LE -r 44100 -c 2 -",
    ];

    impl Output {
        pub fn start(source: Arc<dyn Source>) -> Option<Self> {
            let quit = Arc::new(AtomicBool::new(false));
            let child = Arc::new(Mutex::new(None));
            let (q, c) = (quit.clone(), child.clone());
            let thread = std::thread::Builder::new().name("son".into()).spawn(move || play(&*source, &q, &c)).ok()?;
            Some(Self { quit, child, thread: Some(thread) })
        }
    }

    fn play(source: &dyn Source, quit: &AtomicBool, child: &Mutex<Option<std::process::Child>>) {
        let second = u64::from(RATE) * 4;
        for line in PLAYERS {
            let mut words = line.split(' ');
            let mut c = Command::new(words.next().unwrap());
            c.args(words).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            session::dies_with_us(session::as_user(&mut c), libc::SIGKILL);
            let Ok(mut running) = c.spawn() else { continue };
            let mut pipe = running.stdin.take().unwrap();
            unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_SETPIPE_SZ, 8192) }; // tube court : faible latence
            *child.lock().unwrap() = Some(running);
            let begin = Instant::now();
            let mut written = 0u64;
            let mut buffer = [0i16; 2048];
            while !quit.load(Ordering::Relaxed) {
                // Le tube plein donne le rythme, sauf si le lecteur avale tout plus vite que le temps réel.
                if written as f64 / second as f64 - begin.elapsed().as_secs_f64() > 0.25 {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                source.render(&mut buffer);
                let bytes: Vec<u8> = buffer.iter().flat_map(|v| v.to_le_bytes()).collect();
                if pipe.write_all(&bytes).is_err() {
                    break;
                }
                written += bytes.len() as u64
            }
            drop(pipe);
            if let Some(mut c) = child.lock().unwrap().take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            // Arrêté après avoir vraiment joué : inutile d'en essayer un autre.
            if quit.load(Ordering::Relaxed) || written > second * 2 {
                break;
            }
        }
    }
}

/// waveOut, présent sur tous les Windows.
#[cfg(windows)]
mod system {
    use super::*;
    use crate::RATE;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Media::Audio::*;
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    const FRAMES: usize = 2048;

    impl Output {
        pub fn start(source: Arc<dyn Source>) -> Option<Self> {
            let quit = Arc::new(AtomicBool::new(false));
            let q = quit.clone();
            let thread = std::thread::Builder::new().name("son".into()).spawn(move || unsafe { play(&*source, &q) }).ok()?;
            Some(Self { quit, thread: Some(thread) })
        }
    }

    /// Tout reste dans ce fil : le périphérique, ses tampons et leur libération.
    unsafe fn play(source: &dyn Source, quit: &AtomicBool) {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            wBitsPerSample: 16,
            nBlockAlign: 4,
            nAvgBytesPerSec: RATE * 4,
            cbSize: 0,
        };
        unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            if event.is_null() {
                return;
            }
            let mut device = std::ptr::null_mut();
            if waveOutOpen(&mut device, WAVE_MAPPER, &format, event as usize, 0, CALLBACK_EVENT) != 0 {
                CloseHandle(event);
                return;
            }
            const SIZE: u32 = size_of::<WAVEHDR>() as u32;
            let mut data = vec![[0i16; FRAMES * 2]; 4];
            let mut headers: Vec<WAVEHDR> = data
                .iter_mut()
                .map(|d| WAVEHDR { lpData: d.as_mut_ptr().cast(), dwBufferLength: size_of_val(d) as u32, ..std::mem::zeroed() })
                .collect();
            for h in &mut headers {
                waveOutPrepareHeader(device, h, SIZE);
            }
            while !quit.load(Ordering::Relaxed) {
                for h in &mut headers {
                    // Écrit par le pilote, dans un autre fil.
                    if std::ptr::read_volatile(&raw const h.dwFlags) & WHDR_INQUEUE == 0 {
                        source.render(std::slice::from_raw_parts_mut(h.lpData.cast(), FRAMES * 2));
                        waveOutWrite(device, h, SIZE);
                    }
                }
                WaitForSingleObject(event, 50);
            }
            waveOutReset(device);
            for h in &mut headers {
                waveOutUnprepareHeader(device, h, SIZE);
            }
            waveOutClose(device);
            CloseHandle(event);
        }
    }
}
