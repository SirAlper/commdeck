//! Test fixture: a pair of connected pseudo-terminals made by `socat`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use commdeck_serial::{Result, SerialPort};

/// Two pseudo-terminals connected back to back by `socat`, reachable at `a()` and `b()`.
/// `socat` is stopped and the links are removed when the pair is dropped.
pub struct PtyPair {
    dir: PathBuf,
    socat: Child,
}

impl PtyPair {
    /// Starts `socat`; `None` (after printing why) if `socat` is not installed.
    pub fn start() -> Option<PtyPair> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "commdeck-serial-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if let Err(error) = std::fs::create_dir_all(&dir) {
            panic!("creating {}: {error}", dir.display());
        }
        let link = |name: &str| format!("pty,raw,echo=0,link={}", dir.join(name).display());
        let socat = match Command::new("socat")
            .args(["-d", "-d", &link("a"), &link("b")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                eprintln!(
                    "skipped: `socat` is not installed (brew install socat / apt install socat)"
                );
                let _ = std::fs::remove_dir_all(&dir);
                return None;
            }
            Err(error) => panic!("starting socat failed: {error}"),
        };
        let pair = PtyPair { dir, socat };
        let deadline = Instant::now() + Duration::from_secs(5);
        while !(pair.a().exists() && pair.b().exists()) {
            assert!(
                Instant::now() < deadline,
                "socat did not create both links within 5 s"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(pair)
    }

    /// One end.
    pub fn a(&self) -> PathBuf {
        self.dir.join("a")
    }

    /// The other end.
    pub fn b(&self) -> PathBuf {
        self.dir.join("b")
    }

    /// Stops `socat`, which closes both pseudo-terminal masters.
    pub fn stop(&mut self) {
        let _ = self.socat.kill();
        let _ = self.socat.wait();
    }
}

impl Drop for PtyPair {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Reads until `len` bytes have arrived or `within` has passed; returns what arrived.
pub fn read_up_to(port: &mut SerialPort, len: usize, within: Duration) -> Result<Vec<u8>> {
    let deadline = Instant::now() + within;
    let mut received = Vec::with_capacity(len);
    let mut buf = [0u8; 256];
    while received.len() < len && Instant::now() < deadline {
        let want = (len - received.len()).min(buf.len());
        let n = port.read(&mut buf[..want])?;
        received.extend_from_slice(&buf[..n]);
    }
    Ok(received)
}

/// The path as a `String` for [`commdeck_serial::SerialConfig`].
pub fn path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
