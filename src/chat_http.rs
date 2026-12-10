use std::time::Duration;

use serde_json::Value;

const RESPONSE_LIMIT: u64 = 1024 * 1024;
const MAX_RETRIES: u8 = 3;

pub(crate) struct HttpResponse {
    pub status: u16,
    pub retry_after: Option<String>,
    pub body: String,
}

pub(crate) enum Call<'a> {
    Get,
    PostJson(&'a Value),
    PostForm(&'a [(&'a str, &'a str)]),
}

pub(crate) enum Failure {
    Status(u16),
    Transport(&'static str),
}

#[derive(Clone)]
pub(crate) struct Transport {
    agent: ureq::Agent,
    max_wait: Duration,
    body_hint: fn(&str) -> Option<f64>,
}

impl Transport {
    pub(crate) fn new(
        timeout: Duration,
        max_wait: Duration,
        body_hint: fn(&str) -> Option<f64>,
    ) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(timeout))
            .build()
            .into();
        Self {
            agent,
            max_wait,
            body_hint,
        }
    }

    pub(crate) fn request(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        call: &Call<'_>,
    ) -> Result<HttpResponse, Failure> {
        let mut retries = 0_u8;
        loop {
            let response = self.call_once(url, headers, call)?;
            if response.status == 429 {
                if retries >= MAX_RETRIES {
                    return Err(Failure::Status(429));
                }
                let wait = self.retry_wait(&response);
                std::thread::sleep(wait);
                retries = retries.saturating_add(1);
                continue;
            }
            if !(200..300).contains(&response.status) {
                return Err(Failure::Status(response.status));
            }
            return Ok(response);
        }
    }

    fn call_once(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        call: &Call<'_>,
    ) -> Result<HttpResponse, Failure> {
        let result = match call {
            Call::Get => {
                let mut req = self.agent.get(url);
                for (key, value) in headers {
                    req = req.header(*key, *value);
                }
                req.call()
            }
            Call::PostJson(value) => {
                let encoded =
                    serde_json::to_vec(value).map_err(|_| Failure::Transport("request json"))?;
                let mut req = self.agent.post(url);
                for (key, value) in headers {
                    req = req.header(*key, *value);
                }
                req.content_type("application/json").send(encoded)
            }
            Call::PostForm(form) => {
                let mut req = self.agent.post(url);
                for (key, value) in headers {
                    req = req.header(*key, *value);
                }
                req.send_form(form.iter().copied())
            }
        };
        let mut response = result.map_err(map_ureq_error)?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("Retry-After")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response
            .body_mut()
            .with_config()
            .limit(RESPONSE_LIMIT)
            .read_to_string()
            .map_err(map_ureq_error)?;
        Ok(HttpResponse {
            status,
            retry_after,
            body,
        })
    }

    fn retry_wait(&self, response: &HttpResponse) -> Duration {
        let parse = |value: f64| {
            if !value.is_finite() || value < 0.0 {
                return None;
            }
            if value >= self.max_wait.as_secs_f64() {
                return Some(self.max_wait);
            }
            Duration::try_from_secs_f64(value).ok()
        };
        let from_body = (self.body_hint)(&response.body).and_then(parse);
        let from_header = response
            .retry_after
            .as_deref()
            .and_then(|value| value.parse::<f64>().ok())
            .and_then(parse);
        from_body
            .or(from_header)
            .unwrap_or_else(|| Duration::from_secs(1).min(self.max_wait))
    }
}

fn map_ureq_error(error: ureq::Error) -> Failure {
    use ureq::Error;
    let kind = match error {
        Error::Timeout(_) => "timeout",
        Error::Io(_) => "io",
        Error::HostNotFound => "host not found",
        Error::Protocol(_) => "protocol",
        Error::Tls(_) | Error::Rustls(_) => "tls",
        Error::BadUri(_) => "uri",
        Error::Http(_) => "http",
        Error::ConnectionFailed => "connection",
        Error::BodyExceedsLimit(_) => "response too large",
        Error::LargeResponseHeader(_, _) => "response header",
        _ => "request",
    };
    Failure::Transport(kind)
}
