//! Live check against a local L2J Mobius C4 (Scions of Destiny) server:
//! retail C4 login (clear Init + RSA + C4 static key) and the 18-byte KeyPacket.
//!
//! KILLER_C4_HOST (default 127.0.0.1), KILLER_C4_USER / KILLER_C4_PASS (default admin / admin).
//! cargo +1.95.0 test -p l2-net --test mobius_c4_live -- --ignored --nocapture
use l2_net::game::{GameCrypt, OP_AUTH_LOGIN_FAIL, auth_login, protocol_version, server_opcode_name};
use l2_net::transport::{GameConnection, authenticate};
use std::time::Duration;

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.into())
}

#[test]
#[ignore]
fn live_login_and_game_handshake() {
    let host = env("KILLER_C4_HOST", "127.0.0.1");
    let user = env("KILLER_C4_USER", "admin");
    let password = env("KILLER_C4_PASS", "admin");

    let auth = authenticate(&host, 2106, &user, &password, Duration::from_secs(10)).expect("login");
    eprintln!("PlayOk; game server {} advertised at {}", auth.server.id, auth.server.address());

    let mut game = GameConnection::connect(&format!("{host}:{}", auth.server.port), Duration::from_secs(10)).unwrap();
    game.send(protocol_version()).unwrap();
    let key = game.receive().unwrap();
    eprintln!("KeyPacket {} bytes: {:02x?}", key.len(), key);
    game.enable_crypt(GameCrypt::from_key_packet(&key).expect("KeyPacket"));
    game.send(auth_login(&user, &auth)).unwrap();
    let reply = game.receive().unwrap();
    eprintln!("after AuthLogin: {:#04x} {} ({} bytes)", reply[0], server_opcode_name(reply[0]).unwrap_or("?"), reply.len());
    assert_ne!(reply[0], OP_AUTH_LOGIN_FAIL);
}

#[test]
#[ignore]
fn live_enter_world_lists_npc_ids() {
    use l2_net::game::{OP_NPC_INFO, character_selected, enter_world, read_npc_info};
    let host = env("KILLER_C4_HOST", "127.0.0.1");
    let user = env("KILLER_C4_USER", "admin");
    let password = env("KILLER_C4_PASS", "admin");
    let auth = authenticate(&host, 2106, &user, &password, Duration::from_secs(10)).expect("login");
    let mut game = GameConnection::connect(&format!("{host}:{}", auth.server.port), Duration::from_secs(10)).unwrap();
    game.send(protocol_version()).unwrap();
    let key = game.receive().unwrap();
    game.enable_crypt(GameCrypt::from_key_packet(&key).expect("KeyPacket"));
    game.send(auth_login(&user, &auth)).unwrap();
    game.receive().unwrap();
    game.send(character_selected(0)).unwrap();
    let selected = game.receive().unwrap();
    eprintln!("after CharacterSelected: {:#04x} {}", selected[0], server_opcode_name(selected[0]).unwrap_or("?"));
    game.send(enter_world()).unwrap();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while std::time::Instant::now() < deadline {
        let Ok(Some(body)) = game.receive_timeout(Duration::from_secs(2)) else { break };
        *seen.entry(server_opcode_name(body[0]).unwrap_or("?").to_string()).or_default() += 1;
        if body[0] == OP_NPC_INFO {
            match read_npc_info(&body) {
                Ok(npc) => eprintln!("NpcInfo raw id {} -> npc_id {}  ({} bytes)", i32::from_le_bytes(body[5..9].try_into().unwrap()), npc.npc_id, body.len()),
                Err(e) => eprintln!("NpcInfo parse error {e:?} ({} bytes): {:02x?}", body.len(), &body[..body.len().min(48)]),
            }
        }
    }
    eprintln!("packets: {seen:?}");
}

#[test]
#[ignore]
fn live_move_round_trip() {
    use l2_net::game::{OP_MOVE_TO_LOCATION, character_selected, enter_world, move_backward_to_location};
    let host = env("KILLER_C4_HOST", "127.0.0.1");
    let user = env("KILLER_C4_USER", "admin");
    let password = env("KILLER_C4_PASS", "admin");
    let auth = authenticate(&host, 2106, &user, &password, Duration::from_secs(10)).expect("login");
    let mut game = GameConnection::connect(&format!("{host}:{}", auth.server.port), Duration::from_secs(10)).unwrap();
    game.send(protocol_version()).unwrap();
    let key = game.receive().unwrap();
    game.enable_crypt(GameCrypt::from_key_packet(&key).expect("KeyPacket"));
    game.send(auth_login(&user, &auth)).unwrap();
    game.receive().unwrap();
    game.send(character_selected(0)).unwrap();
    game.receive().unwrap();
    game.send(enter_world()).unwrap();
    while let Ok(Some(_)) = game.receive_timeout(Duration::from_millis(1500)) {}
    let origin = [45676, 45181, -3074];
    for step in 0..5 {
        let target = [origin[0] + 150 * (step % 2 * 2 - 1), origin[1], origin[2]];
        let sent = std::time::Instant::now();
        game.send(move_backward_to_location(target, origin)).unwrap();
        loop {
            let Ok(Some(body)) = game.receive_timeout(Duration::from_secs(3)) else { eprintln!("move {step}: no reply"); break };
            if body[0] == OP_MOVE_TO_LOCATION { eprintln!("move {step}: MoveToLocation after {:?}", sent.elapsed()); break }
        }
        std::thread::sleep(Duration::from_millis(1200));
    }
}
