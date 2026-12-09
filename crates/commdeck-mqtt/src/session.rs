//! [`Session`]: a synchronous MQTT connection over the Paho facade.

use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use commdeck_core::Qos;

use crate::generated;
use crate::{ErrorKind, MqttError, Result};

/// A user name and password for the broker.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    /// The user name (not empty).
    pub user: String,
    /// The password; it may be empty.
    pub password: String,
}

impl std::fmt::Debug for Credentials {
    /// Leaves the password out, so that it does not reach a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Where and how to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectOptions {
    /// The broker's host name or IP address.
    pub host: String,
    /// The broker's TCP port (1883 for MQTT without TLS).
    pub port: u16,
    /// The client identifier; empty: one is made up (`commdeck-<pid>-<n>`).
    pub client_id: String,
    /// `None`: connect without credentials.
    pub credentials: Option<Credentials>,
    /// The keep-alive interval (whole seconds).
    pub keep_alive: Duration,
    /// Start a clean session (no subscriptions or queued messages from an earlier one).
    pub clean_session: bool,
    /// How long connecting may take (whole seconds, at least one).
    pub connect_timeout: Duration,
}

impl ConnectOptions {
    /// The default port of MQTT without TLS.
    pub const DEFAULT_PORT: u16 = 1883;

    /// Options for `host:port` with the defaults: a made-up client id, no credentials, 30 s
    /// keep-alive, a clean session and a 5 s connect timeout.
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            client_id: String::new(),
            credentials: None,
            keep_alive: Duration::from_secs(30),
            clean_session: true,
            connect_timeout: Duration::from_secs(5),
        }
    }

    /// Paho's form of the address: `tcp://host:port`, with an IPv6 address in brackets.
    pub fn server_uri(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("tcp://[{}]:{}", self.host, self.port)
        } else {
            format!("tcp://{}:{}", self.host, self.port)
        }
    }
}

/// A message received from the broker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The topic it was published to.
    pub topic: String,
    /// The payload, as sent.
    pub payload: Vec<u8>,
    /// The QoS it was delivered with.
    pub qos: Qos,
    /// The broker's retain flag: a retained message sent on subscribing.
    pub retained: bool,
}

/// A connection to one broker. Every call blocks until Paho answers or its timeout expires.
///
/// Not `Send` (FB-011): create it, use it and drop it on one thread; [`MqttDriver`](crate::MqttDriver)
/// does that on its endpoint thread. Dropping it disconnects.
pub struct Session {
    inner: generated::Session,
    client_id: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

/// Numbers the made-up client ids of one process.
static CLIENT_IDS: AtomicU32 = AtomicU32::new(0);

impl Session {
    /// Connects to the broker.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::InvalidArgument`] for an empty host or user name, [`ErrorKind::Connect`] if the
    /// broker cannot be reached or refuses the connection.
    pub fn connect(options: &ConnectOptions) -> Result<Session> {
        if options.host.trim().is_empty() {
            return Err(MqttError::new(
                ErrorKind::InvalidArgument,
                "the broker's host is empty",
            ));
        }
        let (user, password) = match &options.credentials {
            Some(c) if c.user.is_empty() => {
                return Err(MqttError::new(
                    ErrorKind::InvalidArgument,
                    "the user name is empty",
                ));
            }
            Some(c) => (c.user.as_str(), c.password.as_str()),
            None => ("", ""),
        };
        let client_id = if options.client_id.is_empty() {
            let n = CLIENT_IDS.fetch_add(1, Ordering::Relaxed);
            format!("commdeck-{}-{n}", process::id())
        } else {
            options.client_id.clone()
        };
        let uri = options.server_uri();
        let mut inner =
            generated::Session::new(&uri, &client_id).map_err(|e| connect_error(&uri, e))?;
        inner
            .connect(
                user,
                password,
                whole_seconds(options.keep_alive, 0),
                options.clean_session,
                whole_seconds(options.connect_timeout, 1),
            )
            .map_err(|e| connect_error(&uri, e))?;
        Ok(Session { inner, client_id })
    }

    /// The client identifier used, made up or given.
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// Whether the connection is up.
    pub fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    /// Subscribes to a topic filter.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::InvalidArgument`] for an empty filter; otherwise as the broker or Paho answers.
    pub fn subscribe(&mut self, filter: &str, qos: Qos) -> Result<()> {
        if filter.is_empty() {
            return Err(MqttError::new(
                ErrorKind::InvalidArgument,
                "the topic filter is empty",
            ));
        }
        self.inner
            .subscribe(filter, i32::from(qos.level()))
            .map_err(error)
    }

    /// Unsubscribes from a topic filter.
    ///
    /// # Errors
    ///
    /// As the broker or Paho answers.
    pub fn unsubscribe(&mut self, filter: &str) -> Result<()> {
        self.inner.unsubscribe(filter).map_err(error)
    }

    /// Publishes a message and waits for Paho to send it (and, for QoS 1 and 2, for the broker to
    /// acknowledge it).
    ///
    /// # Errors
    ///
    /// [`ErrorKind::InvalidArgument`] for an empty topic or one with a wildcard (`+`, `#`), or a
    /// payload over 4 GiB; otherwise as the broker or Paho answers.
    pub fn publish(&mut self, topic: &str, payload: &[u8], qos: Qos, retain: bool) -> Result<()> {
        check_publish_topic(topic)?;
        if u32::try_from(payload.len()).is_err() {
            return Err(MqttError::new(
                ErrorKind::InvalidArgument,
                "the payload is larger than 4 GiB",
            ));
        }
        self.inner
            .publish(topic, payload, i32::from(qos.level()), retain)
            .map_err(error)
    }

    /// The next received message, waiting at most `timeout` (whole milliseconds) for one.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::ConnectionLost`] once the connection is lost.
    pub fn try_receive(&mut self, timeout: Duration) -> Result<Option<Message>> {
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        let Some(received) = self.inner.try_receive(ms).map_err(error)? else {
            return Ok(None);
        };
        let qos = received.qos();
        let qos = u8::try_from(qos)
            .ok()
            .and_then(Qos::from_level)
            .ok_or_else(|| {
                MqttError::new(ErrorKind::Backend, format!("Paho returned QoS {qos}"))
            })?;
        Ok(Some(Message {
            topic: received.topic().map_err(error)?,
            payload: received.payload().map_err(error)?,
            qos,
            retained: received.retained(),
        }))
    }

    /// Disconnects cleanly. Dropping the session does it too.
    ///
    /// # Errors
    ///
    /// As Paho answers (for example when the connection is already lost).
    pub fn disconnect(&mut self) -> Result<()> {
        self.inner.disconnect().map_err(error)
    }
}

/// A topic to publish to: not empty, no wildcards (MQTT 3.1.1, 4.7.1).
pub(crate) fn check_publish_topic(topic: &str) -> Result<()> {
    if topic.is_empty() {
        return Err(MqttError::new(
            ErrorKind::InvalidArgument,
            "the topic is empty",
        ));
    }
    if topic.contains(['+', '#']) {
        return Err(MqttError::new(
            ErrorKind::InvalidArgument,
            format!("cannot publish to `{topic}`: `+` and `#` are only for subscribing"),
        ));
    }
    Ok(())
}

/// `duration` in whole seconds, at least `min`, at most `u32::MAX`.
fn whole_seconds(duration: Duration, min: u32) -> u32 {
    u32::try_from(duration.as_secs())
        .unwrap_or(u32::MAX)
        .max(min)
}

fn connect_error(uri: &str, error: ferrobridge::Error) -> MqttError {
    let kind = match error {
        ferrobridge::Error::Cpp { .. } => ErrorKind::Connect,
        _ => ErrorKind::Backend,
    };
    MqttError::new(kind, format!("cannot connect to {uri}: {error}"))
}

/// Paho's `mqtt::exception` text starts with `MQTT error [<rc>]`; the facade's own text for a lost
/// connection is fixed. FB-022: the exception's class and code reach Rust only as text.
fn error(error: ferrobridge::Error) -> MqttError {
    let kind = match &error {
        ferrobridge::Error::Cpp { message, .. }
            if message.starts_with("MQTT error [-3]")
                || message.contains("the connection to the broker was lost") =>
        {
            ErrorKind::ConnectionLost
        }
        ferrobridge::Error::Cpp { .. } => ErrorKind::Rejected,
        _ => ErrorKind::Backend,
    };
    MqttError::new(kind, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_uris_bracket_ipv6_addresses() {
        assert_eq!(
            ConnectOptions::new("localhost", 1883).server_uri(),
            "tcp://localhost:1883"
        );
        assert_eq!(
            ConnectOptions::new("::1", 1884).server_uri(),
            "tcp://[::1]:1884"
        );
        assert_eq!(
            ConnectOptions::new("[::1]", 1884).server_uri(),
            "tcp://[::1]:1884"
        );
    }

    #[test]
    fn publish_topics_have_no_wildcards() {
        assert!(check_publish_topic("a/b").is_ok());
        for bad in ["", "a/+", "a/#", "#"] {
            let error = check_publish_topic(bad).err();
            assert_eq!(
                error.map(|e| e.kind()),
                Some(ErrorKind::InvalidArgument),
                "{bad}"
            );
        }
    }

    #[test]
    fn errors_are_classified_from_paho_text() {
        let cpp = |message: &str| ferrobridge::Error::Cpp {
            item: "commdeck_mqtt::Session::publish",
            message: message.to_owned(),
        };
        assert_eq!(
            error(cpp("MQTT error [-3]: Disconnected")).kind(),
            ErrorKind::ConnectionLost
        );
        assert_eq!(
            error(cpp("the connection to the broker was lost")).kind(),
            ErrorKind::ConnectionLost
        );
        assert_eq!(
            error(cpp("MQTT error [-9]: Bad QoS")).kind(),
            ErrorKind::Rejected
        );
        assert_eq!(
            error(ferrobridge::Error::NullPointer { item: "x" }).kind(),
            ErrorKind::Backend
        );
        let connect = connect_error("tcp://h:1", cpp("MQTT error [-1]: TCP/TLS connect failure"));
        assert_eq!(connect.kind(), ErrorKind::Connect);
        assert!(
            connect
                .message()
                .starts_with("cannot connect to tcp://h:1: ")
        );
    }

    #[test]
    fn credentials_hide_the_password_in_debug() {
        let c = Credentials {
            user: "u".into(),
            password: "secret".into(),
        };
        assert!(!format!("{c:?}").contains("secret"));
    }

    #[test]
    fn whole_seconds_clamps() {
        assert_eq!(whole_seconds(Duration::from_millis(500), 1), 1);
        assert_eq!(whole_seconds(Duration::from_secs(30), 0), 30);
    }
}
