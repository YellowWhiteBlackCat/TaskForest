//! Default-off loopback exporter configuration and pure scrape admission model.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use super::schema::{
    DEFAULT_EXPORTER_MAX_CONCURRENT_SCRAPES, DEFAULT_EXPORTER_PORT,
    MAX_EXPORTER_BEARER_TOKEN_CHARS, MAX_EXPORTER_CONCURRENT_SCRAPES,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExporterConsent {
    #[default]
    NotGranted,
    ExplicitLoopbackReadOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExporterConfigError {
    ConsentRequired,
    NonLoopbackBind,
    InvalidBindAddress,
    InvalidBearerToken,
    InvalidMaxConcurrentScrapes,
}

impl fmt::Display for ExporterConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ConsentRequired => "exporter requires explicit consent before enabling",
            Self::NonLoopbackBind => "exporter bind address must be loopback",
            Self::InvalidBindAddress => "exporter bind address must be an IP socket address",
            Self::InvalidBearerToken => "exporter bearer token is invalid",
            Self::InvalidMaxConcurrentScrapes => {
                "exporter scrape concurrency limit is out of range"
            }
        })
    }
}

impl std::error::Error for ExporterConfigError {}

#[derive(Clone, PartialEq, Eq)]
pub struct ExporterBearerToken(String);

impl fmt::Debug for ExporterBearerToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ExporterBearerToken(<redacted>)")
    }
}

impl ExporterBearerToken {
    pub fn new(token: impl Into<String>) -> Result<Self, ExporterConfigError> {
        let token = token.into();
        let invalid = token.is_empty()
            || token.chars().count() > MAX_EXPORTER_BEARER_TOKEN_CHARS
            || token
                .chars()
                .any(|character| character.is_control() || character.is_whitespace());
        if invalid {
            return Err(ExporterConfigError::InvalidBearerToken);
        }
        Ok(Self(token))
    }

    #[must_use]
    pub fn authorizes(&self, presented: Option<&str>) -> bool {
        presented.is_some_and(|candidate| candidate == self.0.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExporterConfig {
    enabled: bool,
    consent: ExporterConsent,
    bind_address: SocketAddr,
    bearer_token: Option<ExporterBearerToken>,
    max_concurrent_scrapes: usize,
}

impl Default for ExporterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            consent: ExporterConsent::NotGranted,
            bind_address: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_EXPORTER_PORT),
            bearer_token: None,
            max_concurrent_scrapes: DEFAULT_EXPORTER_MAX_CONCURRENT_SCRAPES,
        }
    }
}

impl ExporterConfig {
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    #[must_use]
    pub const fn consent(&self) -> ExporterConsent {
        self.consent
    }

    #[must_use]
    pub const fn bind_address(&self) -> SocketAddr {
        self.bind_address
    }

    #[must_use]
    pub const fn has_bearer_token(&self) -> bool {
        self.bearer_token.is_some()
    }

    #[must_use]
    pub const fn max_concurrent_scrapes(&self) -> usize {
        self.max_concurrent_scrapes
    }

    #[must_use]
    pub const fn with_bind(mut self, address: SocketAddr) -> Self {
        self.bind_address = address;
        self
    }

    #[must_use]
    pub const fn with_consent(mut self, consent: ExporterConsent) -> Self {
        self.consent = consent;
        self
    }

    #[must_use]
    pub const fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    #[must_use]
    pub const fn with_max_concurrent_scrapes(mut self, max_concurrent_scrapes: usize) -> Self {
        self.max_concurrent_scrapes = max_concurrent_scrapes;
        self
    }

    pub fn with_bearer_token(
        mut self,
        token: impl Into<String>,
    ) -> Result<Self, ExporterConfigError> {
        self.bearer_token = Some(ExporterBearerToken::new(token)?);
        Ok(self)
    }

    pub fn enable_with_consent(mut self) -> Result<Self, ExporterConfigError> {
        self.enabled = true;
        self.consent = ExporterConsent::ExplicitLoopbackReadOnly;
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> Result<(), ExporterConfigError> {
        if self.enabled && self.consent != ExporterConsent::ExplicitLoopbackReadOnly {
            return Err(ExporterConfigError::ConsentRequired);
        }
        if !self.bind_address.ip().is_loopback() {
            return Err(ExporterConfigError::NonLoopbackBind);
        }
        if self.max_concurrent_scrapes == 0
            || self.max_concurrent_scrapes > MAX_EXPORTER_CONCURRENT_SCRAPES
        {
            return Err(ExporterConfigError::InvalidMaxConcurrentScrapes);
        }
        if let Some(token) = &self.bearer_token
            && ExporterBearerToken::new_existing(token).is_err()
        {
            return Err(ExporterConfigError::InvalidBearerToken);
        }
        Ok(())
    }
}

impl ExporterBearerToken {
    fn new_existing(token: &Self) -> Result<(), ExporterConfigError> {
        let invalid = token.0.is_empty()
            || token.0.chars().count() > MAX_EXPORTER_BEARER_TOKEN_CHARS
            || token
                .0
                .chars()
                .any(|character| character.is_control() || character.is_whitespace());
        if invalid {
            Err(ExporterConfigError::InvalidBearerToken)
        } else {
            Ok(())
        }
    }
}

pub fn validate_exporter_bind_address(address: SocketAddr) -> Result<(), ExporterConfigError> {
    if address.ip().is_loopback() {
        Ok(())
    } else {
        Err(ExporterConfigError::NonLoopbackBind)
    }
}

pub fn parse_exporter_bind_address(input: &str) -> Result<SocketAddr, ExporterConfigError> {
    let address = input
        .parse::<SocketAddr>()
        .map_err(|_| ExporterConfigError::InvalidBindAddress)?;
    validate_exporter_bind_address(address)?;
    Ok(address)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExporterReadiness {
    Disabled,
    Ready,
    Invalid(ExporterConfigError),
}

#[must_use]
pub fn exporter_readiness(config: &ExporterConfig) -> ExporterReadiness {
    if !config.is_enabled() {
        return ExporterReadiness::Disabled;
    }
    match config.validate() {
        Ok(()) => ExporterReadiness::Ready,
        Err(error) => ExporterReadiness::Invalid(error),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExporterScrapeDecision {
    Serve,
    Disabled,
    NotReady(ExporterConfigError),
    Unauthorized,
    Busy { in_flight: usize, limit: usize },
}

/// Pure scrape admission decision: disabled, invalid config, bearer-token
/// authorization and concurrency budget are resolved without touching I/O.
#[must_use]
pub fn decide_scrape(
    config: &ExporterConfig,
    in_flight_scrapes: usize,
    presented_token: Option<&str>,
) -> ExporterScrapeDecision {
    if !config.is_enabled() {
        return ExporterScrapeDecision::Disabled;
    }
    if let Err(error) = config.validate() {
        return ExporterScrapeDecision::NotReady(error);
    }
    if let Some(token) = &config.bearer_token
        && !token.authorizes(presented_token)
    {
        return ExporterScrapeDecision::Unauthorized;
    }
    if in_flight_scrapes >= config.max_concurrent_scrapes {
        return ExporterScrapeDecision::Busy {
            in_flight: in_flight_scrapes,
            limit: config.max_concurrent_scrapes,
        };
    }
    ExporterScrapeDecision::Serve
}
