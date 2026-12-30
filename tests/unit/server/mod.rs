use std::{
    net::Ipv4Addr,
    time::{Duration, Instant},
};

use axum::http::{header::ORIGIN, HeaderMap, HeaderValue};
use english_hat::domain::PlayerId;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use crate::origin::AllowedOrigins;

use super::{
    protocol::Input,
    registry::Registry,
    room::{Attachment, CloseCause, PeerLink, Room, RoomEvent},
};

#[test]
fn localhost_is_an_alias_only_for_default_loopback_origins() {
    let bind = "127.0.0.1:3000".parse().unwrap();
    let local = AllowedOrigins::new(bind, None);
    let public = AllowedOrigins::new(bind, Some("https://hat.example".to_owned()));
    let network = AllowedOrigins::new("0.0.0.0:3000".parse().unwrap(), None);
    let mut headers = HeaderMap::new();
    assert!(!local.allows(&headers));

    for allowed in ["http://127.0.0.1:3000", "http://localhost:3000"] {
        headers.insert(ORIGIN, HeaderValue::from_static(allowed));
        assert!(local.allows(&headers));
        assert!(!public.allows(&headers));
        assert!(!network.allows(&headers));
    }
    for rejected in [
        "http://localhost:3001",
        "http://localhost.example:3000",
        "null",
    ] {
        headers.insert(ORIGIN, HeaderValue::from_static(rejected));
        assert!(!local.allows(&headers));
    }
    headers.insert(ORIGIN, HeaderValue::from_static("https://hat.example"));
    assert!(public.allows(&headers));
}

fn peer(
    generation: u64,
    capacity: usize,
) -> (
    PeerLink,
    mpsc::Receiver<Value>,
    oneshot::Receiver<CloseCause>,
) {
    let (out, frames) = mpsc::channel(capacity);
    let (close, closed) = oneshot::channel();
    (
        PeerLink {
            generation,
            out,
            close,
        },
        frames,
        closed,
    )
}

#[tokio::test]
async fn a_full_writer_queue_disconnects_only_the_slow_member() {
    let (teacher, mut frames, replaced) = peer(1, 16);
    let room = Room::new(
        "s-test".to_owned(),
        "ABCDEF".to_owned(),
        "Teacher",
        "create",
        teacher,
        [].into(),
    )
    .unwrap_or_else(|error| panic!("{}", error.0));
    let (sender, receiver) = mpsc::channel(16);
    let task = tokio::spawn(room.run(receiver, Registry::default()));
    assert_eq!(frames.recv().await.unwrap()["type"], "session_welcome");
    assert_eq!(frames.recv().await.unwrap()["type"], "snapshot");
    let (slow, _unread, disconnect) = peer(2, 1);
    let (reply, result) = oneshot::channel();

    assert!(sender
        .send(RoomEvent::Attach {
            request: "join".to_owned(),
            link: slow,
            attachment: Attachment::Join("Slow".to_owned()),
            reply,
        })
        .await
        .is_ok());
    assert!(result.await.unwrap().is_ok());
    assert!(matches!(disconnect.await, Ok(CloseCause::Disconnect)));
    let mut snapshots = frames.recv().await;
    let state = loop {
        let frame = snapshots.unwrap();
        if frame["payload"]["session"]["members"][1]["connected"] == false {
            break frame;
        }
        snapshots = frames.recv().await;
    };
    assert_eq!(state["payload"]["session"]["members"][0]["connected"], true);
    drop(sender);
    task.await.unwrap();
    assert!(replaced.await.is_err());
}

#[tokio::test(start_paused = true)]
async fn room_expires_after_two_hours_without_connections() {
    let registry = Registry::default();
    let (teacher, mut frames, _replaced) = peer(1, 16);
    let binding = registry
        .attach(
            Input::CreateSession(super::protocol::Name {
                name: "Teacher".to_owned(),
            }),
            "create".to_owned(),
            teacher,
        )
        .await
        .unwrap_or_else(|error| panic!("{}", error.0));
    let welcome = frames.recv().await.unwrap();
    let code = welcome["payload"]["code"].as_str().unwrap().to_owned();
    assert_eq!(frames.recv().await.unwrap()["type"], "snapshot");
    assert!(binding
        .room
        .send(RoomEvent::Disconnect {
            player: PlayerId(0),
            generation: 1
        })
        .await
        .is_ok());
    assert!(frames.recv().await.is_none());

    tokio::time::advance(Duration::from_secs(2 * 60 * 60 - 1)).await;
    assert!(!binding.room.is_closed());
    tokio::time::advance(Duration::from_secs(1)).await;
    binding.room.closed().await;

    let (new_link, _frames, _replaced) = peer(2, 16);
    let result = registry
        .attach(
            Input::JoinSession(super::protocol::Join {
                name: "New".to_owned(),
                code,
            }),
            "join".to_owned(),
            new_link,
        )
        .await;
    assert!(matches!(result, Err(error) if error.0 == "SESSION_NOT_FOUND"));
}

#[tokio::test]
async fn admission_budget_is_scoped_to_each_peer_and_resets() {
    let registry = Registry::default();
    let ip = Ipv4Addr::LOCALHOST.into();
    let now = Instant::now();
    for _ in 0..60 {
        assert!(registry.admit(ip, now).await);
    }
    assert!(!registry.admit(ip, now).await);
    assert!(
        registry
            .admit(Ipv4Addr::new(127, 0, 0, 2).into(), now)
            .await
    );
    assert!(registry.admit(ip, now + Duration::from_secs(60)).await);
}

#[test]
fn proxy_client_ip_requires_opt_in_and_one_valid_address() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    let peer = IpAddr::V4(Ipv4Addr::new(172, 18, 0, 1));
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-the-hat-client-ip", "::1".parse().unwrap());
    assert_eq!(super::ws::client_ip(peer, &headers, false), peer);
    assert_eq!(
        super::ws::client_ip(peer, &headers, true),
        IpAddr::V6(Ipv6Addr::LOCALHOST)
    );
    headers.append("x-the-hat-client-ip", "192.0.2.1".parse().unwrap());
    assert_eq!(super::ws::client_ip(peer, &headers, true), peer);
    headers.insert(
        "x-the-hat-client-ip",
        "192.0.2.1, 192.0.2.2".parse().unwrap(),
    );
    assert_eq!(super::ws::client_ip(peer, &headers, true), peer);
}

#[test]
fn built_in_dictionary_word_values_are_unique() {
    let dictionary: serde_json::Value =
        serde_json::from_str(include_str!("../../../assets/dictionaries/pilot.json")).unwrap();
    let cards = dictionary["cards"].as_array().unwrap();
    let mut words = std::collections::HashSet::new();
    for card in cards {
        let word = card["word"].as_str().unwrap();
        assert!(words.insert(word), "duplicate dictionary word: {word:?}");
    }
}

#[test]
fn built_in_dictionary_covers_every_level_and_mode_and_rejects_invalid_files() {
    use english_hat::{
        domain::eligible_card_count,
        vocabulary::{Level, Mode, Source, Topic, WordOptions},
    };
    let cards = super::dictionary::built_in().unwrap();
    for &level in Level::ALL {
        for &mode in Mode::ALL {
            let options = WordOptions {
                mode,
                source: Source::BuiltIn,
                levels: vec![level],
                include_unleveled: false,
                topics: vec![],
            };
            assert!(
                eligible_card_count(&cards, &options) > 0,
                "{level:?} {mode:?}"
            );
        }
    }
    for &topic in Topic::ALL {
        assert!(cards
            .iter()
            .any(|card| card.details().topics.contains(&topic)));
    }
    for invalid in [
        r#"{"schema_version":2,"language":"en","cards":[{"id":"en-test","word":"test","level":"A1","kind":"word","topics":[]}]}"#,
        r#"{"schema_version":1,"language":"en","cards":[{"id":"en-test","word":"test","kind":"word","topics":[]}]}"#,
        r#"{"schema_version":1,"language":"en","cards":[{"id":"en-test","word":"test","level":"A1","kind":"word","topics":["missing"]}]}"#,
        r#"{"schema_version":1,"language":"en","cards":[{"id":"en-test","word":"test","level":"A1","kind":"word","topics":[]},{"id":"en-test","word":"other","level":"A1","kind":"word","topics":[]}]}"#,
    ] {
        assert!(super::dictionary::load(invalid).is_err());
    }
}
