//! HTTPS transfers from GitHub: release listings, redirects and downloads,
//! with retries for transient failures.

use std::{
    fs,
    io::{self, Read, Write},
    net::SocketAddr,
    path::Path,
    time::Duration,
};

/// Testing hook: a loopback `http://` origin that stands in for both
/// github.com and api.github.com. Anything other than loopback is refused, so
/// it cannot send downloads to another host or over the network unencrypted.
const SERVER_OVERRIDE: &str = "ROCKUP_RELEASE_SERVER";
/// Retries after the first attempt of a transfer that may succeed later.
const RETRIES: u32 = 3;

/// Where release pages and the releases API live.
pub(crate) struct Endpoints {
    /// Release pages, such as `<releases>/download/<tag>/<asset>`.
    pub(crate) releases: String,
    /// The GitHub releases API listing.
    pub(crate) api: String,
    /// Whether these point at a loopback test server over plain HTTP.
    local: bool,
}

impl Endpoints {
    pub(crate) fn resolve() -> Result<Self, String> {
        let origin = match std::env::var(SERVER_OVERRIDE) {
            Err(std::env::VarError::NotPresent) => {
                return Ok(Self {
                    releases: "https://github.com/Rock-lang-org/Rock/releases".into(),
                    api: "https://api.github.com/repos/Rock-lang-org/Rock/releases".into(),
                    local: false,
                })
            }
            Ok(origin) if is_loopback_origin(&origin) => origin,
            _ => {
                return Err(format!(
                    "{SERVER_OVERRIDE} must be a loopback origin such as http://127.0.0.1:8080"
                ))
            }
        };
        Ok(Self {
            releases: format!("{origin}/Rock-lang-org/Rock/releases"),
            api: format!("{origin}/repos/Rock-lang-org/Rock/releases"),
            local: true,
        })
    }
}

pub(crate) fn is_loopback_origin(origin: &str) -> bool {
    origin
        .strip_prefix("http://")
        .and_then(|address| address.parse::<SocketAddr>().ok())
        .is_some_and(|address| address.ip().is_loopback())
}

/// How long a transfer may take, and whether to retry it.
#[derive(Clone, Copy)]
pub(crate) enum Patience {
    /// Listings fail promptly offline instead of waiting out download timeouts.
    Quick,
    /// Downloads, retried on transient failures.
    Download,
}

fn agent(endpoints: &Endpoints, patience: Patience, max_redirects: u32) -> ureq::Agent {
    let (connect, total) = match patience {
        Patience::Quick => (5, 15),
        Patience::Download => (30, 1800),
    };
    ureq::Agent::config_builder()
        // Forbids HTTP, including on redirects.
        .https_only(!endpoints.local)
        .user_agent(concat!("rockup/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(connect)))
        .timeout_global(Some(Duration::from_secs(total)))
        .max_redirects(max_redirects)
        .build()
        .into()
}

/// A failed attempt; transient ones are retried.
struct Failure {
    message: String,
    transient: bool,
}

impl From<ureq::Error> for Failure {
    fn from(error: ureq::Error) -> Self {
        use ureq::Error;
        // The failures curl's --retry treats as transient.
        let transient = match &error {
            Error::StatusCode(status) => matches!(status, 408 | 429 | 500 | 502 | 503 | 504),
            Error::Timeout(_) | Error::Io(_) | Error::ConnectionFailed | Error::HostNotFound => {
                true
            }
            _ => false,
        };
        Self {
            message: error.to_string(),
            transient,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        // Errors reading the response body, sometimes wrapping a ureq::Error;
        // file errors are reported separately.
        match error.downcast::<ureq::Error>() {
            Ok(error) => error.into(),
            Err(error) => Self {
                message: error.to_string(),
                transient: true,
            },
        }
    }
}

fn attempt<T>(
    url: &str,
    patience: Patience,
    mut run: impl FnMut() -> Result<T, Failure>,
) -> Result<T, String> {
    let retries = match patience {
        Patience::Quick => 0,
        Patience::Download => RETRIES,
    };
    let mut attempt = 0;
    loop {
        match run() {
            Ok(value) => return Ok(value),
            Err(failure) if failure.transient && attempt < retries => {
                std::thread::sleep(Duration::from_secs(1 << attempt));
                attempt += 1;
            }
            Err(failure) => return Err(format!("Failed to fetch {}: {}", url, failure.message)),
        }
    }
}

/// The body at `url`, with optional extra request headers.
pub(crate) fn fetch(
    endpoints: &Endpoints,
    url: &str,
    headers: &[(&str, &str)],
    patience: Patience,
) -> Result<Vec<u8>, String> {
    let agent = agent(endpoints, patience, 10);
    attempt(url, patience, || {
        let mut request = agent.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        Ok(request.call()?.body_mut().read_to_vec()?)
    })
}

/// Where `url` redirects, without following it.
pub(crate) fn redirect_target(endpoints: &Endpoints, url: &str) -> Result<String, String> {
    let agent = agent(endpoints, Patience::Download, 0);
    attempt(url, Patience::Download, || {
        let response = agent.get(url).call()?;
        let location = response
            .headers()
            .get("location")
            .filter(|_| response.status().is_redirection())
            .and_then(|location| location.to_str().ok());
        location.map(str::to_owned).ok_or_else(|| Failure {
            message: format!("expected a redirect, got HTTP {}", response.status()),
            transient: false,
        })
    })
}

/// Saves `url` to `path`, reporting bytes received and the total size when
/// the server announces one. A retry restarts the file from scratch.
pub(crate) fn download(
    endpoints: &Endpoints,
    url: &str,
    path: &Path,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    let agent = agent(endpoints, Patience::Download, 10);
    attempt(url, Patience::Download, || {
        let mut response = agent.get(url).call()?;
        let total = response.body().content_length();
        let mut body = response.body_mut().with_config().limit(u64::MAX).reader();
        let mut file = fs::File::create(path).map_err(|e| Failure {
            message: format!("cannot create {}: {}", path.display(), e),
            transient: false,
        })?;
        let mut buffer = vec![0; 64 * 1024];
        let mut received = 0;
        progress(received, total);
        loop {
            let count = body.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            file.write_all(&buffer[..count]).map_err(|e| Failure {
                message: format!("cannot write {}: {}", path.display(), e),
                transient: false,
            })?;
            received += count as u64;
            progress(received, total);
        }
        if total.is_some_and(|total| total != received) {
            return Err(Failure {
                message: format!("transfer ended after {received} bytes"),
                transient: true,
            });
        }
        Ok(())
    })
}
