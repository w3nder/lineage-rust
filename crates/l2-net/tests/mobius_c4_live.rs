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

/// The server's view of the bot: what it last said about our position, the monsters around us, our skills.
#[derive(Default)]
struct Bot {
    me: i32,
    position: [i32; 3],
    monsters: std::collections::HashMap<i32, (i32, [i32; 3])>,
    skills: Vec<l2_net::game::SkillEntry>,
    dead: std::collections::HashSet<i32>,
    casts: Vec<i32>,
    hits: usize,
    system_messages: Vec<i32>,
    opcodes: std::collections::BTreeMap<String, usize>,
    /// Every packet received, for KILLER_BOT_DUMP (u32 little-endian length, then the body).
    dump: Vec<u8>,
}

impl Bot {
    fn absorb(&mut self, body: &[u8]) {
        use l2_net::game::*;
        *self.opcodes.entry(server_opcode_name(body[0]).unwrap_or("?").to_string()).or_default() += 1;
        self.dump.extend_from_slice(&(body.len() as u32).to_le_bytes());
        self.dump.extend_from_slice(body);
        match body[0] {
            OP_TELEPORT_TO_LOCATION => {
                if let Ok(t) = read_teleport_to_location(body)
                    && t.target_id == self.me
                {
                    self.position = [t.x, t.y, t.z];
                }
            }
            OP_USER_INFO => {
                if let Ok(info) = read_user_info_head(body) {
                    self.me = info.object_id;
                    self.position = [info.x, info.y, info.z];
                }
            }
            OP_NPC_INFO => {
                if let Ok(npc) = read_npc_info(body)
                    && npc.attackable
                {
                    self.monsters.insert(npc.object_id, (npc.npc_id, [npc.x, npc.y, npc.z]));
                }
            }
            OP_DELETE_OBJECT => {
                if let Ok(deleted) = read_delete_object(body) {
                    self.monsters.remove(&deleted.object_id);
                }
            }
            OP_MOVE_TO_LOCATION => {
                if let Ok(m) = read_move_to_location(body) {
                    if m.object_id == self.me {
                        self.position = [m.to_x, m.to_y, m.to_z];
                    } else if let Some(monster) = self.monsters.get_mut(&m.object_id) {
                        monster.1 = [m.to_x, m.to_y, m.to_z];
                    }
                }
            }
            OP_STOP_MOVE => {
                if let Ok(m) = read_stop_move(body)
                    && m.object_id == self.me
                {
                    self.position = [m.x, m.y, m.z];
                }
            }
            OP_VALIDATE_LOCATION => {
                if let Ok(m) = read_validate_location(body)
                    && m.object_id == self.me
                {
                    self.position = [m.x, m.y, m.z];
                }
            }
            OP_DIE => {
                if let Ok(die) = read_die(body) {
                    self.dead.insert(die.object_id);
                }
            }
            OP_ATTACK => {
                if let Ok(attack) = read_attack(body)
                    && attack.attacker_id == self.me
                {
                    self.hits += attack.hits.len();
                    self.position = [attack.x, attack.y, attack.z];
                }
            }
            OP_MAGIC_SKILL_USE => {
                if let Ok(cast) = read_magic_skill_use(body)
                    && cast.caster_id == self.me
                {
                    self.casts.push(cast.skill_id);
                }
            }
            OP_SKILL_LIST => {
                if let Ok(list) = read_skill_list(body) {
                    self.skills = list.skills;
                }
            }
            OP_SYSTEM_MESSAGE => {
                if let Ok(message) = read_system_message(body) {
                    self.system_messages.push(message.id);
                }
            }
            _ => {}
        }
    }

    /// Reads packets for `duration` (or until `done` holds), feeding each to `absorb`.
    fn pump(&mut self, game: &mut GameConnection, duration: Duration, mut done: impl FnMut(&Bot) -> bool) -> bool {
        let deadline = std::time::Instant::now() + duration;
        while std::time::Instant::now() < deadline {
            if done(self) {
                return true;
            }
            match game.receive_timeout(Duration::from_millis(250)) {
                Ok(Some(body)) if !body.is_empty() => self.absorb(&body),
                Ok(_) => {}
                Err(e) => panic!("game connection: {e}"),
            }
        }
        done(self)
    }
}

fn distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    let d = |i: usize| f64::from(a[i] - b[i]);
    (d(0) * d(0) + d(1) * d(1)).sqrt()
}

/// Logs in and returns the game connection at the character list.
fn to_character_list(host: &str, user: &str, password: &str) -> (GameConnection, Vec<l2_net::game::CharSelectEntry>) {
    use l2_net::game::{OP_CHAR_SELECT_INFO, read_char_select_info};
    let auth = authenticate(host, 2106, user, password, Duration::from_secs(10)).expect("login");
    let mut game = GameConnection::connect(&format!("{host}:{}", auth.server.port), Duration::from_secs(10)).unwrap();
    game.send(protocol_version()).unwrap();
    let key = game.receive().unwrap();
    game.enable_crypt(GameCrypt::from_key_packet(&key).expect("KeyPacket"));
    game.send(auth_login(user, &auth)).unwrap();
    let list = game.receive().unwrap();
    assert_eq!(list[0], OP_CHAR_SELECT_INFO, "expected CharSelectInfo, got {:#04x}", list[0]);
    (game, read_char_select_info(&list).expect("CharSelectInfo"))
}

/// Sizes of the C4 server's error logs, to report what a run added to them.
fn server_error_logs() -> Vec<(std::path::PathBuf, u64)> {
    let dir = std::path::PathBuf::from(env("HOME", "")).join("l2-server/dist-c4/game/log");
    let Ok(entries) = std::fs::read_dir(&dir) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("error"))
        .map(|e| (e.path(), e.metadata().map(|m| m.len()).unwrap_or(0)))
        .collect()
}

fn new_server_errors(before: &[(std::path::PathBuf, u64)]) -> Vec<String> {
    let mut lines = Vec::new();
    for (path, len) in server_error_logs() {
        let start = before.iter().find(|(p, _)| *p == path).map_or(0, |(_, l)| *l);
        if len > start
            && let Ok(bytes) = std::fs::read(&path)
        {
            let added = String::from_utf8_lossy(&bytes[start as usize..]).to_string();
            lines.extend(added.lines().map(|l| format!("{}: {l}", path.file_name().unwrap().to_string_lossy())));
        }
    }
    lines
}

/// Creates a Human Mystic named `Bot<time>` and returns its name and slot.
fn create_mystic(game: &mut GameConnection, user: &str, before: usize) -> (String, i32) {
    use l2_net::game::*;
    let name = format!("Bot{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() % 1_000_000);
    game.send(new_character()).unwrap();
    let _templates = game.receive().unwrap();
    let stats = NewCharacter { name: name.clone(), race: 0, sex: 0, class_id: 10, int_: 41, str_: 22, con: 27, men: 39, dex: 21, wit: 20, hair_style: 0, hair_color: 0, face: 0 };
    game.send(character_create(&stats)).unwrap();
    // Mobius sends the new CharSelectInfo before CharCreateOk.
    let (mut created, mut ok) = (None, false);
    while created.is_none() || !ok {
        let body = game.receive_timeout(Duration::from_secs(5)).unwrap().expect("no reply to CharacterCreate");
        match body[0] {
            OP_CHAR_CREATE_OK => {
                ok = true;
                eprintln!("created {name} (account {user}, {} characters before)", before);
            }
            OP_CHAR_CREATE_FAIL => panic!("CharCreateFail {:02x?}", body),
            OP_CHAR_SELECT_INFO => created = Some(read_char_select_info(&body).unwrap()),
            other => eprintln!("lobby: {other:#04x} {}", server_opcode_name(other).unwrap_or("?")),
        }
    }
    let list = created.expect("CharSelectInfo after CharCreateOk");
    let slot = list.iter().position(|c| c.name == name).expect("new character listed") as i32;
    (name, slot)
}

/// A test bot: a fresh character enters the world, walks, kills the nearest monster, casts a skill, logs out, logs
/// back in and checks the server kept its position. New lines in the server's error logs fail the run.
/// KILLER_BOT_USER (default `overnightbot`) is the account; any name works on first login (AutoCreateAccounts).
/// cargo +1.95.0 test -p l2-net --test mobius_c4_live live_bot_round -- --ignored --nocapture --test-threads=1
#[test]
#[ignore]
fn live_bot_round() {
    use l2_net::game::*;
    let host = env("KILLER_C4_HOST", "127.0.0.1");
    let user = env("KILLER_BOT_USER", "overnightbot");
    let password = env("KILLER_BOT_PASS", "overnightbot");
    let errors_before = server_error_logs();

    // 1. A fresh Human Mystic (race 0, class 10): it starts with an attack spell (Wind Strike) and Self Heal. An account
    // holds 7 characters and deleting one takes DeleteCharAfterDays (7), so a full account reuses its first character.
    let (mut game, list) = to_character_list(&host, &user, &password);
    let (name, slot) = if list.len() >= 7 {
        eprintln!("account {user} is full; reusing {}", list[0].name);
        (list[0].name.clone(), 0)
    } else {
        create_mystic(&mut game, &user, list.len())
    };

    // 2. Enter the world.
    game.send(character_selected(slot)).unwrap();
    let selected = game.receive().unwrap();
    assert_eq!(server_opcode_name(selected[0]), Some("CharSelected"), "{:#04x}", selected[0]);
    game.send(enter_world()).unwrap();
    let mut bot = Bot::default();
    assert!(bot.pump(&mut game, Duration::from_secs(10), |b| b.me != 0 && !b.skills.is_empty()), "no UserInfo/SkillList after EnterWorld");
    bot.pump(&mut game, Duration::from_secs(2), |_| false);
    if bot.dead.contains(&bot.me) {
        // A reused character that died in an earlier run comes back dead: restart in the village (point 0).
        eprintln!("{name} is dead; restarting in the village");
        game.send(request_restart_point(0)).unwrap();
        bot.dead.remove(&bot.me);
        bot.pump(&mut game, Duration::from_secs(5), |b| b.opcodes.contains_key("Revive"));
        game.send(appearing()).unwrap();
        bot.pump(&mut game, Duration::from_secs(3), |_| false);
    }
    let spawn = bot.position;
    eprintln!("in world as {} at {spawn:?}; {} monsters known; skills {:?}", bot.me, bot.monsters.len(), bot.skills.iter().map(|s| (s.id, s.level, s.passive)).collect::<Vec<_>>());

    // 3. Walk 300 units east and wait until the server says we arrived.
    let target = [spawn[0] + 300, spawn[1], spawn[2]];
    game.send(move_backward_to_location(target, spawn)).unwrap();
    bot.pump(&mut game, Duration::from_secs(6), |b| distance(b.position, target) < 30.0);
    eprintln!("walked to {:?} (asked {target:?})", bot.position);
    assert!(distance(bot.position, spawn) > 100.0, "the server did not move us");

    // 4. Kill the nearest monster: Action selects it, a second Action on the selected target attacks; the server runs
    // to it and keeps hitting. A level 1 mystic loses a melee fight with a Gremlin, so after two swings it finishes
    // with Wind Strike (1177).
    let mut killed = None;
    for _attempt in 0..3 {
        let here = bot.position;
        let Some((&object_id, &(npc_id, at))) = bot.monsters.iter().filter(|(id, _)| !bot.dead.contains(id)).min_by(|a, b| distance(a.1.1, here).total_cmp(&distance(b.1.1, here))) else {
            break;
        };
        eprintln!("attacking monster {object_id} (npc {npc_id}) {:.0} units away", distance(at, here));
        game.send(action(object_id, bot.position, false)).unwrap();
        bot.pump(&mut game, Duration::from_millis(800), |_| false);
        game.send(action(object_id, bot.position, false)).unwrap();
        let started = std::time::Instant::now();
        // A real client reports its position about once a second and clicks again when the swings stop.
        let (mut hits, mut stalled) = (bot.hits, std::time::Instant::now());
        let (swings, mut last_spell) = (bot.hits, std::time::Instant::now() - Duration::from_secs(10));
        while started.elapsed() < Duration::from_secs(60) && !bot.dead.contains(&object_id) && bot.monsters.contains_key(&object_id) {
            bot.pump(&mut game, Duration::from_millis(1000), |b| b.dead.contains(&object_id));
            game.send(validate_position(bot.position, 0)).unwrap();
            if bot.hits >= swings + 2 && last_spell.elapsed() > Duration::from_secs(4) && bot.skills.iter().any(|s| s.id == 1177) {
                game.send(request_magic_skill_use(1177, false, false)).unwrap();
                last_spell = std::time::Instant::now();
            }
            if bot.hits != hits {
                (hits, stalled) = (bot.hits, std::time::Instant::now());
            } else if stalled.elapsed() > Duration::from_secs(5) && !bot.dead.contains(&object_id) {
                if bot.dead.contains(&bot.me) {
                    break;
                }
                eprintln!("  no swing for 5 s ({} hits so far); clicking again", bot.hits);
                game.send(action(object_id, bot.position, false)).unwrap();
                stalled = std::time::Instant::now();
            }
        }
        if bot.dead.contains(&object_id) {
            killed = Some((npc_id, started.elapsed()));
            break;
        }
        assert!(!bot.dead.contains(&bot.me), "the bot died fighting npc {npc_id} after {} hits; system messages {:?}", bot.hits, bot.system_messages);
        eprintln!("monster {object_id} not dead after {:?} ({} hits); trying another; system messages {:?}", started.elapsed(), bot.hits, bot.system_messages);
        bot.monsters.remove(&object_id);
    }
    let (npc_id, took) = killed.expect("no monster died");
    eprintln!("killed npc {npc_id} in {took:?} with {} melee hits and casts {:?}", bot.hits, bot.casts);
    assert!(bot.hits > 0, "no Attack packet for our swings");

    // 5. Cast a skill (any active one), wait until the server is quiet and we stand still.
    if let Some(skill) = bot.skills.iter().find(|s| !s.passive).map(|s| s.id) {
        let casts = bot.casts.len();
        game.send(request_magic_skill_use(skill, false, false)).unwrap();
        bot.pump(&mut game, Duration::from_secs(5), |b| b.casts.len() > casts);
        eprintln!("cast {skill} -> server MagicSkillUse {:?}", &bot.casts[casts..]);
    }
    bot.pump(&mut game, Duration::from_secs(3), |_| false);
    let before_logout = bot.position;

    // 6. Log out, back in, and compare the stored position.
    game.send(logout()).unwrap();
    bot.pump(&mut game, Duration::from_secs(3), |b| b.opcodes.contains_key("LeaveWorld") || b.opcodes.contains_key("LogOutOk"));
    drop(game);
    std::thread::sleep(Duration::from_secs(3));
    // Mobius C4's CharSelectInfo writes 0 for x, y and z, so the stored position is read from UserInfo after
    // entering the world again.
    let (mut game, list) = to_character_list(&host, &user, &password);
    let slot = list.iter().position(|c| c.name == name).expect("character still listed") as i32;
    game.send(character_selected(slot)).unwrap();
    game.receive().unwrap();
    game.send(enter_world()).unwrap();
    let mut again = Bot::default();
    assert!(again.pump(&mut game, Duration::from_secs(10), |b| b.me != 0), "no UserInfo on the second EnterWorld");
    let stored = again.position;
    game.send(logout()).unwrap();
    again.pump(&mut game, Duration::from_secs(2), |b| b.opcodes.contains_key("LeaveWorld"));
    drop(game);
    eprintln!("position before logout {before_logout:?}, stored {stored:?} ({:.0} apart)", distance(before_logout, stored));
    eprintln!("packets seen: {:?}", bot.opcodes);
    if let Ok(path) = std::env::var("KILLER_BOT_DUMP") {
        std::fs::write(&path, [bot.dump.as_slice(), again.dump.as_slice()].concat()).unwrap();
        eprintln!("packets written to {path} (decode them with killer-world's bot_dump_decodes test)");
    }
    eprintln!("system messages: {:?}", bot.system_messages);
    let errors = new_server_errors(&errors_before);
    for line in &errors {
        eprintln!("server error log: {line}");
    }
    assert!(distance(before_logout, stored) < 100.0, "position not kept: {before_logout:?} vs {stored:?}");
    assert!(errors.is_empty(), "{} new server error log lines", errors.len());
}
