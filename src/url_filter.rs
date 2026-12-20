use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlAction {
    Allow,
    Block,
    External,
}

impl UrlAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Block => "block",
            Self::External => "external",
        }
    }
}

const TELEMETRY_HOSTS: &[&str] = &[
    "sentry.io",
    "google-analytics.com",
    "googletagmanager.com",
    "doubleclick.net",
    "datadoghq.com",
    "segment.io",
    "segment.com",
    "mixpanel.com",
];

const DISCORD_HOSTS: &[&str] = &[
    "discord.com",
    "discordapp.com",
    "discordapp.net",
    "discord.gg",
    "discord.media",
    "discordstatus.com",
    "hcaptcha.com",
    "challenges.cloudflare.com",
];

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn is_discord_telemetry_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower == "/api/science"
        || lower.starts_with("/api/science/")
        || lower == "/api/metrics"
        || lower.starts_with("/api/metrics/")
    {
        return true;
    }

    // Matches /api/v{digits}/science, /api/v{digits}/metrics, /api/v{digits}/track
    if let Some(rest) = lower.strip_prefix("/api/v")
        && let Some((ver, tail)) = rest.split_once('/')
        && !ver.is_empty()
        && ver.bytes().all(|b| b.is_ascii_digit())
    {
        return tail == "science"
            || tail.starts_with("science/")
            || tail == "metrics"
            || tail.starts_with("metrics/")
            || tail == "track"
            || tail.starts_with("track/");
    }

    false
}

pub fn classify_url(raw: &str) -> Result<UrlAction, String> {
    let parsed = Url::parse(raw).map_err(|_| format!("invalid url: {raw}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        "about" | "blob" | "data" => return Ok(UrlAction::Allow),
        _ => return Err(format!("invalid url: {raw}")),
    }

    let Some(host) = parsed.host_str() else {
        return Err(format!("invalid url: {raw}"));
    };
    let host_lower = host.to_ascii_lowercase();

    if TELEMETRY_HOSTS
        .iter()
        .any(|domain| host_matches(&host_lower, domain))
    {
        return Ok(UrlAction::Block);
    }

    if DISCORD_HOSTS
        .iter()
        .any(|domain| host_matches(&host_lower, domain))
    {
        if is_discord_telemetry_path(parsed.path()) {
            return Ok(UrlAction::Block);
        }
        return Ok(UrlAction::Allow);
    }

    Ok(UrlAction::External)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_discord_science_and_metrics() {
        assert_eq!(
            classify_url("https://discord.com/api/v9/science").unwrap(),
            UrlAction::Block
        );
        assert_eq!(
            classify_url("https://canary.discord.com/api/v10/metrics").unwrap(),
            UrlAction::Block
        );
        assert_eq!(
            classify_url("https://o12345.ingest.sentry.io/api/1/envelope/").unwrap(),
            UrlAction::Block
        );
    }

    #[test]
    fn allows_discord_app_and_cdn() {
        assert_eq!(
            classify_url("https://discord.com/app").unwrap(),
            UrlAction::Allow
        );
        assert_eq!(
            classify_url("https://cdn.discordapp.com/avatars/1/a.png").unwrap(),
            UrlAction::Allow
        );
        assert_eq!(
            classify_url("https://discord.com/api/v9/channels/123/messages").unwrap(),
            UrlAction::Allow
        );
    }

    #[test]
    fn routes_non_discord_links_externally() {
        assert_eq!(
            classify_url("https://github.com/rust-lang/rust").unwrap(),
            UrlAction::External
        );
        assert_eq!(
            classify_url("https://evil-discord.com/phish").unwrap(),
            UrlAction::External
        );
    }

    #[test]
    fn rejects_malformed_url() {
        assert!(classify_url("not a url").is_err());
    }
}
