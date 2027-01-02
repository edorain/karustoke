//! Server configuration and endpoint validation.

use std::{
    env, fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
};

use axum::http::Uri;
use karaoke_core::Volume;
use karaoke_player::{MpvOptions, MpvOutput};
use thiserror::Error;

#[derive(Clone, Debug)]
pub(crate) struct Endpoint {
    pub(crate) bind: SocketAddr,
    pub(crate) origin: String,
    pub(crate) authority: String,
    /// The one non-loopback address trusted as this machine on the host
    /// listener: the gateway of the Docker network that carries the published
    /// local port into the container. Docker relays a connection to that port
    /// from this address, while a connection routed to the container from the
    /// LAN keeps its own address and is refused.
    pub(crate) gateway: Option<IpAddr>,
}

impl Endpoint {
    /// Whether a connection from `peer` comes from this machine.
    pub(crate) fn local_peer(&self, peer: IpAddr) -> bool {
        let peer = peer.to_canonical();
        peer.is_loopback() || self.gateway == Some(peer)
    }
}

#[derive(Debug)]
pub(crate) struct Config {
    pub(crate) guest: Endpoint,
    pub(crate) host: Endpoint,
    pub(crate) debug_state: bool,
    pub(crate) startup_qr: bool,
    pub(crate) library_root: Option<String>,
    pub(crate) mpv: MpvOptions,
    pub(crate) volume: Volume,
    pub(crate) separator: Option<SeparatorConfig>,
    pub(crate) yt_dlp: Option<String>,
    pub(crate) ollama: Option<OllamaConfig>,
    /// Whether songs show singer streaks on the TV and phones.
    pub(crate) streaks: bool,
    /// The PIN the LAN Host page asks for, when the host set one.
    pub(crate) host_pin: Option<crate::host_pin::HostPin>,
    /// Where the host's wording file is, when it is not in the song library.
    pub(crate) wording_file: Option<String>,
    pub(crate) settings: crate::settings::Settings,
}

/// An Ollama server that splits titles the rules cannot, when the host set one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct OllamaConfig {
    /// Its address, such as `http://omanja:11434`, without a trailing slash.
    pub(crate) url: String,
    /// The model to ask, `qwen3:8b` unless the host named another.
    pub(crate) model: String,
}

/// The model asked when the host names none.
const OLLAMA_MODEL: &str = "qwen3:8b";

#[derive(Debug)]
pub(crate) struct SeparatorConfig {
    pub(crate) executable: PathBuf,
    pub(crate) persistent: Option<(PathBuf, String)>,
    pub(crate) budget: u64,
}

#[derive(Debug, Error)]
pub(crate) enum ConfigError {
    #[error("cannot read configuration {path}")]
    Read { path: PathBuf, source: io::Error },
    #[error("malformed or unknown configuration entry on line {0}")]
    Entry(usize),
    #[error("{0} must be valid UTF-8")]
    Encoding(&'static str),
    #[error("{0} must be a socket address")]
    Address(&'static str),
    #[error("{0} must be a canonical HTTP origin with no path")]
    Origin(&'static str),
    #[error(
        "the host endpoint must use a loopback origin and bind to loopback, or set KARAOKE_HOST_GATEWAY for a published port"
    )]
    HostAuthority,
    #[error("KARAOKE_HOST_GATEWAY must be a single unicast IP address such as 10.187.87.1")]
    HostGateway,
    #[error("an explicit origin is required for a wildcard listen address")]
    WildcardOrigin,
    #[error("KARAOKE_DEBUG_STATE must be true or false")]
    DebugFlag,
    #[error("KARAOKE_STARTUP_QR must be true or false")]
    StartupQr,
    #[error("KARAOKE_STREAK_ENABLED must be true or false")]
    Streaks,
    #[error("KARAOKE_HOST_PIN must be 4 to 12 digits, or empty for no PIN")]
    HostPin,
    #[error("KARAOKE_LIBRARY_ROOT must be a nonempty path")]
    LibraryRoot,
    #[error("KARAOKE_MPV_BIN must be a nonempty executable name or path")]
    MpvExecutable,
    #[error("KARAOKE_MPV_HEADLESS must be true or false")]
    MpvHeadless,
    #[error("KARAOKE_MPV_SCREEN must be a nonempty display name")]
    MpvScreen,
    #[error("KARAOKE_YT_DLP_BIN must be a nonempty executable name or path")]
    DownloadExecutable,
    #[error("KARAOKE_SEPARATOR_BIN must be an absolute executable path")]
    SeparatorExecutable,
    #[error(
        "a persistent separator cache requires an absolute KARAOKE_SEPARATOR_CACHE_DIR and a KARAOKE_SEPARATOR_CACHE_KEY of 1–64 letters, digits or underscores"
    )]
    SeparatorCache,
    #[error("KARAOKE_SEPARATOR_CACHE_BYTES must be a positive whole number of bytes")]
    SeparatorBudget,
    #[error("KARAOKE_VOLUME must be a whole percentage from zero to 100")]
    Volume,
    #[error(
        "KARAOKE_OLLAMA_URL must be an http:// or https:// address such as http://omanja:11434"
    )]
    OllamaUrl,
    #[error("KARAOKE_OLLAMA_MODEL must be a model name such as qwen3:8b")]
    OllamaModel,
    #[error("{key} must be a whole number from {min} to {max} in steps of {step}")]
    Setting {
        key: &'static str,
        min: u32,
        max: u32,
        step: u32,
    },
    #[error(
        "KARAOKE_DOWNLOAD_PAUSE_MIN_SECS must not be more than KARAOKE_DOWNLOAD_PAUSE_MAX_SECS"
    )]
    DownloadPauses,
}

#[derive(Default)]
struct Raw {
    guest_bind: Option<String>,
    host_bind: Option<String>,
    guest_origin: Option<String>,
    host_origin: Option<String>,
    host_gateway: Option<String>,
    debug_state: Option<String>,
    startup_qr: Option<String>,
    streaks: Option<String>,
    host_pin: Option<String>,
    library_root: Option<String>,
    mpv_executable: Option<String>,
    mpv_headless: Option<String>,
    mpv_screen: Option<String>,
    volume: Option<String>,
    yt_dlp: Option<String>,
    separator: Option<String>,
    separator_cache_dir: Option<String>,
    separator_cache_key: Option<String>,
    separator_cache_bytes: Option<String>,
    ollama_url: Option<String>,
    ollama_model: Option<String>,
    wording_file: Option<String>,
    settings: crate::settings::RawSettings,
}

impl Config {
    pub(crate) fn load() -> Result<Self, ConfigError> {
        let mut raw = if let Some(path) = env::var_os("KARAOKE_CONFIG") {
            let path = PathBuf::from(path);
            let text =
                fs::read_to_string(&path).map_err(|source| ConfigError::Read { path, source })?;
            Raw::parse(&text)?
        } else {
            Raw::default()
        };
        raw.apply_environment()?;
        raw.validate()
    }
}

impl Raw {
    fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut raw = Self::default();
        for (offset, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let number = offset.saturating_add(1);
            let (key, value) = line.split_once('=').ok_or(ConfigError::Entry(number))?;
            let slot = raw.slot(key.trim()).ok_or(ConfigError::Entry(number))?;
            if slot.is_some() {
                return Err(ConfigError::Entry(number));
            }
            *slot = Some(value.trim().to_owned());
        }
        Ok(raw)
    }

    fn slot(&mut self, key: &str) -> Option<&mut Option<String>> {
        match key {
            "KARAOKE_GUEST_BIND" => Some(&mut self.guest_bind),
            "KARAOKE_HOST_BIND" => Some(&mut self.host_bind),
            "KARAOKE_GUEST_ORIGIN" => Some(&mut self.guest_origin),
            "KARAOKE_HOST_ORIGIN" => Some(&mut self.host_origin),
            "KARAOKE_HOST_GATEWAY" => Some(&mut self.host_gateway),
            "KARAOKE_DEBUG_STATE" => Some(&mut self.debug_state),
            "KARAOKE_STARTUP_QR" => Some(&mut self.startup_qr),
            "KARAOKE_STREAK_ENABLED" => Some(&mut self.streaks),
            "KARAOKE_HOST_PIN" => Some(&mut self.host_pin),
            "KARAOKE_LIBRARY_ROOT" => Some(&mut self.library_root),
            "KARAOKE_MPV_BIN" => Some(&mut self.mpv_executable),
            "KARAOKE_MPV_HEADLESS" => Some(&mut self.mpv_headless),
            "KARAOKE_MPV_SCREEN" => Some(&mut self.mpv_screen),
            "KARAOKE_SEPARATOR_BIN" => Some(&mut self.separator),
            "KARAOKE_SEPARATOR_CACHE_DIR" => Some(&mut self.separator_cache_dir),
            "KARAOKE_SEPARATOR_CACHE_KEY" => Some(&mut self.separator_cache_key),
            "KARAOKE_SEPARATOR_CACHE_BYTES" => Some(&mut self.separator_cache_bytes),
            "KARAOKE_YT_DLP_BIN" => Some(&mut self.yt_dlp),
            "KARAOKE_VOLUME" => Some(&mut self.volume),
            "KARAOKE_OLLAMA_URL" => Some(&mut self.ollama_url),
            "KARAOKE_OLLAMA_MODEL" => Some(&mut self.ollama_model),
            "KARAOKE_WORDING_FILE" => Some(&mut self.wording_file),
            _ => self.settings.slot(key),
        }
    }

    fn apply_environment(&mut self) -> Result<(), ConfigError> {
        for key in [
            "KARAOKE_GUEST_BIND",
            "KARAOKE_HOST_BIND",
            "KARAOKE_GUEST_ORIGIN",
            "KARAOKE_HOST_ORIGIN",
            "KARAOKE_HOST_GATEWAY",
            "KARAOKE_DEBUG_STATE",
            "KARAOKE_STARTUP_QR",
            "KARAOKE_STREAK_ENABLED",
            "KARAOKE_HOST_PIN",
            "KARAOKE_LIBRARY_ROOT",
            "KARAOKE_MPV_BIN",
            "KARAOKE_MPV_HEADLESS",
            "KARAOKE_MPV_SCREEN",
            "KARAOKE_VOLUME",
            "KARAOKE_YT_DLP_BIN",
            "KARAOKE_SEPARATOR_BIN",
            "KARAOKE_SEPARATOR_CACHE_DIR",
            "KARAOKE_SEPARATOR_CACHE_KEY",
            "KARAOKE_SEPARATOR_CACHE_BYTES",
            "KARAOKE_OLLAMA_URL",
            "KARAOKE_OLLAMA_MODEL",
            "KARAOKE_WORDING_FILE",
        ]
        .into_iter()
        .chain(crate::settings::KNOBS.iter().map(|knob| knob.key))
        {
            if let (Some(value), Some(slot)) = (env::var_os(key), self.slot(key)) {
                *slot = Some(
                    value
                        .into_string()
                        .map_err(|_value| ConfigError::Encoding(key))?,
                );
            }
        }
        Ok(())
    }

    fn validate(self) -> Result<Config, ConfigError> {
        let guest = endpoint(
            self.guest_bind,
            self.guest_origin,
            8787,
            "guest address",
            "guest origin",
        )?;
        let host = host_endpoint(self.host_bind, self.host_origin, self.host_gateway)?;
        let debug_state = match self.debug_state.as_deref() {
            None | Some("false") => false,
            Some("true") => cfg!(debug_assertions),
            Some(_) => return Err(ConfigError::DebugFlag),
        };
        let startup_qr = startup_qr(self.startup_qr.as_deref())?;
        let streaks = streaks(self.streaks.as_deref())?;
        let host_pin = host_pin(self.host_pin.as_deref())?;
        if self.library_root.as_ref().is_some_and(String::is_empty) {
            return Err(ConfigError::LibraryRoot);
        }
        let volume = match self.volume.filter(|value| !value.is_empty()) {
            Some(value) => value
                .parse()
                .ok()
                .and_then(Volume::new)
                .ok_or(ConfigError::Volume)?,
            None => Volume::MAX,
        };
        if self.yt_dlp.as_ref().is_some_and(String::is_empty) {
            return Err(ConfigError::DownloadExecutable);
        }
        let separator = separator_config(
            self.separator,
            self.separator_cache_dir,
            self.separator_cache_key,
            self.separator_cache_bytes,
        )?;
        Ok(Config {
            guest,
            host,
            debug_state,
            startup_qr,
            streaks,
            host_pin,
            library_root: self.library_root,
            yt_dlp: self.yt_dlp,
            ollama: ollama_config(self.ollama_url, self.ollama_model)?,
            separator,
            mpv: mpv_options(
                self.mpv_executable,
                self.mpv_headless.as_deref(),
                self.mpv_screen,
            )?,
            volume,
            wording_file: self.wording_file.filter(|path| !path.trim().is_empty()),
            settings: self.settings.validate()?,
        })
    }
}

/// Streaks show unless the server switches them off.
fn streaks(value: Option<&str>) -> Result<bool, ConfigError> {
    match value {
        None | Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(_) => Err(ConfigError::Streaks),
    }
}

/// No PIN, or an empty one, leaves Host controls open to every admitted participant.
fn host_pin(value: Option<&str>) -> Result<Option<crate::host_pin::HostPin>, ConfigError> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => crate::host_pin::HostPin::parse(text)
            .map(Some)
            .ok_or(ConfigError::HostPin),
    }
}

fn startup_qr(value: Option<&str>) -> Result<bool, ConfigError> {
    match value {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(ConfigError::StartupQr),
    }
}

/// No address, or an empty one, leaves the local title parser off.
fn ollama_config(
    url: Option<String>,
    model: Option<String>,
) -> Result<Option<OllamaConfig>, ConfigError> {
    let Some(url) = url.filter(|url| !url.is_empty()) else {
        return Ok(None);
    };
    let url = url.trim_end_matches('/').to_owned();
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .ok_or(ConfigError::OllamaUrl)?;
    if rest.is_empty()
        || url.len() > 200
        || url
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        || url.parse::<Uri>().is_err()
    {
        return Err(ConfigError::OllamaUrl);
    }
    let model = model
        .filter(|model| !model.is_empty())
        .unwrap_or_else(|| OLLAMA_MODEL.to_owned());
    if model.len() > 100
        || !model.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | ':' | '/' | '-')
        })
    {
        return Err(ConfigError::OllamaModel);
    }
    Ok(Some(OllamaConfig { url, model }))
}

fn separator_config(
    executable: Option<String>,
    directory: Option<String>,
    key: Option<String>,
    bytes: Option<String>,
) -> Result<Option<SeparatorConfig>, ConfigError> {
    let Some(executable) = executable.map(PathBuf::from) else {
        return Ok(None);
    };
    if !executable.is_absolute() {
        return Err(ConfigError::SeparatorExecutable);
    }
    let persistent = match (directory.map(PathBuf::from), key) {
        (None, None) => None,
        (Some(path), Some(key))
            if path.is_absolute()
                && (1..=64).contains(&key.len())
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') =>
        {
            Some((path, key))
        }
        _ => return Err(ConfigError::SeparatorCache),
    };
    let budget = bytes.map_or(Ok(2_u64 << 30_u32), |bytes| {
        bytes
            .parse()
            .ok()
            .filter(|&size| size > 0)
            .ok_or(ConfigError::SeparatorBudget)
    })?;
    Ok(Some(SeparatorConfig {
        executable,
        persistent,
        budget,
    }))
}

/// The host listener's endpoint, with the gateway it trusts when one is named.
fn host_endpoint(
    bind: Option<String>,
    origin: Option<String>,
    gateway: Option<String>,
) -> Result<Endpoint, ConfigError> {
    let mut host = endpoint(bind, origin, 8788, "host address", "host origin")?;
    host.gateway = host_gateway(gateway)?;
    validate_host(&host)?;
    Ok(host)
}

fn validate_host(host: &Endpoint) -> Result<(), ConfigError> {
    let origin: Uri = host
        .origin
        .parse()
        .map_err(|_error| ConfigError::HostAuthority)?;
    let loopback_origin = origin.host().is_some_and(|name| {
        name == "localhost"
            || name
                .trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    });
    // A published port reaches the container on a non-loopback address, so
    // the bind address may widen only when the trusted gateway is named.
    if !(host.bind.ip().is_loopback() || host.gateway.is_some()) || !loopback_origin {
        return Err(ConfigError::HostAuthority);
    }
    Ok(())
}

/// Reads the Docker network gateway that the host listener trusts, if set.
fn host_gateway(value: Option<String>) -> Result<Option<IpAddr>, ConfigError> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let address = value
        .parse::<IpAddr>()
        .map_err(|_error| ConfigError::HostGateway)?
        .to_canonical();
    if address.is_unspecified() || address.is_multicast() || address.is_loopback() {
        return Err(ConfigError::HostGateway);
    }
    if let IpAddr::V4(v4) = address
        && v4.is_broadcast()
    {
        return Err(ConfigError::HostGateway);
    }
    Ok(Some(address))
}

fn mpv_options(
    executable: Option<String>,
    headless: Option<&str>,
    screen: Option<String>,
) -> Result<MpvOptions, ConfigError> {
    let executable = match executable {
        Some(value) if value.is_empty() => return Err(ConfigError::MpvExecutable),
        Some(value) => PathBuf::from(value),
        None => PathBuf::from("mpv"),
    };
    let output = match headless {
        None | Some("false") => MpvOutput::Fullscreen,
        Some("true") => MpvOutput::Headless,
        Some(_) => return Err(ConfigError::MpvHeadless),
    };
    if screen.as_ref().is_some_and(String::is_empty) {
        return Err(ConfigError::MpvScreen);
    }
    Ok(MpvOptions {
        executable,
        output,
        fullscreen_screen: screen,
    })
}

fn endpoint(
    bind: Option<String>,
    origin: Option<String>,
    port: u16,
    bind_label: &'static str,
    origin_label: &'static str,
) -> Result<Endpoint, ConfigError> {
    let bind = bind.map_or_else(
        || Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, port))),
        |value| {
            value
                .parse()
                .map_err(|_error| ConfigError::Address(bind_label))
        },
    )?;
    let origin = match origin {
        Some(origin) => origin,
        None if bind.ip().is_unspecified() => return Err(ConfigError::WildcardOrigin),
        None => format!("http://{bind}"),
    };
    let uri: Uri = origin
        .parse()
        .map_err(|_error| ConfigError::Origin(origin_label))?;
    let authority = uri.authority().ok_or(ConfigError::Origin(origin_label))?;
    if uri.scheme_str() != Some("http")
        || authority.as_str().contains('@')
        || origin != format!("http://{authority}")
    {
        return Err(ConfigError::Origin(origin_label));
    }
    Ok(Endpoint {
        bind,
        origin,
        authority: authority.as_str().to_owned(),
        gateway: None,
    })
}

#[cfg(test)]
mod tests {
    use super::{ConfigError, Raw};

    #[test]
    fn streaks_are_on_unless_switched_off() {
        let validated = |text: &str| Raw::parse(text).expect("entry").validate();
        assert!(Raw::default().validate().expect("defaults").streaks);
        assert!(
            validated("KARAOKE_STREAK_ENABLED=true")
                .expect("on")
                .streaks
        );
        assert!(
            !validated("KARAOKE_STREAK_ENABLED=false")
                .expect("off")
                .streaks
        );
        assert!(matches!(
            validated("KARAOKE_STREAK_ENABLED=no"),
            Err(ConfigError::Streaks)
        ));
    }

    #[test]
    fn host_controls_need_no_pin_until_the_host_sets_one() {
        let validated = |text: &str| Raw::parse(text).expect("entry").validate();
        assert!(
            Raw::default()
                .validate()
                .expect("defaults")
                .host_pin
                .is_none()
        );
        assert!(
            validated("KARAOKE_HOST_PIN=")
                .expect("empty")
                .host_pin
                .is_none(),
            "Compose passes an unset PIN through as empty"
        );
        let pin = validated("KARAOKE_HOST_PIN=2580")
            .expect("a PIN")
            .host_pin
            .expect("the PIN is on");
        assert!(pin.matches("2580"));
        for invalid in ["123", "12ab", "1234567890123", "12 34"] {
            assert!(
                matches!(
                    validated(&format!("KARAOKE_HOST_PIN={invalid}")),
                    Err(ConfigError::HostPin)
                ),
                "{invalid} is refused at startup"
            );
        }
    }

    #[test]
    fn startup_qr_is_opt_in_and_rejects_invalid_values() {
        assert!(
            !Raw::default()
                .validate()
                .expect("default config")
                .startup_qr
        );
        let enabled = Raw::parse("KARAOKE_STARTUP_QR=true").expect("startup QR entry");
        assert!(
            enabled
                .validate()
                .expect("valid startup QR flag")
                .startup_qr
        );
        let invalid = Raw::parse("KARAOKE_STARTUP_QR=yes").expect("startup QR entry");
        assert!(matches!(invalid.validate(), Err(ConfigError::StartupQr)));
    }

    #[test]
    fn mpv_config_applies_screen_volume_and_headless_mode() {
        let raw =
            Raw::parse("KARAOKE_MPV_SCREEN=HDMI-A-1\nKARAOKE_VOLUME=42\nKARAOKE_MPV_HEADLESS=true")
                .expect("valid config entries");
        let config = raw.validate().expect("valid player settings");
        assert_eq!(
            config.volume.get(),
            42,
            "startup volume comes from configuration"
        );
        assert_eq!(
            config.mpv.fullscreen_screen.as_deref(),
            Some("HDMI-A-1"),
            "screen spelling is preserved"
        );
        assert_eq!(
            config.mpv.output,
            karaoke_player::MpvOutput::Headless,
            "headless mode selects null outputs"
        );
        let invalid = Raw::parse("KARAOKE_VOLUME=101").expect("valid entry syntax");
        assert!(
            matches!(invalid.validate(), Err(ConfigError::Volume)),
            "out-of-range startup volume is rejected"
        );
    }

    #[test]
    fn host_configuration_requires_loopback_and_guest_wildcard_requires_origin() {
        let host =
            Raw::parse("KARAOKE_HOST_BIND=0.0.0.0:8788\nKARAOKE_HOST_ORIGIN=http://127.0.0.1:8788")
                .expect("valid entries");
        assert!(
            matches!(host.validate(), Err(ConfigError::HostAuthority)),
            "host cannot bind publicly"
        );
        let guest = Raw::parse("KARAOKE_GUEST_BIND=0.0.0.0:8787").expect("valid entry");
        assert!(
            matches!(guest.validate(), Err(ConfigError::WildcardOrigin)),
            "wildcard binding needs a browser origin"
        );
        assert!(
            Raw::default().validate().is_ok(),
            "loopback defaults are usable"
        );
    }

    #[test]
    fn a_named_gateway_lets_the_host_listener_take_a_published_port() {
        let config = |text: &str| Raw::parse(text).expect("valid entries").validate();
        let published = config(
            "KARAOKE_HOST_BIND=0.0.0.0:8788\nKARAOKE_HOST_ORIGIN=http://127.0.0.1:8788\nKARAOKE_HOST_GATEWAY=10.187.87.1",
        )
        .expect("a published local port");
        assert_eq!(
            published.host.gateway,
            Some("10.187.87.1".parse().expect("valid address"))
        );
        assert_eq!(
            published.guest.gateway, None,
            "the guest listener trusts no address"
        );
        assert!(
            matches!(
                config(
                    "KARAOKE_HOST_BIND=0.0.0.0:8788\nKARAOKE_HOST_ORIGIN=http://192.168.1.20:8788\nKARAOKE_HOST_GATEWAY=10.187.87.1",
                ),
                Err(ConfigError::HostAuthority)
            ),
            "the host origin stays on loopback"
        );
        assert_eq!(
            config("KARAOKE_HOST_GATEWAY=").expect("empty").host.gateway,
            None,
            "empty is unset"
        );
        for value in [
            "omanja",
            "0.0.0.0",
            "127.0.0.1",
            "255.255.255.255",
            "224.0.0.1",
            "10.0.0.0/8",
        ] {
            assert!(
                matches!(
                    config(&format!("KARAOKE_HOST_GATEWAY={value}")),
                    Err(ConfigError::HostGateway)
                ),
                "{value} is not a gateway"
            );
        }
    }

    #[test]
    fn the_local_title_parser_is_off_until_the_host_names_an_ollama_address() {
        let config = |text: &str| Raw::parse(text).expect("valid entries").validate();
        assert_eq!(Raw::default().validate().expect("defaults").ollama, None);
        assert_eq!(
            config("KARAOKE_OLLAMA_URL=").expect("empty").ollama,
            None,
            "empty is off"
        );
        let on = config("KARAOKE_OLLAMA_URL=http://omanja:11434/").expect("an address");
        assert_eq!(
            on.ollama,
            Some(super::OllamaConfig {
                url: "http://omanja:11434".to_owned(),
                model: "qwen3:8b".to_owned(),
            })
        );
        let named = config("KARAOKE_OLLAMA_URL=https://ai.lan\nKARAOKE_OLLAMA_MODEL=llama3.2:3b")
            .expect("a model");
        assert_eq!(
            named.ollama.map(|ollama| ollama.model).as_deref(),
            Some("llama3.2:3b")
        );
        assert!(matches!(
            config("KARAOKE_OLLAMA_URL=omanja:11434"),
            Err(ConfigError::OllamaUrl)
        ));
        assert!(matches!(
            config("KARAOKE_OLLAMA_URL=file:///etc"),
            Err(ConfigError::OllamaUrl)
        ));
        assert!(matches!(
            config("KARAOKE_OLLAMA_URL=http://a\nKARAOKE_OLLAMA_MODEL=a b"),
            Err(ConfigError::OllamaModel)
        ));
    }
}
