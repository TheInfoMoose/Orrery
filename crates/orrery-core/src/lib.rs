pub mod checkpoint;
pub mod cli_stream;
pub mod config;
pub mod docker;
pub mod engine;
pub mod lifecycle;
pub mod llm;
pub mod mcp;
pub mod phase;
pub mod plan;
pub mod security;
pub mod stream_log;
pub mod theme;

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error at {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("TOML parse error in {path}")]
    TomlDe {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("RON parse error in {path}")]
    RonDe {
        path: PathBuf,
        #[source]
        source: Box<ron::error::SpannedError>,
    },
    #[error(transparent)]
    TomlSer(#[from] toml::ser::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("path escapes project: {path}")]
    PathTraversal { path: PathBuf },
    #[error("invalid {field}: {message}")]
    Validation { field: String, message: String },
    #[error("security violation: {message}")]
    Security { message: String },
    #[error("keychain error")]
    Keychain(#[source] keyring_core::Error),
    #[error("plan parse error at line {line}: {message}")]
    PlanParse { line: usize, message: String },
    #[error("invalid agent report: {message}")]
    Report { message: String },
    #[error("docker error")]
    Docker(#[source] bollard::errors::Error),
    #[error("MCP error on {server_id}")]
    Mcp {
        server_id: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("agent {agent_id} failed: {message}")]
    Agent { agent_id: String, message: String },
    #[error("HTTP error")]
    Http(#[source] reqwest::Error),
    #[error("plan step {step_number}: {message}")]
    Engine { step_number: usize, message: String },
    #[error("interrupted")]
    Interrupted,
}

pub type Result<T> = std::result::Result<T, Error>;

/// The error and its whole `source()` chain, joined with `": "`.
pub fn render_error(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut current = std::error::Error::source(err);
    while let Some(source) = current {
        out.push_str(&format!(": {source}"));
        current = source.source();
    }
    out
}

/// Returns `true` for loopback hosts (`localhost`, `*.localhost`, `127.0.0.0/8`, `::1`, `[::1]`).
pub(crate) fn is_loopback_host(host: &str) -> bool {
    let unbracketed = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(ip) = unbracketed.parse::<std::net::IpAddr>() {
        return ip.is_loopback();
    }

    let normalized = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    normalized == "localhost"
        || normalized
            .strip_suffix(".localhost")
            .is_some_and(|prefix| !prefix.is_empty())
}

/// Returns `true` when `url` matches any comma-separated entry in `no_proxy`
/// (`*`, domain / `.domain`, exact IPv4/IPv6, CIDR, with optional `:port`).
fn matches_no_proxy(url: &reqwest::Url, no_proxy: &str) -> bool {
    let Some(raw_host) = url.host_str() else {
        return false;
    };
    let host_unbracketed = raw_host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(raw_host);
    let host_ip = host_unbracketed.parse::<std::net::IpAddr>().ok();
    let host_domain = host_unbracketed
        .strip_suffix('.')
        .unwrap_or(host_unbracketed)
        .to_ascii_lowercase();
    let url_port = url.port_or_known_default();

    for raw_entry in no_proxy.split(',') {
        let entry = raw_entry.trim();
        if entry.is_empty() {
            continue;
        }
        if entry == "*" {
            return true;
        }

        let (entry_host, entry_port) = if let Some(rest) = entry.strip_prefix('[') {
            let Some((bracketed, after)) = rest.split_once(']') else {
                continue;
            };
            let port = if let Some(port_str) = after.strip_prefix(':') {
                match port_str.parse::<u16>() {
                    Ok(p) => Some(p),
                    Err(_) => continue,
                }
            } else if after.is_empty() {
                None
            } else {
                continue;
            };
            (bracketed, port)
        } else if entry.contains('/') {
            (entry, None)
        } else if entry.matches(':').count() == 1 {
            let Some((h, p)) = entry.split_once(':') else {
                continue;
            };
            match p.parse::<u16>() {
                Ok(port) => (h, Some(port)),
                Err(_) => continue,
            }
        } else {
            (entry, None)
        };

        if let Some(required_port) = entry_port
            && url_port != Some(required_port)
        {
            continue;
        }

        if let Some((net_str, prefix_str)) = entry_host.split_once('/') {
            let (Ok(net_ip), Ok(prefix), Some(ip)) = (
                net_str.parse::<std::net::IpAddr>(),
                prefix_str.parse::<u32>(),
                host_ip,
            ) else {
                continue;
            };
            let matched = match (ip, net_ip) {
                (std::net::IpAddr::V4(h), std::net::IpAddr::V4(n)) if prefix <= 32 => {
                    prefix == 0 || {
                        let mask = u32::MAX << (32 - prefix);
                        (u32::from(h) & mask) == (u32::from(n) & mask)
                    }
                }
                (std::net::IpAddr::V6(h), std::net::IpAddr::V6(n)) if prefix <= 128 => {
                    prefix == 0 || {
                        let mask = u128::MAX << (128 - prefix);
                        (u128::from(h) & mask) == (u128::from(n) & mask)
                    }
                }
                _ => false,
            };
            if matched {
                return true;
            }
            continue;
        }

        if let (Ok(e_ip), Some(h_ip)) = (entry_host.parse::<std::net::IpAddr>(), host_ip) {
            if e_ip == h_ip {
                return true;
            }
            continue;
        }

        let trimmed = entry_host.trim_start_matches('.');
        let entry_domain = trimmed
            .strip_suffix('.')
            .unwrap_or(trimmed)
            .to_ascii_lowercase();
        if !entry_domain.is_empty()
            && (host_domain == entry_domain || host_domain.ends_with(&format!(".{entry_domain}")))
        {
            return true;
        }
    }

    false
}

/// Builds a `reqwest::Client` that bypasses proxies for loopback hosts while
/// respecting explicit proxy settings for non-loopback hosts.
pub(crate) fn build_http_client_with_env(
    http_proxy: Option<&str>,
    https_proxy: Option<&str>,
    all_proxy: Option<&str>,
    no_proxy: Option<&str>,
) -> reqwest::Client {
    let clean = |v: Option<&str>| {
        v.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let http_proxy = clean(http_proxy);
    let https_proxy = clean(https_proxy);
    let all_proxy = clean(all_proxy);
    let no_proxy = clean(no_proxy);

    let mut builder = reqwest::Client::builder().no_proxy();
    if http_proxy.is_some() || https_proxy.is_some() || all_proxy.is_some() {
        // `reqwest::Proxy::custom().no_proxy(...)` does not apply `no_proxy` in
        // reqwest 0.13, so enforce `no_proxy` directly inside the custom matcher.
        let proxy = reqwest::Proxy::custom(move |url| {
            if url.host_str().is_some_and(is_loopback_host) {
                return None;
            }
            if no_proxy
                .as_deref()
                .is_some_and(|list| matches_no_proxy(url, list))
            {
                return None;
            }
            match url.scheme() {
                "http" => http_proxy.clone().or_else(|| all_proxy.clone()),
                "https" => https_proxy.clone().or_else(|| all_proxy.clone()),
                _ => all_proxy.clone(),
            }
        });
        builder = builder.proxy(proxy);
    }

    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

/// Builds a loopback-safe `reqwest::Client` using standard proxy environment variables.
pub(crate) fn build_http_client() -> reqwest::Client {
    let env_var = |lower: &str, upper: &str| {
        std::env::var(lower)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| std::env::var(upper).ok().filter(|v| !v.trim().is_empty()))
    };
    let http_proxy = env_var("http_proxy", "HTTP_PROXY");
    let https_proxy = env_var("https_proxy", "HTTPS_PROXY");
    let all_proxy = env_var("all_proxy", "ALL_PROXY");
    let no_proxy = env_var("no_proxy", "NO_PROXY");
    build_http_client_with_env(
        http_proxy.as_deref(),
        https_proxy.as_deref(),
        all_proxy.as_deref(),
        no_proxy.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::io;
    use std::path::PathBuf;

    use serde::{Deserialize, Serialize};

    use super::{Error, Result};

    #[derive(Debug, Deserialize)]
    struct SampleToml {
        _count: u32,
    }

    #[test]
    fn from_serde_json_error_converts_and_preserves_source() {
        struct FailingReader;
        impl io::Read for FailingReader {
            fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
                let root = Error::Io {
                    path: PathBuf::from("socket"),
                    source: io::Error::other("underlying socket closed"),
                };
                Err(io::Error::new(io::ErrorKind::BrokenPipe, root))
            }
        }

        fn parse_from_reader() -> Result<serde_json::Value> {
            Ok(serde_json::from_reader(FailingReader)?)
        }

        let err = parse_from_reader().unwrap_err();
        assert!(matches!(err, Error::Json(_)));
        let src = err
            .source()
            .expect("transparent Json variant preserves underlying io::Error source");
        assert_eq!(src.to_string(), "underlying socket closed");

        let syntax_err = serde_json::from_str::<serde_json::Value>("{invalid").unwrap_err();
        let expected_msg = syntax_err.to_string();
        let converted = Error::from(syntax_err);
        assert_eq!(converted.to_string(), expected_msg);
        assert!(converted.source().is_none());
    }

    #[test]
    fn from_toml_ser_error_converts_and_preserves_source() {
        struct FailingMapKey;
        impl Serialize for FailingMapKey {
            fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                use serde::ser::SerializeMap;
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(&[1u8, 2u8], "val")?;
                map.end()
            }
        }

        fn serialize_failing() -> Result<String> {
            Ok(toml::to_string(&FailingMapKey)?)
        }

        let direct_msg = toml::to_string(&FailingMapKey).unwrap_err().to_string();
        let err = serialize_failing().unwrap_err();
        assert!(matches!(err, Error::TomlSer(_)));
        assert_eq!(err.to_string(), direct_msg);
        // transparent delegates source() to inner error::source(), which is None for leaf toml::ser::Error
        assert!(err.source().is_none());
    }

    #[test]
    fn io_and_toml_de_preserve_source_chain() {
        let io_err = io::Error::new(io::ErrorKind::NotFound, "missing config");
        let wrapped_io = Error::Io {
            path: PathBuf::from("project.toml"),
            source: io_err,
        };
        let io_source = wrapped_io.source().expect("Io error must expose #[source]");
        assert_eq!(io_source.to_string(), "missing config");
        assert!(wrapped_io.to_string().contains("project.toml"));

        let de_err = toml::from_str::<SampleToml>("_count = \"not-a-number\"").unwrap_err();
        let de_msg = de_err.to_string();
        let wrapped_de = Error::TomlDe {
            path: PathBuf::from("project.toml"),
            source: de_err,
        };
        let de_source = wrapped_de
            .source()
            .expect("TomlDe error must expose #[source]");
        assert_eq!(de_source.to_string(), de_msg);
        assert!(wrapped_de.to_string().contains("project.toml"));
    }

    #[test]
    fn leaf_variants_have_no_source_and_format_fields() {
        let cases = [
            Error::PathTraversal {
                path: PathBuf::from("../outside"),
            },
            Error::Validation {
                field: "stages".into(),
                message: "must be 2..=15".into(),
            },
            Error::Security {
                message: "disallowed tool".into(),
            },
            Error::PlanParse {
                line: 12,
                message: "unclosed fence".into(),
            },
            Error::Report {
                message: "missing summary".into(),
            },
            Error::Agent {
                agent_id: "coder-1".into(),
                message: "timeout".into(),
            },
            Error::Engine {
                step_number: 3,
                message: "hash mismatch".into(),
            },
            Error::Interrupted,
        ];

        for err in &cases {
            assert!(err.source().is_none(), "expected no source for {err:?}");
            assert!(!err.to_string().is_empty());
        }
    }

    #[test]
    fn render_error_joins_source_chain() {
        let err = Error::Io {
            path: PathBuf::from("plan.md"),
            source: io::Error::new(io::ErrorKind::NotFound, "missing"),
        };
        let rendered = super::render_error(&err);
        assert!(rendered.starts_with(&err.to_string()));
        assert!(rendered.ends_with(": missing"));
    }

    #[test]
    fn loopback_host_detection() {
        for host in [
            "localhost",
            "LOCALHOST",
            "localhost.",
            "api.localhost",
            "api.localhost.",
            "127.0.0.1",
            "127.0.0.2",
            "::1",
            "[::1]",
        ] {
            assert!(
                super::is_loopback_host(host),
                "expected {host:?} to be detected as loopback"
            );
        }

        for host in ["example.com", "192.0.2.1", "10.0.0.1", "", ".localhost"] {
            assert!(
                !super::is_loopback_host(host),
                "expected {host:?} not to be detected as loopback"
            );
        }
    }

    #[tokio::test]
    async fn http_client_bypasses_proxy_for_loopback() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback listener");
        let addr = listener.local_addr().expect("listener local addr");
        let server = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let _ = stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    )
                    .await;
                let _ = stream.shutdown().await;
            }
        });

        let client = super::build_http_client_with_env(
            Some("http://192.0.2.1:9"),
            Some("http://192.0.2.1:9"),
            Some("http://192.0.2.1:9"),
            None,
        );
        let resp = client
            .get(format!("http://{addr}/health"))
            .send()
            .await
            .expect("loopback request should bypass proxy");
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        let _ = server.await;
    }

    #[tokio::test]
    async fn http_client_routes_non_loopback_via_proxy_and_honors_no_proxy() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock proxy listener");
        let proxy_addr = listener.local_addr().expect("proxy local addr");
        let proxy_hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = proxy_hits.clone();

        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                hits_clone.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let _ = stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nvia-proxy",
                    )
                    .await;
                let _ = stream.shutdown().await;
            }
        });

        let proxy_url = format!("http://{proxy_addr}");
        let proxied_client = super::build_http_client_with_env(Some(&proxy_url), None, None, None);
        let resp = proxied_client
            .get("http://api.example.test/health")
            .send()
            .await
            .expect("non-loopback request should route through proxy");
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        let body = resp.text().await.expect("read proxy response body");
        assert_eq!(body, "via-proxy");
        assert_eq!(proxy_hits.load(Ordering::SeqCst), 1);

        let bypassed_client = super::build_http_client_with_env(
            Some(&proxy_url),
            None,
            None,
            Some("api.example.test"),
        );
        let _ = tokio::time::timeout(
            Duration::from_millis(250),
            bypassed_client.get("http://api.example.test/health").send(),
        )
        .await;
        assert_eq!(
            proxy_hits.load(Ordering::SeqCst),
            1,
            "no_proxy host must not contact the proxy"
        );

        server.abort();
    }
}
