//! Default-deny CLI JSON redaction policy and sanitizer.

use serde::{Deserialize, Serialize};
use taskforest_core::core::{DiagnosticBundlePlan, DiagnosticSource};

pub const CLI_JSON_REDACTION_POLICY_ID: &str = "default_excludes_sensitive";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CliJsonRedactionMarker {
    #[default]
    DefaultExcludesSensitive,
}

impl CliJsonRedactionMarker {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        CLI_JSON_REDACTION_POLICY_ID
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CliJsonRedactionPolicy {
    redact_process_args: bool,
    redact_paths: bool,
    redact_usernames: bool,
    redact_ssids: bool,
    redact_ip_addresses: bool,
    redact_mac_addresses: bool,
    redact_hostnames: bool,
    redact_secrets: bool,
}

impl Default for CliJsonRedactionPolicy {
    fn default() -> Self {
        Self {
            redact_process_args: true,
            redact_paths: true,
            redact_usernames: true,
            redact_ssids: true,
            redact_ip_addresses: true,
            redact_mac_addresses: true,
            redact_hostnames: true,
            redact_secrets: true,
        }
    }
}

impl CliJsonRedactionPolicy {
    #[must_use]
    pub const fn default_excludes_sensitive() -> Self {
        Self {
            redact_process_args: true,
            redact_paths: true,
            redact_usernames: true,
            redact_ssids: true,
            redact_ip_addresses: true,
            redact_mac_addresses: true,
            redact_hostnames: true,
            redact_secrets: true,
        }
    }

    #[must_use]
    pub const fn marker(self) -> CliJsonRedactionMarker {
        CliJsonRedactionMarker::DefaultExcludesSensitive
    }

    #[must_use]
    pub fn sanitize_text(&self, text: &str) -> String {
        let mut sanitized = text.to_owned();
        if self.redact_paths || self.redact_ip_addresses {
            sanitized = redact_paths_and_ip_addresses(&sanitized);
        }
        if self.redact_mac_addresses {
            sanitized = redact_mac_tokens(&sanitized);
        }
        if self.redact_process_args
            || self.redact_paths
            || self.redact_usernames
            || self.redact_ssids
            || self.redact_ip_addresses
            || self.redact_mac_addresses
            || self.redact_hostnames
            || self.redact_secrets
        {
            sanitized = redact_sensitive_tokens(&sanitized);
        }
        sanitized
    }

    #[must_use]
    pub fn is_sensitive_detail_key(&self, key: &str) -> bool {
        sensitive_field_key(key)
    }
}

fn sensitive_field_key(key: &str) -> bool {
    let normalized = key.trim().to_ascii_lowercase().replace(['-', '.'], "_");
    let exact = matches!(
        normalized.as_str(),
        "user"
            | "username"
            | "uid"
            | "path"
            | "args"
            | "argv"
            | "cmdline"
            | "ssid"
            | "ip"
            | "ipv4"
            | "ipv6"
            | "mac"
            | "host"
            | "hostname"
            | "token"
            | "bearer"
            | "secret"
            | "password"
            | "authorization"
            | "api_key"
            | "apikey"
            | "credential"
            | "credentials"
            | "cookie"
    );
    exact
        || normalized.contains("token")
        || normalized.contains("secret")
        || normalized.contains("password")
        || normalized.contains("authorization")
        || normalized.contains("api_key")
        || normalized.contains("apikey")
        || normalized.contains("credential")
        || normalized.contains("username")
        || normalized.contains("hostname")
        || normalized.ends_with("_user")
        || normalized.ends_with("_path")
        || normalized.ends_with("_host")
        || normalized.ends_with("_ip")
        || normalized.ends_with("_mac")
        || normalized.ends_with("_ssid")
        || normalized.ends_with("_args")
}

fn redact_paths_and_ip_addresses(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let sources = vec![DiagnosticSource {
        name: "cli-detail".to_owned(),
        contents: text.to_owned(),
    }];
    match DiagnosticBundlePlan::prepare(sources, std::iter::empty::<String>()) {
        Ok(plan) => plan
            .sanitized_contents("cli-detail")
            .map_or_else(|| "<redacted>".to_owned(), ToOwned::to_owned),
        Err(_) => "<redacted>".to_owned(),
    }
}

fn is_token_delimiter(character: char) -> bool {
    character.is_whitespace() || matches!(character, ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}')
}

fn is_mac_address(token: &str) -> bool {
    let trimmed = token.trim_matches(|character: char| {
        !character.is_ascii_alphanumeric() && character != ':' && character != '-'
    });
    let separator = if trimmed.contains(':') {
        ':'
    } else if trimmed.contains('-') {
        '-'
    } else {
        return false;
    };
    let parts: Vec<&str> = trimmed.split(separator).collect();
    (parts.len() == 6 || parts.len() == 8)
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()))
}

fn redact_mac_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut start = None;
    for (index, character) in text.char_indices() {
        if is_token_delimiter(character) {
            if let Some(token_start) = start.take() {
                let token = &text[token_start..index];
                if is_mac_address(token) {
                    output.push_str("<redacted-mac>");
                } else {
                    output.push_str(token);
                }
            }
            output.push(character);
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(token_start) = start {
        let token = &text[token_start..];
        if is_mac_address(token) {
            output.push_str("<redacted-mac>");
        } else {
            output.push_str(token);
        }
    }
    output
}

fn redact_sensitive_token(token: &str) -> Option<(String, bool)> {
    let separator = token.find(['=', ':'])?;
    let key = token[..separator].trim_matches(['"', '\'']);
    if !sensitive_field_key(key) {
        return None;
    }
    let value = &token[separator + 1..];
    let redact_following = value.is_empty() || value.eq_ignore_ascii_case("bearer");
    let mut replacement = String::from(&token[..=separator]);
    replacement.push_str("<redacted>");
    Some((replacement, redact_following))
}

fn sensitive_standalone_key(token: &str) -> bool {
    let normalized = token.trim_matches(['"', '\'']).to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "bearer"
            | "authorization"
            | "token"
            | "secret"
            | "password"
            | "credential"
            | "credentials"
            | "api_key"
            | "apikey"
            | "cookie"
            | "user"
            | "username"
            | "host"
            | "hostname"
            | "ssid"
            | "path"
            | "args"
            | "argv"
            | "cmdline"
    )
}

fn flush_sensitive_token(token: &mut String, output: &mut String, redact_next: &mut bool) {
    if token.is_empty() {
        return;
    }
    if *redact_next {
        if token.eq_ignore_ascii_case("bearer")
            || token
                .chars()
                .all(|character| character == ':' || character == '=')
        {
            output.push_str(token);
            token.clear();
            return;
        }
        output.push_str("<redacted-secret>");
        token.clear();
        *redact_next = false;
        return;
    }
    if token.eq_ignore_ascii_case("bearer") {
        output.push_str(token);
        token.clear();
        *redact_next = true;
        return;
    }
    if let Some((redacted, redact_following)) = redact_sensitive_token(token) {
        output.push_str(&redacted);
        token.clear();
        if redact_following {
            *redact_next = true;
        }
        return;
    }
    if sensitive_standalone_key(token) {
        output.push_str(token);
        token.clear();
        *redact_next = true;
        return;
    }
    output.push_str(token);
    token.clear();
}

fn redact_sensitive_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut token = String::new();
    let mut redact_next = false;
    for character in text.chars() {
        if is_token_delimiter(character) {
            flush_sensitive_token(&mut token, &mut output, &mut redact_next);
            output.push(character);
        } else {
            token.push(character);
        }
    }
    flush_sensitive_token(&mut token, &mut output, &mut redact_next);
    output
}
