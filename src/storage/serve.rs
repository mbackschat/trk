//! The server process, `docs/specs/server-backend.md`. It passes the storage contract on to one tracker file per tracker.

use super::{Backend, Change, Command, Error, LARGEST_FILE, Local, Result, Revision, file_name, server::Request};
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as Segments, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

const LARGEST_REQUEST: usize = 64 * 1024 * 1024;

struct Server {
    data: PathBuf,
    trackers: Mutex<HashMap<String, Arc<Local>>>,
}

/// Serves until the process ends. Prints the address once requests are accepted.
pub fn serve(data: &Path, listen: SocketAddr) -> std::io::Result<()> {
    prepare(data)?;
    let server = Arc::new(Server { data: data.to_owned(), trackers: Mutex::default() });
    let router = Router::new().route("/{tracker}", post(handle)).layer(DefaultBodyLimit::max(LARGEST_REQUEST)).with_state(server);
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(async {
        let listener = tokio::net::TcpListener::bind(listen).await?;
        let address = listener.local_addr()?;
        if !address.ip().is_loopback() {
            println!("Traffic is not encrypted. Allow access only through a VPN or an HTTPS proxy.");
        }
        println!("Serving {} on http://{address}", data.display());
        std::io::stdout().flush()?;
        axum::serve(listener, router).with_graceful_shutdown(stopped()).await
    })
}

/// Waits for Ctrl-C or for SIGTERM, with which service managers stop a server. Ending normally lets SQLite put everything into the tracker files.
async fn stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut terminate) => tokio::select! {
            _ = terminate.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        },
        Err(_) => tokio::signal::ctrl_c().await.unwrap_or_default(),
    }
}

/// Adds a member or replaces the token of an existing one. Only the hash is stored.
pub fn add_member(data: &Path, name: &str) -> std::io::Result<String> {
    prepare(data)?;
    let token = format!("trk_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut members = members(data)?;
    members.insert(name.to_owned(), hash(&token));
    let partial = data.join(format!("members-{}.new", Uuid::new_v4().simple()));
    let mut file = fs::File::create(&partial)?;
    file.write_all(&serde_json::to_vec_pretty(&members)?)?;
    file.sync_all()?;
    fs::rename(partial, data.join("members.json"))?;
    Ok(token)
}

fn prepare(data: &Path) -> std::io::Result<()> {
    if !data.exists() {
        fs::create_dir_all(data)?;
        #[cfg(unix)]
        fs::set_permissions(data, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    }
    Ok(())
}

fn members(data: &Path) -> std::io::Result<BTreeMap<String, String>> {
    match fs::read(data.join("members.json")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error),
    }
}

fn hash(token: &str) -> String {
    Sha256::digest(token).iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn handle(State(server): State<Arc<Server>>, Segments(tracker): Segments<String>, headers: HeaderMap, body: Bytes) -> Response {
    // Storing waits for the disk, so it must not run on the threads that serve connections.
    match tokio::task::spawn_blocking(move || server.answer(&tracker, &headers, &body)).await {
        Ok(response) => response,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

impl Server {
    fn answer(&self, tracker: &str, headers: &HeaderMap, body: &[u8]) -> Response {
        let member = match self.member(headers) {
            Ok(Some(member)) => member,
            Ok(None) => return (StatusCode::UNAUTHORIZED, "unknown token").into_response(),
            Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "the list of members is not readable").into_response(),
        };
        let valid = !tracker.is_empty() && tracker.len() <= 64 && tracker.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !valid {
            return reply(&Err::<(), _>(Error::Denied("tracker names contain lower-case letters, digits and dashes only".into())));
        }
        let request: Request<Vec<Change>, Command, Revision> = match serde_json::from_slice(body) {
            Ok(request) => request,
            Err(error) => return (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
        };
        let sent = |command: Command| Command { summary: format!("{member}: {}", command.summary), ..command };
        let store = self
            .trackers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(tracker.to_owned())
            .or_insert_with(|| Arc::new(Local::at(self.data.join(format!("{tracker}.db")))))
            .clone();
        match request {
            Request::Create { records, command } => reply(&store.create(&records, &sent(command))),
            Request::Sync { since } => reply(&store.sync(since.as_ref())),
            Request::Commit { base, changes, command } => reply(&store.commit(&base, &changes, &sent(command))),
            Request::Republish { base, changes, command } => reply(&store.republish(&base, &changes, &sent(command))),
            Request::Removed => reply(&store.removed()),
            Request::Find { id } => reply(&store.find(&id)),
            Request::Compact => reply(&store.compact()),
            Request::PutFile { name, content } => {
                let content = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, content).unwrap_or_default();
                // Under a wrong name it would stand for something else in every issue.
                if content.len() > LARGEST_FILE || file_name(&content) != name {
                    return reply(&Err::<(), _>(Error::Denied("the file is too large or has arrived damaged".into())));
                }
                reply(&store.put_files(&[(name, content)], true))
            }
            Request::GetFile { name } => {
                let encode = |content: Vec<u8>| base64::Engine::encode(&base64::prelude::BASE64_STANDARD, content);
                reply(&store.get_files(&[name]).map(|mut found| found.pop().flatten().map(encode)))
            }
            Request::MissingFiles { names } => reply(&store.missing_files(&names)),
            Request::KeepFiles { base, names } => reply(&store.keep_files(&base, &names)),
        }
    }

    /// Reads the list each time, so replacing a token takes effect at once.
    fn member(&self, headers: &HeaderMap) -> std::io::Result<Option<String>> {
        let Some(token) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()?.strip_prefix("Bearer ")) else { return Ok(None) };
        let hash = hash(token);
        Ok(members(&self.data)?.into_iter().find(|(_, stored)| *stored == hash).map(|(name, _)| name))
    }
}

fn reply<T: Serialize>(result: &Result<T>) -> Response {
    match serde_json::to_vec(result) {
        Ok(body) => ([(header::CONTENT_TYPE, "application/json")], body).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
