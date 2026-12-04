//! The custom endpoint for explanations: an OpenAI-compatible server on this
//! machine (Ollama, LM Studio). Strictly local (ADR-0008): `localhost`,
//! `127.0.0.1` and `::1` only; anything else is refused.

use reqwest::Url;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EndpointError {
    #[error("the endpoint is not a valid URL")]
    Invalid,
    #[error("the endpoint must start with http:// or https://")]
    Scheme,
    #[error("the endpoint must be on this machine (localhost, 127.0.0.1 or ::1)")]
    NotLocal,
    #[error("the endpoint must not hold a user name, a password or a query")]
    Extras,
}

/// A validated custom endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomEndpoint {
    /// Up to and including the API version, no trailing slash:
    /// `http://localhost:11434/v1`. Requests go to `{base_url}/chat/completions`.
    pub base_url: String,
    /// The model name sent with each request; Ollama and LM Studio need one.
    pub model: Option<String>,
}

impl CustomEndpoint {
    /// Validates what the user typed. A bare server address
    /// (`http://localhost:11434`) gets the `/v1` of the OpenAI API.
    pub fn parse(text: &str, model: &str) -> Result<Self, EndpointError> {
        let url = Url::parse(text.trim()).map_err(|_| EndpointError::Invalid)?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(EndpointError::Scheme);
        }
        if !url.username().is_empty() || url.password().is_some() || url.query().is_some() {
            return Err(EndpointError::Extras);
        }
        if url.fragment().is_some() {
            return Err(EndpointError::Extras);
        }
        // `host_str` gives IPv6 in brackets and normalizes its spellings.
        let local = url.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "[::1]"
        });
        if !local {
            return Err(EndpointError::NotLocal);
        }
        let mut base = url.as_str().trim_end_matches('/').to_string();
        if url.path().trim_matches('/').is_empty() {
            base.push_str("/v1");
        }
        let model = model.trim();
        Ok(Self {
            base_url: base,
            model: (!model.is_empty()).then(|| model.to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(text: &str) -> CustomEndpoint {
        CustomEndpoint::parse(text, "").unwrap()
    }

    #[test]
    fn local_addresses_are_accepted() {
        assert_eq!(
            ok("http://localhost:11434").base_url,
            "http://localhost:11434/v1"
        );
        assert_eq!(
            ok("http://127.0.0.1:1234/v1/").base_url,
            "http://127.0.0.1:1234/v1"
        );
        assert_eq!(ok("http://[::1]:8080").base_url, "http://[::1]:8080/v1");
        assert_eq!(ok("  HTTP://LocalHost/v1 ").base_url, "http://localhost/v1");
        assert_eq!(
            ok("http://localhost:8080/custom/api").base_url,
            "http://localhost:8080/custom/api"
        );
    }

    #[test]
    fn the_model_name_is_kept_when_given() {
        let e = CustomEndpoint::parse("http://localhost:11434", " qwen3:4b ").unwrap();
        assert_eq!(e.model.as_deref(), Some("qwen3:4b"));
        assert_eq!(ok("http://localhost:11434").model, None);
    }

    #[test]
    fn anything_that_is_not_this_machine_is_refused() {
        for bad in [
            "http://example.com/v1",
            "https://api.openai.com/v1",
            "http://192.168.1.10:11434",
            "http://10.0.0.1",
            "http://0.0.0.0:8080",
            "http://127.0.0.2:8080",
            "http://localhost.evil.com",
            "http://[::2]:8080",
            "http://[fe80::1]",
        ] {
            assert_eq!(
                CustomEndpoint::parse(bad, ""),
                Err(EndpointError::NotLocal),
                "{bad}"
            );
        }
    }

    #[test]
    fn credentials_tricks_and_other_schemes_are_refused() {
        // `localhost@evil.com`: the host is evil.com, the user is localhost.
        assert_eq!(
            CustomEndpoint::parse("http://localhost@evil.com", ""),
            Err(EndpointError::Extras)
        );
        assert_eq!(
            CustomEndpoint::parse("http://user:pw@localhost:8080", ""),
            Err(EndpointError::Extras)
        );
        assert_eq!(
            CustomEndpoint::parse("http://localhost:8080/v1?key=1", ""),
            Err(EndpointError::Extras)
        );
        assert_eq!(
            CustomEndpoint::parse("ftp://localhost", ""),
            Err(EndpointError::Scheme)
        );
        assert_eq!(
            CustomEndpoint::parse("localhost:8080", ""),
            Err(EndpointError::Scheme)
        );
        assert_eq!(
            CustomEndpoint::parse("not a url", ""),
            Err(EndpointError::Invalid)
        );
        assert_eq!(CustomEndpoint::parse("", ""), Err(EndpointError::Invalid));
    }
}
