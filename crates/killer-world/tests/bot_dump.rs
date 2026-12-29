//! Decodes the packets a live bot run received (l2-net's `live_bot_round` with KILLER_BOT_DUMP) with the client's
//! world decoder, and lists the ones it fails on or does not know.
//! KILLER_BOT_DUMP=/path cargo +1.95.0 test -p killer-world --test bot_dump -- --ignored --nocapture
use std::collections::BTreeMap;

#[test]
#[ignore]
fn bot_dump_decodes() {
    let path = std::env::var("KILLER_BOT_DUMP").expect("KILLER_BOT_DUMP");
    let bytes = std::fs::read(&path).unwrap();
    let (mut at, mut total) = (0usize, 0usize);
    let mut failed: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    while at + 4 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let body = &bytes[at + 4..at + 4 + len];
        at += 4 + len;
        total += 1;
        let name = format!("{:#04x} {}", body[0], l2_net::game::server_opcode_name(body[0]).unwrap_or("?"));
        match killer_world::session::decode_world(body) {
            Some(Ok(_)) => {}
            Some(Err(e)) => {
                let entry = failed.entry(name).or_insert((0, format!("{e:?} ({} bytes)", body.len())));
                entry.0 += 1;
            }
            None => *unknown.entry(name).or_default() += 1,
        }
    }
    eprintln!("{total} packets; not handled by decode_world (lobby or ignored): {unknown:?}");
    for (name, (count, error)) in &failed {
        eprintln!("FAILED {name} x{count}: {error}");
    }
    assert!(failed.is_empty(), "{} packet kinds failed to decode", failed.len());
}
