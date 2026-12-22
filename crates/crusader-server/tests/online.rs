//! A whole networked game on loopback: a hosted battle with a self-signed certificate, found by
//! the query, joined over WebTransport with the pinned hash, played, and mirrored by the client.

use std::time::{Duration, Instant};

use crusader_server::client::{Connection, NetEvent, Trust};
use crusader_server::host::Rules;
use crusader_server::query;
use crusader_server::serve::{Identity, LocalServer, ServerConfig};
use crusader_sim::Battle;
use crusader_sim::maps::MapId;
use crusader_sim::soldier::{Class, Controls};
use crusader_sim::wire::{Input, apply_snapshot, encode_input, peek};

#[test]
fn join_a_hosted_battle_over_webtransport() {
    let port = 47_000 + (std::process::id() % 2000) as u16 * 2;
    let dir = std::env::temp_dir().join(format!("crusader-online-{}", std::process::id()));
    let server = LocalServer::start(ServerConfig {
        name: "Test of arms".into(),
        port,
        bind_ip: Some([127, 0, 0, 1].into()),
        rules: Rules {
            maps: vec![MapId::Montgisard],
            army_size: 8,
            difficulty: 0.3,
            seed: 5,
            ..Rules::default()
        },
        identity: Identity::SelfSigned { dir: dir.clone() },
    })
    .expect("the server starts");
    let hash = server.ready.certificate_hash.expect("self-signed");

    // The query finds it and tells how to join.
    let found = query::ask(
        &[query::target_of(&format!("127.0.0.1:{port}")).unwrap()],
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let f = &found[0];
    assert_eq!(f.info.name, "Test of arms");
    assert_eq!(f.info.map, MapId::Montgisard);
    assert_eq!(f.info.certificate_hash, Some(hash));
    assert_eq!(f.url(), server.local_url());

    let mut conn = Connection::open(f.url(), Trust::Pinned(hash));
    let mut me = None;
    let mut mirror: Option<Battle> = None;
    let mut deployed_at = None;
    let start = Instant::now();
    let mut input = Input {
        name: "Balian".into(),
        spawn: Some((Class::Knight, 0)),
        ..Input::default()
    };
    while start.elapsed() < Duration::from_secs(20) {
        for e in conn.poll() {
            match e {
                NetEvent::Welcome { player_id } => me = Some(player_id),
                NetEvent::Snapshot(bytes) => {
                    let (_, info) = peek(&bytes).unwrap();
                    let b = mirror.get_or_insert_with(|| Battle::new(info.config()));
                    apply_snapshot(b, &bytes, me).unwrap();
                }
                NetEvent::Reconnecting(why) | NetEvent::Closed(why) => panic!("{why}"),
            }
        }
        if let (Some(b), Some(_)) = (&mirror, me) {
            let s = b.player();
            if s.vitals.alive && s.role.is_player {
                let at = *deployed_at.get_or_insert(s.motion.pos);
                input.controls = Controls {
                    movement: glam::Vec2::Y,
                    yaw: s.motion.yaw,
                    ..Controls::default()
                };
                if (s.motion.pos - at).length() > 2.0 {
                    assert_eq!(s.persona.name, "Balian");
                    assert_eq!(s.role.class, Class::Knight);
                    return;
                }
            }
        }
        conn.send(&encode_input(&input));
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!(
        "did not play: welcome {me:?}, mirror {}, deployed {deployed_at:?}",
        mirror.is_some()
    );
}
