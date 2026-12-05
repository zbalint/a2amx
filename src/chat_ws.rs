use std::sync::Arc;
use std::time::Duration;

use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream, client_async_tls_with_config};

pub(crate) const FRAME_LIMIT: usize = 1024 * 1024;

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

pub(crate) async fn connect(target: &str) -> Result<Socket, &'static str> {
    let host_port = url_host_port(target).ok_or("url")?;
    let request = target.to_owned().into_client_request().map_err(|_| "url")?;
    let ws_config = WebSocketConfig::default()
        .max_message_size(Some(FRAME_LIMIT))
        .max_frame_size(Some(FRAME_LIMIT));
    let connector = rustls_connector()?;
    let stream = tokio::net::TcpStream::connect((host_port.0.as_str(), host_port.1))
        .await
        .map_err(|_| "tcp")?;
    let (socket, _) =
        client_async_tls_with_config(request, stream, Some(ws_config), Some(connector))
            .await
            .map_err(|_| "handshake")?;
    Ok(socket)
}

pub(crate) fn backoff_duration(base: Duration, exponent: u32, cap: Duration) -> Duration {
    let factor = 1_u32.checked_shl(exponent.min(30)).unwrap_or(u32::MAX);
    let value = base.checked_mul(factor).unwrap_or(cap);
    value.min(cap)
}

pub(crate) fn url_parts(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if authority.starts_with('[') {
        authority.split(']').next()?.trim_start_matches('[')
    } else {
        authority.split(':').next()?
    };
    (!scheme.is_empty() && !host.is_empty()).then_some((scheme, host))
}

pub(crate) fn url_host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('\\') {
        return None;
    }
    let authority = authority.rsplit('@').next()?;
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']')?;
        let host = authority[1..end].to_owned();
        let port = authority
            .get(end + 1..)?
            .strip_prefix(':')
            .and_then(|value| value.parse::<u16>().ok());
        (host, port)
    } else {
        let (host, port) = authority.rsplit_once(':').unwrap_or((authority, ""));
        let port = (!port.is_empty())
            .then(|| port.parse::<u16>().ok())
            .flatten();
        (host.to_owned(), port)
    };
    let port = port.unwrap_or(match scheme {
        "ws" => 80,
        "wss" => 443,
        _ => return None,
    });
    (!host.is_empty()).then_some((host, port))
}

fn rustls_connector() -> Result<Connector, &'static str> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| "tls config")?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Connector::Rustls(Arc::new(config)))
}
