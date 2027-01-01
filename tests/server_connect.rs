//! `kasl server connect` with nobody at the terminal, as a script, a container
//! or a continuous integration job runs it: the real program against a local
//! server that answers as kasl-server does.

use kasl::api::kasl_server::{AGENT_TOKEN_SECRET, AGENT_TOKEN_VARIABLE};
use kasl::libs::secret::Secret;
use serde_json::{Value, json};
use serial_test::serial;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "a-token-of-this-test";

fn sandbox() -> TempDir {
    let dir = TempDir::new().unwrap();
    // SAFETY: tests touching the env are #[serial]
    unsafe {
        std::env::set_var("HOME", dir.path());
        std::env::set_var("LOCALAPPDATA", dir.path());
    }
    dir
}

/// A kasl-server that knows one token.
async fn team_server() -> MockServer {
    let server = MockServer::start().await;
    let health = json!({ "status": "ok", "version": "0.39.0", "database": "ok" });
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_body_json(health))
        .mount(&server)
        .await;
    let identity = json!({ "user_name": "Ada", "agent_name": "build agent", "api_version": "v1", "server_version": "0.39.0" });
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/whoami"))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(identity))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/whoami"))
        .respond_with(ResponseTemplate::new(401))
        .with_priority(10)
        .mount(&server)
        .await;
    server
}

/// Runs kasl in the sandbox with `said` on stdin.
async fn run(dir: &Path, args: &[&str], environment: &[(&str, &str)], said: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kasl"));
    command.env("HOME", dir).env("LOCALAPPDATA", dir);
    for name in [AGENT_TOKEN_VARIABLE, "KASL_SERVER_URL"] {
        command.env_remove(name);
    }
    command.args(args).envs(environment.iter().copied());
    let said = said.to_string();
    // The server answers on this runtime, which waiting here would hold up.
    tokio::task::spawn_blocking(move || {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(said.as_bytes());
        child.wait_with_output().unwrap()
    })
    .await
    .unwrap()
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// What `kasl server status --json` says.
async fn status(dir: &Path, environment: &[(&str, &str)]) -> Value {
    let out = run(dir, &["server", "status", "--json"], environment, "").await;
    serde_json::from_slice(&out.stdout).unwrap_or_else(|error| panic!("{error}: {}", said(&out)))
}

/// Whether this machine has a keyring; a runner may not.
fn has_a_keyring() -> bool {
    let probe = Secret::new(".keyring_probe_secret", "");
    let works = probe.store("probe").is_ok() && probe.try_get_cached().as_deref() == Some("probe");
    let _ = probe.delete();
    works
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn a_token_piped_in_connects_and_is_kept_in_the_keyring() {
    let dir = sandbox();
    let server = team_server().await;
    let connect = ["server", "connect", "--url", &server.uri(), "--token-stdin"];
    let out = run(dir.path(), &connect, &[], &format!("{TOKEN}\r\n")).await;

    if !has_a_keyring() {
        // Nowhere to keep it, and no other run would have it.
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        assert_eq!(status(dir.path(), &[]).await["connected"], false);
        println!("SKIP: no keyring on this machine, the kept token is not looked at");
        return;
    }
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("Ada") && !said(&out).contains(TOKEN), "{}", said(&out));
    let now = status(dir.path(), &[]).await;
    let _ = Secret::new(AGENT_TOKEN_SECRET, "").delete();
    assert_eq!(
        (&now["connected"], &now["user"], &now["agent"]),
        (&json!(true), &json!("Ada"), &json!("build agent"))
    );
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn the_environment_connects_a_machine_with_or_without_a_keyring() {
    let dir = sandbox();
    let server = team_server().await;
    let url = server.uri();
    let environment = [("KASL_SERVER_URL", url.as_str()), (AGENT_TOKEN_VARIABLE, TOKEN)];
    let out = run(dir.path(), &["server", "connect"], &environment, "").await;
    assert!(out.status.success(), "{}", said(&out));
    assert!(!said(&out).contains(TOKEN), "{}", said(&out));
    if !has_a_keyring() {
        assert!(said(&out).contains(AGENT_TOKEN_VARIABLE), "it says where the token is now: {}", said(&out));
    }

    // What the keyring holds, if anything, is out of the way: the run is given
    // the token, and that is enough.
    let _ = Secret::new(AGENT_TOKEN_SECRET, "").delete();
    assert_eq!(status(dir.path(), &environment).await["user"], "Ada");
    assert_eq!(status(dir.path(), &[]).await["token"], false);
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn a_machine_that_is_not_connected_says_why_and_exits_with_1() {
    let dir = sandbox();
    let server = team_server().await;
    let url = server.uri();
    let to = ["server", "connect", "--url", &url];
    let piped = ["server", "connect", "--url", &url, "--token-stdin"];
    for (args, environment, typed, why) in [
        (&to[..], &[][..], "", "--token-stdin"),
        (&piped[..], &[][..], "\n", "No token"),
        (&piped[..], &[][..], "another token", "rejected this token"),
        (&to[..], &[(AGENT_TOKEN_VARIABLE, "another token")][..], "", "rejected this token"),
        (&["server", "connect"][..], &[(AGENT_TOKEN_VARIABLE, TOKEN)][..], "", "--url"),
    ] {
        let out = run(dir.path(), args, environment, typed).await;
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", said(&out));
        assert!(said(&out).contains(why), "{args:?}: {}", said(&out));
        assert_eq!(status(dir.path(), &[]).await["connected"], false, "{args:?} left a connection behind");
    }
}
