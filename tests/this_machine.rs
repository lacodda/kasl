//! What is said to a service on this machine does not pass a proxy.
//!
//! `HTTP_PROXY` is a common thing to have set, and a client that follows it
//! hands the proxy every plain-HTTP request whole: the password or the token
//! with it, to a service one process away.

use kasl::api::jira::Jira;
use kasl::api::kasl_server::{KaslServer, is_readable_on_the_way};
use kasl::api::si::Si;
use kasl::api::{JiraConfig, Session, SiConfig, on_this_machine};
use kasl::libs::config::KaslServerConfig;
use serial_test::serial;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn listening() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(200)).mount(&server).await;
    server
}

async fn heard(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

/// Asks each of the services at `address` for something, whatever comes of it.
async fn ask_all(address: &str) {
    let server = KaslServerConfig {
        url: address.to_string(),
        ca_certificate: None,
        pulse: false,
        send_days_from: None,
    };
    let _ = KaslServer::new(&server).unwrap().health().await;

    let mut jira = Jira::new(&JiraConfig {
        login: "employee".to_string(),
        api_url: address.to_string(),
    });
    jira.set_credentials("not a real one").unwrap();
    let _ = jira.login().await;

    let mut si = Si::new(&SiConfig {
        login: "employee".to_string(),
        auth_url: address.to_string(),
        api_url: address.to_string(),
    });
    si.set_credentials("not a real one").unwrap();
    let _ = si.login().await;
}

#[tokio::test]
#[serial]
async fn a_proxy_is_not_asked_to_pass_a_word_to_this_machine() {
    let (proxy, service) = (listening().await, listening().await);
    // SAFETY: tests touching the env are #[serial]
    unsafe {
        for name in ["NO_PROXY", "no_proxy", "http_proxy", "ALL_PROXY", "all_proxy"] {
            std::env::remove_var(name);
        }
        std::env::set_var("HTTP_PROXY", proxy.uri());
    }

    ask_all(&service.uri()).await;
    assert_eq!((heard(&proxy).await, heard(&service).await), (0, 3));

    // Anywhere else it is how the network is laid out, and is followed.
    ask_all("http://service.example.com").await;
    assert_eq!((heard(&proxy).await, heard(&service).await), (3, 3));
    // SAFETY: as above
    unsafe { std::env::remove_var("HTTP_PROXY") };
}

#[test]
fn this_machine_is_known_by_all_its_names() {
    for here in [
        "http://localhost:8080",
        "http://LOCALHOST",
        "https://kasl.localhost/",
        "http://127.0.0.1:9",
        "http://127.8.8.8",
        "http://[::1]:8080",
    ] {
        assert!(on_this_machine(here), "{here}");
        assert!(!is_readable_on_the_way(here), "{here}");
    }
    for elsewhere in ["http://notlocalhost", "http://localhost.example.com", "http://192.0.2.1", "http://kasl:8080"] {
        assert!(!on_this_machine(elsewhere), "{elsewhere}");
        assert!(is_readable_on_the_way(elsewhere), "{elsewhere}");
    }
    assert!(is_readable_on_the_way("HTTP://kasl.example.com"));
    assert!(!is_readable_on_the_way("https://kasl.example.com"));
    assert!(!on_this_machine("not an address"));
}
