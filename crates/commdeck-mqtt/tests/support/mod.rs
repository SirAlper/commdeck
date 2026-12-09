//! Test fixture: a `mosquitto` broker on a free loopback port, plus its command line clients.

#![allow(dead_code)] // Each test file uses a part of the fixture.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Where Homebrew and Debian put the broker, which is often not on `PATH` (`sbin`).
const SBIN_DIRS: &[&str] = &["/opt/homebrew/sbin", "/usr/local/sbin", "/usr/sbin"];
const BIN_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

/// Finds `name` on `PATH` or in `dirs`; `env` (for example `MOSQUITTO`) wins if set.
fn find(name: &str, env: &str, dirs: &[&str]) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    let on_path = std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .unwrap_or_default();
    on_path
        .into_iter()
        .chain(dirs.iter().map(PathBuf::from))
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// A `mosquitto` broker listening on `127.0.0.1:port()`, anonymous access allowed. It is stopped
/// and its directory removed when dropped.
pub struct Broker {
    dir: PathBuf,
    port: u16,
    child: Child,
}

impl Broker {
    /// Starts a broker; `None` (after printing why) if `mosquitto` is not installed.
    pub fn start() -> Option<Broker> {
        let Some(mosquitto) = find("mosquitto", "MOSQUITTO", SBIN_DIRS) else {
            eprintln!(
                "skipped: `mosquitto` is not installed (brew install mosquitto / apt install \
                 mosquitto mosquitto-clients), or set MOSQUITTO"
            );
            return None;
        };
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "commdeck-mqtt-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if let Err(error) = std::fs::create_dir_all(&dir) {
            panic!("creating {}: {error}", dir.display());
        }
        let port = free_port();
        let config = dir.join("mosquitto.conf");
        let text = format!("listener {port} 127.0.0.1\nallow_anonymous true\n");
        if let Err(error) = std::fs::write(&config, text) {
            panic!("writing {}: {error}", config.display());
        }
        let child = match Command::new(&mosquitto)
            .arg("-c")
            .arg(&config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => panic!("starting {} failed: {error}", mosquitto.display()),
        };
        let broker = Broker { dir, port, child };
        broker.wait_until_listening();
        Some(broker)
    }

    fn wait_until_listening(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        while TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err() {
            assert!(
                Instant::now() < deadline,
                "mosquitto did not listen on {addr} within 5 s"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The broker's port on 127.0.0.1.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Stops the broker; connected clients lose their connection.
    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Runs `mosquitto_pub` once: `-t topic -m message` plus `extra` arguments.
    pub fn publish(&self, topic: &str, message: &str, extra: &[&str]) {
        let status = Command::new(client("mosquitto_pub"))
            .args([
                "-h",
                "127.0.0.1",
                "-p",
                &self.port.to_string(),
                "-t",
                topic,
                "-m",
                message,
            ])
            .args(extra)
            .status();
        match status {
            Ok(status) if status.success() => {}
            other => panic!("mosquitto_pub failed: {other:?}"),
        }
    }

    /// Starts `mosquitto_sub` on `topic`, exiting after `count` messages (one per line on stdout) or
    /// 10 s. It gives no sign once it is subscribed: a test publishes retained messages, which it
    /// receives whenever it subscribes.
    pub fn subscriber(&self, topic: &str, count: usize) -> Subscriber {
        let child = Command::new(client("mosquitto_sub"))
            .args([
                "-h",
                "127.0.0.1",
                "-p",
                &self.port.to_string(),
                "-t",
                topic,
                "-C",
            ])
            .arg(count.to_string())
            .args(["-W", "10"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let child = match child {
            Ok(child) => child,
            Err(error) => panic!("starting mosquitto_sub failed: {error}"),
        };
        Subscriber { child }
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A running `mosquitto_sub`.
pub struct Subscriber {
    child: Child,
}

impl Subscriber {
    /// Waits for it to exit (after its message count, or its 10 s timeout) and returns its lines.
    pub fn lines(self) -> Vec<String> {
        let output = match self.child.wait_with_output() {
            Ok(output) => output,
            Err(error) => panic!("waiting for mosquitto_sub failed: {error}"),
        };
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn client(name: &str) -> PathBuf {
    let env = name.to_uppercase();
    match find(name, &env, BIN_DIRS) {
        Some(path) => path,
        None => panic!("`{name}` is not installed (it comes with mosquitto)"),
    }
}

/// A loopback port that was free a moment ago.
pub fn free_port() -> u16 {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|l| l.local_addr()) {
        Ok(addr) => addr.port(),
        Err(error) => panic!("finding a free port: {error}"),
    }
}
