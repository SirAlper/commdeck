//! Profiles: saved bridges, as versioned TOML (ADR-0004, ADR-0007).
//!
//! A file without a version, or from a newer CommDeck, is refused with a message. Unknown
//! fields are refused too, naming the field, so a typo is never ignored silently. A new
//! bridge binds to loopback; any other address is allowed, and the UI warns about it.
//!
//! Version 2 adds serial ↔ MQTT bridges (an `mqtt` table instead of `tcp`). A profile is
//! written with the lowest version that holds it, so one without MQTT bridges stays readable
//! by CommDeck 0.1.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The newest profile format this CommDeck reads and writes.
pub const PROFILE_VERSION: u32 = 2;

/// The oldest profile format this CommDeck reads.
pub const OLDEST_PROFILE_VERSION: u32 = 1;

/// The port a new bridge listens on.
pub const DEFAULT_BRIDGE_PORT: u16 = 7000;

/// The port of MQTT without TLS.
pub const DEFAULT_MQTT_PORT: u16 = 1883;

/// A saved set of bridges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// The format version: [`OLDEST_PROFILE_VERSION`] to [`PROFILE_VERSION`]. Writing uses the
    /// lowest version that holds the bridges, whatever this says.
    pub version: u32,
    /// The bridges.
    #[serde(default)]
    pub bridges: Vec<BridgeProfile>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile::new(Vec::new())
    }
}

/// One bridge: a serial port and a TCP server or an MQTT broker. With neither `tcp` nor `mqtt`
/// it is a TCP bridge on the default address (as in version 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeProfile {
    /// A name for people.
    pub name: String,
    /// The serial side.
    pub serial: SerialSettings,
    /// The TCP side of a serial ↔ TCP bridge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tcp: Option<TcpSettings>,
    /// The MQTT side of a serial ↔ MQTT bridge (version 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mqtt: Option<MqttSettings>,
}

/// The other side of a bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeLink {
    /// A TCP server.
    Tcp(TcpSettings),
    /// An MQTT broker.
    Mqtt(MqttSettings),
}

impl BridgeProfile {
    /// A serial ↔ TCP bridge.
    pub fn tcp(name: impl Into<String>, serial: SerialSettings, tcp: TcpSettings) -> Self {
        Self {
            name: name.into(),
            serial,
            tcp: Some(tcp),
            mqtt: None,
        }
    }

    /// A serial ↔ MQTT bridge.
    pub fn mqtt(name: impl Into<String>, serial: SerialSettings, mqtt: MqttSettings) -> Self {
        Self {
            name: name.into(),
            serial,
            tcp: None,
            mqtt: Some(mqtt),
        }
    }

    /// The other side: MQTT if `mqtt` is set, otherwise TCP (the default address if `tcp` is
    /// not set either).
    pub fn link(&self) -> BridgeLink {
        match (&self.mqtt, &self.tcp) {
            (Some(mqtt), _) => BridgeLink::Mqtt(mqtt.clone()),
            (None, tcp) => BridgeLink::Tcp(tcp.clone().unwrap_or_default()),
        }
    }
}

/// The serial side of a bridge, as plain data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerialSettings {
    /// The device path.
    pub path: String,
    /// Bits per second.
    #[serde(default = "default_baud_rate")]
    pub baud_rate: u32,
    /// Data bits, 5 to 8.
    #[serde(default = "default_data_bits")]
    pub data_bits: u8,
    /// Parity.
    #[serde(default)]
    pub parity: ParitySetting,
    /// Stop bits.
    #[serde(default)]
    pub stop_bits: StopBitsSetting,
    /// Flow control.
    #[serde(default)]
    pub flow_control: FlowControlSetting,
    /// The backend's name (`ferrobridge` or `serialport`); the default backend if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
}

impl SerialSettings {
    /// 115200 8N1 on `path`.
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            baud_rate: default_baud_rate(),
            data_bits: default_data_bits(),
            parity: ParitySetting::default(),
            stop_bits: StopBitsSetting::default(),
            flow_control: FlowControlSetting::default(),
            backend: None,
        }
    }
}

fn default_baud_rate() -> u32 {
    115_200
}

fn default_data_bits() -> u8 {
    8
}

/// Parity, by name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParitySetting {
    /// No parity bit.
    #[default]
    None,
    /// Odd.
    Odd,
    /// Even.
    Even,
    /// Always 1.
    Mark,
    /// Always 0.
    Space,
}

/// Stop bits, as written: `"1"`, `"1.5"` or `"2"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopBitsSetting {
    /// 1.
    #[default]
    #[serde(rename = "1")]
    One,
    /// 1.5.
    #[serde(rename = "1.5")]
    OnePointFive,
    /// 2.
    #[serde(rename = "2")]
    Two,
}

/// Flow control, by name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlowControlSetting {
    /// None.
    #[default]
    None,
    /// XON/XOFF.
    Software,
    /// RTS/CTS.
    Hardware,
}

/// The TCP side of a bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TcpSettings {
    /// Where the bridge listens.
    pub bind: SocketAddr,
}

impl Default for TcpSettings {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_BRIDGE_PORT)),
        }
    }
}

impl TcpSettings {
    /// Whether only this machine can connect.
    pub fn is_loopback(&self) -> bool {
        self.bind.ip().is_loopback()
    }
}

/// The MQTT side of a bridge: messages on `subscribe` go to the device, and what the device
/// sends is published to `publish`. Credentials are not stored in profiles (ADR-0007), so the
/// broker must allow the connection without them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MqttSettings {
    /// The broker's host name or IP address.
    pub host: String,
    /// The broker's port.
    #[serde(default = "default_mqtt_port")]
    pub port: u16,
    /// The client id; a made-up one if absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub client_id: String,
    /// The topic filter whose messages go to the device; none if empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subscribe: String,
    /// The topic the device's data is published to; none if empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub publish: String,
    /// The QoS for both directions, 0 to 2.
    #[serde(default)]
    pub qos: u8,
    /// Publish one message per line the device sends (`true`), or each chunk as it arrives.
    #[serde(default = "default_true")]
    pub split_lines: bool,
}

impl MqttSettings {
    /// A broker on `host` at the default port, with no topics yet.
    pub fn new(host: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port: DEFAULT_MQTT_PORT,
            client_id: String::new(),
            subscribe: String::new(),
            publish: String::new(),
            qos: 0,
            split_lines: true,
        }
    }

    /// The first thing wrong with the settings, as a sentence.
    pub fn problem(&self) -> Option<&'static str> {
        if self.host.trim().is_empty() {
            Some("the MQTT host is empty")
        } else if self.port == 0 {
            Some("the MQTT port must be 1 to 65535")
        } else if self.qos > 2 {
            Some("qos must be 0, 1 or 2")
        } else if self.subscribe.trim().is_empty() && self.publish.trim().is_empty() {
            Some("give a topic to subscribe to, one to publish to, or both")
        } else if self.publish.contains(['+', '#']) {
            Some("the publish topic cannot hold `+` or `#`")
        } else {
            None
        }
    }
}

fn default_mqtt_port() -> u16 {
    DEFAULT_MQTT_PORT
}

fn default_true() -> bool {
    true
}

/// Why a profile could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    /// The file has no `version`.
    #[error("this is not a CommDeck profile: it has no `version`")]
    MissingVersion,
    /// The file comes from a newer CommDeck.
    #[error(
        "this profile has version {0}, made by a newer CommDeck; this one reads version {PROFILE_VERSION}"
    )]
    Newer(u32),
    /// The version is not one this CommDeck knows.
    #[error("profile version {0} is not supported")]
    Unsupported(i64),
    /// The TOML is malformed or has unknown or wrong fields.
    #[error("{0}")]
    Format(String),
    /// A value is out of range.
    #[error("bridge \"{bridge}\": {message}")]
    Invalid {
        /// The bridge's name.
        bridge: String,
        /// What is wrong.
        message: String,
    },
    /// The file could not be read or written.
    #[error("{path}: {message}")]
    Io {
        /// The file.
        path: String,
        /// The system's text.
        message: String,
    },
}

impl Profile {
    /// A profile of `bridges`, with the lowest version that holds them.
    pub fn new(bridges: Vec<BridgeProfile>) -> Self {
        let version = Profile::version_for(&bridges);
        Self { version, bridges }
    }

    fn version_for(bridges: &[BridgeProfile]) -> u32 {
        if bridges.iter().any(|b| b.mqtt.is_some()) {
            2
        } else {
            1
        }
    }

    /// Reads a profile from TOML text.
    ///
    /// # Errors
    ///
    /// See [`ProfileError`].
    pub fn from_toml(text: &str) -> Result<Profile, ProfileError> {
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| ProfileError::Format(e.to_string()))?;
        match table.get("version") {
            None => return Err(ProfileError::MissingVersion),
            Some(toml::Value::Integer(v))
                if (i64::from(OLDEST_PROFILE_VERSION)..=i64::from(PROFILE_VERSION)).contains(v) => {
            }
            Some(toml::Value::Integer(v)) if *v > i64::from(PROFILE_VERSION) => {
                return Err(ProfileError::Newer(u32::try_from(*v).unwrap_or(u32::MAX)));
            }
            Some(toml::Value::Integer(v)) => return Err(ProfileError::Unsupported(*v)),
            Some(_) => {
                return Err(ProfileError::Format(
                    "`version` must be a whole number".to_owned(),
                ));
            }
        }
        let profile: Profile =
            toml::from_str(text).map_err(|e| ProfileError::Format(e.to_string()))?;
        profile.validate()?;
        if profile.version < Profile::version_for(&profile.bridges) {
            return Err(ProfileError::Format(format!(
                "MQTT bridges need `version = 2`; this profile says {}",
                profile.version
            )));
        }
        Ok(profile)
    }

    /// The profile as TOML text.
    ///
    /// # Errors
    ///
    /// If a value cannot be written as TOML (not expected for valid profiles).
    pub fn to_toml(&self) -> Result<String, ProfileError> {
        let written = Profile::new(self.bridges.clone());
        toml::to_string_pretty(&written).map_err(|e| ProfileError::Format(e.to_string()))
    }

    /// Reads a profile file.
    ///
    /// # Errors
    ///
    /// See [`ProfileError`].
    pub fn load(path: &Path) -> Result<Profile, ProfileError> {
        let text = std::fs::read_to_string(path).map_err(|e| io_error(path, &e))?;
        Profile::from_toml(&text)
    }

    /// Writes the profile to a file.
    ///
    /// # Errors
    ///
    /// See [`ProfileError`].
    pub fn save(&self, path: &Path) -> Result<(), ProfileError> {
        std::fs::write(path, self.to_toml()?).map_err(|e| io_error(path, &e))
    }

    fn validate(&self) -> Result<(), ProfileError> {
        for bridge in &self.bridges {
            let invalid = |message: &str| ProfileError::Invalid {
                bridge: bridge.name.clone(),
                message: message.to_owned(),
            };
            if !(5..=8).contains(&bridge.serial.data_bits) {
                return Err(invalid("data_bits must be 5, 6, 7 or 8"));
            }
            if bridge.serial.baud_rate == 0 {
                return Err(invalid("baud_rate must be above 0"));
            }
            if bridge.tcp.is_some() && bridge.mqtt.is_some() {
                return Err(invalid("a bridge has a `tcp` or an `mqtt` side, not both"));
            }
            if let Some(problem) = bridge.mqtt.as_ref().and_then(MqttSettings::problem) {
                return Err(invalid(problem));
            }
        }
        Ok(())
    }
}

fn io_error(path: &Path, error: &std::io::Error) -> ProfileError {
    ProfileError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAND_WRITTEN: &str = r#"
# My lab bench.
version = 1

[[bridges]]
name = "Board console"
serial = { path = "/dev/ttyUSB0", baud_rate = 9600, parity = "even", stop_bits = "2" }
tcp = { bind = "0.0.0.0:7001" }

[[bridges]]
name = "Modem"

[bridges.serial]
path = "/dev/ttyACM0"
data_bits = 7
flow_control = "hardware"
backend = "serialport"
"#;

    #[test]
    fn a_hand_written_profile_loads_with_defaults() {
        let profile = Profile::from_toml(HAND_WRITTEN).unwrap();
        assert_eq!(profile.version, 1);
        let [console, modem] = profile.bridges.as_slice() else {
            panic!("two bridges")
        };
        assert_eq!(console.serial.baud_rate, 9600);
        assert_eq!(console.serial.data_bits, 8);
        assert_eq!(console.serial.parity, ParitySetting::Even);
        assert_eq!(console.serial.stop_bits, StopBitsSetting::Two);
        let BridgeLink::Tcp(console_tcp) = console.link() else {
            panic!("a TCP bridge")
        };
        assert!(!console_tcp.is_loopback());
        assert_eq!(modem.serial.baud_rate, 115_200);
        assert_eq!(modem.serial.data_bits, 7);
        assert_eq!(modem.serial.flow_control, FlowControlSetting::Hardware);
        assert_eq!(modem.serial.backend.as_deref(), Some("serialport"));
        assert_eq!(modem.tcp, None);
        let BridgeLink::Tcp(modem_tcp) = modem.link() else {
            panic!("a TCP bridge by default")
        };
        assert!(modem_tcp.is_loopback(), "the default bind is loopback");
        assert_eq!(modem_tcp.bind.port(), DEFAULT_BRIDGE_PORT);
    }

    #[test]
    fn round_trips() {
        let profile = Profile::from_toml(HAND_WRITTEN).unwrap();
        let text = profile.to_toml().unwrap();
        assert!(text.contains("version = 1"), "{text}");
        assert_eq!(Profile::from_toml(&text).unwrap(), profile);
        assert_eq!(
            Profile::from_toml(&Profile::default().to_toml().unwrap()).unwrap(),
            Profile::default()
        );
    }

    #[test]
    fn unknown_fields_are_refused_by_name() {
        let text = "version = 1\n[[bridges]]\nname = \"x\"\nserial = { path = \"/dev/x\", baudrate = 9600 }\n";
        let error = Profile::from_toml(text).unwrap_err();
        assert!(
            matches!(&error, ProfileError::Format(m) if m.contains("baudrate")),
            "{error}"
        );
        let error = Profile::from_toml("version = 1\ncolour = \"red\"\n").unwrap_err();
        assert!(error.to_string().contains("colour"), "{error}");
    }

    #[test]
    fn versions_are_checked_first() {
        assert_eq!(
            Profile::from_toml("bridges = []"),
            Err(ProfileError::MissingVersion)
        );
        assert_eq!(
            Profile::from_toml("version = 3\nnew_thing = true"),
            Err(ProfileError::Newer(3))
        );
        assert!(
            Profile::from_toml("version = 3")
                .unwrap_err()
                .to_string()
                .contains("newer CommDeck")
        );
        assert_eq!(
            Profile::from_toml("version = 0"),
            Err(ProfileError::Unsupported(0))
        );
        assert!(matches!(
            Profile::from_toml("version = \"1\""),
            Err(ProfileError::Format(_))
        ));
        assert!(matches!(
            Profile::from_toml("version = "),
            Err(ProfileError::Format(_))
        ));
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let text = "version = 1\n[[bridges]]\nname = \"b\"\nserial = { path = \"/dev/x\", data_bits = 9 }\n";
        let error = Profile::from_toml(text).unwrap_err();
        assert_eq!(
            error.to_string(),
            "bridge \"b\": data_bits must be 5, 6, 7 or 8"
        );
        let text = "version = 1\n[[bridges]]\nname = \"b\"\nserial = { path = \"/dev/x\", baud_rate = 0 }\n";
        assert!(matches!(
            Profile::from_toml(text),
            Err(ProfileError::Invalid { .. })
        ));
    }

    #[test]
    fn saves_and_loads_files() {
        let path =
            std::env::temp_dir().join(format!("commdeck-profile-{}.toml", std::process::id()));
        let profile = Profile::new(vec![BridgeProfile::tcp(
            "one",
            SerialSettings::new("/dev/ttyUSB1"),
            TcpSettings::default(),
        )]);
        profile.save(&path).unwrap();
        assert_eq!(Profile::load(&path).unwrap(), profile);
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(Profile::load(&path), Err(ProfileError::Io { .. })));
    }

    const WITH_MQTT: &str = r#"
version = 2

[[bridges]]
name = "Weather station"
serial = { path = "/dev/ttyUSB0", baud_rate = 9600 }
mqtt = { host = "broker.lan", subscribe = "station/cmd", publish = "station/data", qos = 1 }
"#;

    #[test]
    fn mqtt_bridges_load_with_defaults_and_need_version_2() {
        let profile = Profile::from_toml(WITH_MQTT).unwrap();
        assert_eq!(profile.version, 2);
        let [station] = profile.bridges.as_slice() else {
            panic!("one bridge")
        };
        let BridgeLink::Mqtt(mqtt) = station.link() else {
            panic!("an MQTT bridge")
        };
        assert_eq!(
            (mqtt.host.as_str(), mqtt.port, mqtt.qos),
            ("broker.lan", 1883, 1)
        );
        assert_eq!(
            (mqtt.subscribe.as_str(), mqtt.publish.as_str()),
            ("station/cmd", "station/data")
        );
        assert!(mqtt.split_lines);
        assert_eq!(
            Profile::from_toml(&profile.to_toml().unwrap()).unwrap(),
            profile
        );

        let error =
            Profile::from_toml(&WITH_MQTT.replace("version = 2", "version = 1")).unwrap_err();
        assert!(error.to_string().contains("need `version = 2`"), "{error}");
    }

    #[test]
    fn profiles_are_written_with_the_lowest_version_that_holds_them() {
        let tcp_only = Profile {
            version: PROFILE_VERSION,
            bridges: vec![BridgeProfile::tcp(
                "t",
                SerialSettings::new("/dev/a"),
                TcpSettings::default(),
            )],
        };
        assert!(tcp_only.to_toml().unwrap().contains("version = 1"));
        let mut settings = MqttSettings::new("localhost");
        settings.publish = "out".to_owned();
        let with_mqtt = Profile::new(vec![BridgeProfile::mqtt(
            "m",
            SerialSettings::new("/dev/b"),
            settings,
        )]);
        assert_eq!(with_mqtt.version, 2);
        assert!(with_mqtt.to_toml().unwrap().contains("version = 2"));
    }

    #[test]
    fn mqtt_settings_are_checked() {
        let bridge = |mqtt: &str| {
            format!(
                "version = 2\n[[bridges]]\nname = \"b\"\nserial = {{ path = \"/dev/x\" }}\nmqtt = {mqtt}\n"
            )
        };
        for (mqtt, message) in [
            ("{ host = \"\", publish = \"t\" }", "the MQTT host is empty"),
            ("{ host = \"h\" }", "give a topic"),
            ("{ host = \"h\", publish = \"a/#\" }", "cannot hold"),
            ("{ host = \"h\", publish = \"t\", qos = 3 }", "qos must be"),
            (
                "{ host = \"h\", publish = \"t\", port = 0 }",
                "port must be",
            ),
        ] {
            let error = Profile::from_toml(&bridge(mqtt)).unwrap_err();
            assert!(error.to_string().contains(message), "{mqtt}: {error}");
        }
        let both = bridge("{ host = \"h\", publish = \"t\" }\ntcp = { bind = \"127.0.0.1:1\" }");
        assert!(
            Profile::from_toml(&both)
                .unwrap_err()
                .to_string()
                .contains("not both")
        );
    }
}
