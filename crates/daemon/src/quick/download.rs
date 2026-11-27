//! Streaming downloads used by GEO and Sandhill's references.

use std::io::{self, Read};
use std::time::Duration;

use anyhow::{Result, ensure};

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .proxy(super::sources::proxy().and_then(|proxy| ureq::Proxy::new(&proxy).ok()))
        .build()
        .new_agent()
}

pub(super) struct Body {
    reader: ureq::BodyReader<'static>,
    pub bytes: u64,
    pub total: Option<u64>,
}

impl Body {
    pub(super) fn open(response: ureq::http::Response<ureq::Body>) -> Result<Self> {
        if !response.status().is_success() {
            return Err(ureq::Error::StatusCode(response.status().as_u16()).into());
        }
        let total = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok()?.parse().ok());
        Ok(Self {
            reader: response.into_body().into_reader(),
            bytes: 0,
            total,
        })
    }

    pub(super) fn complete(&self, message: &str) -> Result<()> {
        ensure!(
            self.total.is_none_or(|total| total == self.bytes),
            "{message}"
        );
        Ok(())
    }
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.reader.read(buffer)?;
        self.bytes += n as u64;
        Ok(n)
    }
}

pub(super) fn retry<T>(
    mut attempt: impl FnMut() -> Result<T>,
    passing: impl Fn(&anyhow::Error) -> bool,
    before_retry: impl FnOnce() -> Result<()>,
) -> Result<T> {
    match attempt() {
        Err(error) if passing(&error) => {
            before_retry()?;
            attempt()
        }
        result => result,
    }
}

pub(super) fn http_busy(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::StatusCode(403 | 429 | 500..=599))
    )
}

pub(super) fn connection_error(error: &anyhow::Error) -> Option<io::ErrorKind> {
    match error.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::Io(err)) => Some(err.kind()),
        _ => error.downcast_ref::<io::Error>().map(io::Error::kind),
    }
}
