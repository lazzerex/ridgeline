/// The public origin, `https://ridgeline-news.onrender.com` in production.
///
/// Behind a proxy the `Host` header is whatever the client sent and carries no
/// scheme, so anything that emits absolute links has to read them from
/// configuration. Deriving them from the request lets a caller inject their own
/// host into the feed and emits `http://` links from a TLS-terminated site.
pub struct BaseUrl(String);

impl BaseUrl {
    pub fn from_env() -> Self {
        let raw = std::env::var("PUBLIC_BASE_URL")
            .unwrap_or_else(|_| "http://localhost:3000".to_owned());
        Self(raw.trim_end_matches('/').to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::BaseUrl;

    #[test]
    fn a_trailing_slash_never_reaches_a_link() {
        // SAFETY: single-threaded test, and no other test reads this variable
        unsafe { std::env::set_var("PUBLIC_BASE_URL", "https://example.com/") };
        assert_eq!(BaseUrl::from_env().as_str(), "https://example.com");
        unsafe { std::env::remove_var("PUBLIC_BASE_URL") };
    }
}
