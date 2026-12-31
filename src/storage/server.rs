//! The client side of a shared server, `docs/specs/server-backend.md`.

use super::{Backend, Change, Command, Delta, Error, Outcome, Result, Revision, text, timeout};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use ureq::{Agent, http::Uri};

/// One request, generic so that the client can borrow what the server owns. The reply is the `Result` of the operation of the same name.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request<Changes, Cmd, Rev> {
    Create {
        records: Changes,
        command: Cmd,
    },
    Sync {
        since: Option<Rev>,
    },
    Commit {
        base: Rev,
        changes: Changes,
        command: Cmd,
    },
    Republish {
        base: Rev,
        changes: Changes,
        command: Cmd,
    },
    Removed,
    Find {
        id: String,
    },
    Compact,
    /// One per request, in Base64.
    PutFile {
        name: String,
        content: String,
    },
    GetFile {
        name: String,
    },
    MissingFiles {
        names: BTreeSet<String>,
    },
    KeepFiles {
        base: Rev,
        names: BTreeSet<String>,
    },
}

type Borrowed<'a> = Request<&'a [Change], &'a Command, &'a Revision>;

pub struct Server {
    agent: Agent,
    url: String,
    token: String,
}

enum Failure {
    NotSent(String),
    Denied(String),
    /// The request may have been carried out.
    Lost(String),
}

impl Server {
    pub fn open(settings: &Map<String, Value>) -> Result<Self> {
        let denied = |reason: &str| Err(Error::Denied(reason.into()));
        let Some(url) = text(settings, "url")? else { return denied("the tracker needs a \"url\"") };
        let Some(token) = text(settings, "token")? else { return denied("no token for this tracker. Set TRK_TOKEN") };
        let Ok(uri) = url.parse::<Uri>() else { return denied("the tracker's \"url\" is not valid") };
        if uri.authority().is_some_and(|authority| authority.as_str().contains('@')) || uri.query().is_some() {
            return denied("the \"url\" of a tracker is committed with the project, so leave out names, passwords and tokens. The token comes from TRK_TOKEN");
        }
        let here = matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"));
        let allowed = settings.get("allow_http") == Some(&Value::Bool(true));
        match uri.scheme_str() {
            Some("https") => {}
            Some("http") if here || allowed => {}
            _ => return denied("the token would be sent unencrypted. Use https, or set allow_http = true if a VPN protects the connection"),
        }
        let proxy = if uri.scheme_str() == Some("https") { ureq::Proxy::try_from_env() } else { None };
        let limit = timeout(settings)?;
        let agent = Agent::config_builder()
            // Over plain HTTP, a proxy from the environment would read the token.
            .proxy(proxy)
            // A busy Mac with a network filter needed up to 8 seconds even for a local connection (2026-12-27).
            .timeout_connect(Some(limit.unwrap_or(Duration::from_secs(10))))
            .timeout_send_body(Some(Duration::from_secs(60)))
            .timeout_recv_response(Some(limit.unwrap_or(Duration::from_secs(30))))
            // The first sync of a large tracker over a slow line takes minutes.
            .timeout_recv_body(Some(Duration::from_secs(600)))
            .http_status_as_error(false)
            // A redirect could lead the token to another place.
            .max_redirects(0)
            .build()
            .into();
        Ok(Self { agent, url: url.trim_end_matches('/').to_owned(), token: token.to_owned() })
    }

    fn ask<T: DeserializeOwned>(&self, request: &Borrowed) -> std::result::Result<T, Failure> {
        use ureq::Error as E;
        let sent = self.agent.post(&self.url).header("Authorization", format!("Bearer {}", self.token)).send_json(request);
        let mut response = sent.map_err(|error| match error {
            E::HostNotFound | E::ConnectionFailed | E::BadUri(_) | E::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect) => {
                Failure::NotSent(error.to_string())
            }
            E::Io(ref io) if io.kind() == std::io::ErrorKind::ConnectionRefused => Failure::NotSent(error.to_string()),
            _ => Failure::Lost(error.to_string()),
        })?;
        match response.status().as_u16() {
            200 => {}
            400 if matches!(
                request,
                Request::Removed
                    | Request::Republish { .. }
                    | Request::PutFile { .. }
                    | Request::GetFile { .. }
                    | Request::MissingFiles { .. }
                    | Request::KeepFiles { .. }
            ) =>
            {
                return Err(Failure::Denied("server refused this operation (400). Check the trk serve version before retrying".into()));
            }
            401 | 403 => return Err(Failure::Denied("the server does not accept this token".into())),
            status @ 500.. => return Err(Failure::Lost(format!("the server answered with status {status}"))),
            status => return Err(Failure::Denied(format!("the server answered with status {status}"))),
        }
        let result: Result<T> = response.body_mut().with_config().limit(u64::MAX).read_json().map_err(|e| Failure::Lost(e.to_string()))?;
        result.map_err(|error| match error {
            Error::Unreachable(reason) => Failure::NotSent(reason),
            Error::Denied(reason) => Failure::Denied(reason),
        })
    }

    fn publish(&self, request: &Borrowed) -> Result<Outcome> {
        self.ask(request).or_else(|failure| match failure {
            Failure::NotSent(reason) => Err(Error::Unreachable(reason)),
            Failure::Denied(reason) => Err(Error::Denied(reason)),
            Failure::Lost(_) => Ok(Outcome::Unknown),
        })
    }

    /// For requests that change nothing, or whose repetition does no harm.
    fn read<T: DeserializeOwned>(&self, request: &Borrowed) -> Result<T> {
        self.ask(request).map_err(|failure| match failure {
            Failure::Denied(reason) => Error::Denied(reason),
            Failure::NotSent(reason) | Failure::Lost(reason) => Error::Unreachable(reason),
        })
    }
}

impl Backend for Server {
    fn place(&self) -> Result<String> {
        Ok(super::address(&self.url))
    }

    fn create(&self, records: &[Change], command: &Command) -> Result<Revision> {
        self.read(&Request::Create { records, command })
    }

    fn sync(&self, since: Option<&Revision>) -> Result<Delta> {
        self.read(&Request::Sync { since })
    }

    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        self.publish(&Request::Commit { base, changes, command })
    }

    fn republish(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        self.publish(&Request::Republish { base, changes, command })
    }

    fn removed(&self) -> Result<BTreeMap<String, Value>> {
        self.read(&Request::Removed)
    }

    fn find(&self, command_id: &str) -> Result<Option<Revision>> {
        self.read(&Request::Find { id: command_id.to_owned() })
    }

    fn compact(&self) -> Result<Option<String>> {
        self.read(&Request::Compact)
    }

    fn put_files(&self, files: &[(String, Vec<u8>)], _now: bool) -> Result<()> {
        files.iter().try_for_each(|(name, content)| self.read(&Request::PutFile { name: name.clone(), content: BASE64_STANDARD.encode(content) }))
    }

    fn get_files(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        let get = |name: &String| {
            let content: Option<String> = self.read(&Request::GetFile { name: name.clone() })?;
            content.map(|text| BASE64_STANDARD.decode(text).map_err(|_| Error::Denied("the server sent a damaged file".into()))).transpose()
        };
        names.iter().map(get).collect()
    }

    fn missing_files(&self, names: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        self.read(&Request::MissingFiles { names: names.clone() })
    }

    fn keep_files(&self, base: &Revision, names: &BTreeSet<String>) -> Result<Option<usize>> {
        self.read(&Request::KeepFiles { base, names: names.clone() })
    }
}
