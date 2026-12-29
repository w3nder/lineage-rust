//! Parse a real client's tables with each chronicle layout.
//! KILLER_CLIENT_DIR=~/L2Interlude cargo +1.95.0 test -p l2-dat --test client_tables_live -- --ignored --nocapture
use l2_dat::{Chronicle, chargrp, npcgrp};
use std::path::PathBuf;

fn table(name: &str) -> Vec<u8> {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR")).join("system");
    let path = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path())
        .find(|p| p.file_name().unwrap().to_string_lossy().eq_ignore_ascii_case(name)).expect(name);
    l2_crypto::decrypt_owned(std::fs::read(&path).unwrap(), &path).unwrap()
}

#[test]
#[ignore]
fn npcgrp_and_chargrp_layouts() {
    let body = table("npcgrp.dat");
    for chronicle in [Chronicle::C4, Chronicle::Interlude] {
        match npcgrp::read_as(&body, chronicle) {
            Ok(npcs) => {
                let ids: Vec<u32> = npcs.iter().take(5).map(|n| n.id).collect();
                let known = [30001u32, 30006, 20001, 22036].iter().filter(|id| npcs.iter().any(|n| n.id == **id)).count();
                eprintln!("npcgrp as {chronicle:?}: {} rows, first ids {ids:?}, {known}/4 well-known ids found, first mesh {:?}", npcs.len(), npcs.first().map(|n| &n.mesh));
            }
            Err(e) => eprintln!("npcgrp as {chronicle:?}: error {e}"),
        }
    }
    match chargrp::read(&table("chargrp.dat")) {
        Ok(rows) => eprintln!("chargrp (C4 reader): {} rows", rows.len()),
        Err(e) => eprintln!("chargrp (C4 reader): error {e}"),
    }
}

#[test]
#[ignore]
fn package_licensees() {
    for name in ["Core.u", "Engine.u", "Fire.u"] {
        let body = table(name);
        eprintln!("{name}: version {} licensee {}", u16::from_le_bytes([body[4], body[5]]), u16::from_le_bytes([body[6], body[7]]));
    }
}
