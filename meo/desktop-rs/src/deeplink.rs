//! Deep-link (`meoai://`) and CLI launch intent parsing for `meo-ai-desktop`.
//!
//! Supported forms:
//! - `meoai://auth/callback?...` -> OAuth sign-in completion
//! - `meoai://ask?prompt=...&submit=1&mode=work|chat` -> open Chat/Work with a prompt
//! - `meoai://open?path=/settings/...` -> navigate to a route (or just raise window)
//! - CLI `--prompt <text>` / `--prompt=<text>`, `--submit`, `--work`, `--route <path>`

use meo_ai_core::cloud::Action;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchIntent {
    Activate,
    AuthCallback(String),
    Ask {
        prompt: String,
        submit: bool,
        work: bool,
    },
    OpenPath(String),
}

impl LaunchIntent {
    /// Parse process CLI arguments into a launch intent.
    pub fn from_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut prompt: Option<String> = None;
        let mut submit = false;
        let mut work = false;
        let mut route: Option<String> = None;

        let mut iter = args.into_iter().skip(1);
        while let Some(arg) = iter.next() {
            let s = arg.as_ref();
            if s.starts_with("meoai://") {
                return Self::from_url(s);
            } else if let Some(val) = s.strip_prefix("--prompt=") {
                prompt = Some(val.to_owned());
            } else if s == "--prompt" {
                if let Some(next) = iter.next() {
                    prompt = Some(next.as_ref().to_owned());
                }
            } else if s == "--submit" {
                submit = true;
            } else if s == "--work" {
                work = true;
            } else if let Some(val) = s.strip_prefix("--route=") {
                route = Some(val.to_owned());
            } else if s == "--route" || s == "--path" {
                if let Some(next) = iter.next() {
                    route = Some(next.as_ref().to_owned());
                }
            }
        }

        if let Some(prompt) = prompt {
            return Self::Ask {
                prompt,
                submit,
                work,
            };
        }
        if let Some(path) = route {
            return Self::OpenPath(path);
        }
        Self::Activate
    }

    /// Parse a `meoai://` URL or single-instance socket message.
    pub fn from_url(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "activate" {
            return Self::Activate;
        }
        if trimmed.starts_with("meoai://auth/callback") {
            return Self::AuthCallback(trimmed.to_owned());
        }
        let Some(rest) = trimmed.strip_prefix("meoai://") else {
            return Self::Activate;
        };
        let (target, query) = rest.split_once('?').unwrap_or((rest, ""));
        let host_and_path = target.trim_matches('/');

        match host_and_path {
            "ask" | "chat" | "work" => {
                let mut prompt = String::new();
                let mut submit = false;
                let mut work = host_and_path == "work";
                for (k, v) in parse_query(query) {
                    match k.as_str() {
                        "prompt" | "q" | "text" => prompt = v,
                        "submit" | "send" => submit = matches!(v.as_str(), "1" | "true" | "yes"),
                        "mode" => work = v == "work",
                        "work" => work = matches!(v.as_str(), "1" | "true" | "yes"),
                        _ => {}
                    }
                }
                Self::Ask {
                    prompt,
                    submit,
                    work,
                }
            }
            "open" => {
                for (k, v) in parse_query(query) {
                    if (k == "path" || k == "route") && !v.is_empty() {
                        return Self::OpenPath(v);
                    }
                }
                Self::Activate
            }
            _ => Self::Activate,
        }
    }

    /// Encode this intent as a single-line string for the Unix single-instance socket.
    pub fn to_socket_message(&self) -> String {
        match self {
            Self::Activate => "activate".to_owned(),
            Self::AuthCallback(url) => url.clone(),
            Self::Ask {
                prompt,
                submit,
                work,
            } => format!(
                "meoai://ask?prompt={}&submit={}&mode={}",
                percent_encode(prompt),
                if *submit { "1" } else { "0" },
                if *work { "work" } else { "chat" }
            ),
            Self::OpenPath(path) => format!("meoai://open?path={}", percent_encode(path)),
        }
    }

    /// Convert into an `AppCore` action when one is needed beyond raising the window.
    pub fn into_action(self) -> Option<Action> {
        match self {
            Self::Activate => None,
            Self::AuthCallback(url) => Some(Action::AuthCallback { url }),
            Self::Ask {
                prompt,
                submit,
                work,
            } => Some(Action::Ask {
                prompt,
                submit,
                work,
            }),
            Self::OpenPath(path) => Some(Action::OpenPath { path }),
        }
    }
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ask_url_with_utf8_and_submit() {
        let intent = LaunchIntent::from_url(
            "meoai://ask?prompt=%E4%BD%A0%E5%A5%BD+Meo&submit=1&mode=work",
        );
        assert_eq!(
            intent,
            LaunchIntent::Ask {
                prompt: "你好 Meo".to_owned(),
                submit: true,
                work: true,
            }
        );
    }

    #[test]
    fn parses_cli_flags_and_roundtrips_socket_message() {
        let intent = LaunchIntent::from_args([
            "meo-ai-desktop",
            "--prompt",
            "Explain failed systemd units",
            "--submit",
        ]);
        let wire = intent.to_socket_message();
        assert_eq!(LaunchIntent::from_url(&wire), intent);
    }

    #[test]
    fn auth_callback_stays_auth_callback() {
        let url = "meoai://auth/callback?code=abc&state=xyz";
        assert_eq!(
            LaunchIntent::from_url(url),
            LaunchIntent::AuthCallback(url.to_owned())
        );
    }

    #[test]
    fn open_path_parses_route() {
        let intent = LaunchIntent::from_url("meoai://open?path=%2Fsettings%2Fmodels");
        assert_eq!(intent, LaunchIntent::OpenPath("/settings/models".to_owned()));
    }
}
