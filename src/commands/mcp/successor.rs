//! The program that took the place of this one while the server was at work.
//!
//! A server lives as long as the conversation that started it, for days when
//! it is left open, and an update puts a new program on the disk under it. The
//! old one went on reading a database the new one had migrated, by the schema
//! and the rules it was built with.
//!
//! So each call is answered by the program that is installed when it comes:
//! once it is another than this one, the call is handed to it, a process a
//! call (docs/adr/0035-the-mcp-server-answers-by-the-program-installed.md).
//! The line's other servers do the same, and the shared crate will take it
//! over: nothing here is kasl's own but the command's name.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use lacodda_mcp::{Answer, PROTOCOL_VERSIONS};
use serde_json::{Map, Value, json};

/// How many times a program that does not start is tried, and how long after:
/// it may be half way to its place.
const TRIES: u32 = 5;
const BETWEEN_TRIES: Duration = Duration::from_millis(300);

/// The program file this process was started from, as it was then.
pub(super) struct Program {
    path: PathBuf,
    was: Stamp,
}

/// What tells one file from another that took its name.
#[derive(PartialEq, Eq, Clone, Copy)]
struct Stamp {
    length: u64,
    written: Option<SystemTime>,
}

impl Stamp {
    fn of(path: &Path) -> Option<Stamp> {
        let file = std::fs::metadata(path).ok()?;
        Some(Stamp {
            length: file.len(),
            written: file.modified().ok(),
        })
    }
}

impl Program {
    /// This one. Its place is asked for now: on Linux a program whose file was
    /// replaced no longer knows where it was.
    pub(super) fn running() -> Option<Program> {
        let path = std::env::current_exe().ok()?;
        let was = Stamp::of(&path)?;
        Some(Program { path, was })
    }

    /// Whether another program lies in its place. One that was only taken away
    /// has no successor, and this one goes on.
    pub(super) fn is_replaced(&self) -> bool {
        Stamp::of(&self.path).is_some_and(|is| is != self.was)
    }

    /// Calls a tool of the new program, and gives back what it said, whole
    /// answer or refusal.
    pub(super) fn call(&self, name: &str, arguments: &Map<String, Value>) -> Result<Answer, String> {
        let opening = json!({
            "protocolVersion": PROTOCOL_VERSIONS[1],
            "capabilities": {},
            "clientInfo": { "name": "kasl", "version": env!("CARGO_PKG_VERSION") },
        });
        let said = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": opening }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
        ];
        let said: String = said.iter().map(|message| format!("{message}\n")).collect();

        let mut child = self.start().map_err(|error| {
            format!(
                "kasl was updated while this conversation was going on, and the new program at {} does not start ({error}). \
                 Ask again in a moment, or start the session's server again",
                self.path.display()
            )
        })?;
        if let Some(mut stdin) = child.stdin.take() {
            // One that ends without reading says so by its answer.
            let _ = stdin.write_all(said.as_bytes());
        }
        let out = child.wait_with_output().map(|out| out.stdout).unwrap_or_default();
        let answer = String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|message| message["id"] == json!(2));
        let Some(mut answer) = answer else {
            return Err(format!(
                "kasl was updated while this conversation was going on, and the new program at {} went without an answer. \
                 Look whether it was done before asking again; the session's server started again is the new one",
                self.path.display()
            ));
        };
        if let Some(error) = answer.get("error") {
            let why = error["message"].as_str().unwrap_or("no reason given");
            return Err(format!("the kasl installed since this server started refused the call: {why}"));
        }
        let result = answer["result"].take();
        let parts = result["content"].as_array().into_iter().flatten();
        let text = parts.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n");
        match result.get("structuredContent") {
            _ if result["isError"] == json!(true) => Err(text),
            Some(document) => Ok(Answer::Document(document.clone())),
            None => Ok(Answer::Text(text)),
        }
    }

    fn start(&self) -> std::io::Result<std::process::Child> {
        let mut command = Command::new(&self.path);
        command.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped());
        // Asked by a server that has no console, it would open one of its own.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut tried = 1;
        loop {
            match command.spawn() {
                Err(_) if tried < TRIES => {
                    tried += 1;
                    std::thread::sleep(BETWEEN_TRIES);
                }
                started => return started,
            }
        }
    }
}
