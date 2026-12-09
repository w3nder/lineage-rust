//! KILLER_CLIENT_DIR=~/L2Interlude cargo +1.95.0 test -p killer-assets --test client_tables_live -- --ignored --nocapture
use killer_assets::client::Client;
use std::path::PathBuf;

#[test]
#[ignore]
fn all_tables_load_from_the_client() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    eprintln!("chronicle {:?}", client.chronicle());
    let language = client.client_language();
    match client.tables_for_language(&language) {
        Ok(tables) => eprintln!("tables OK: {} npcs, {} chargrp rows", tables.npcgrp.iter().count(), tables.chargrp.len()),
        Err(error) => eprintln!("tables FAILED: {error}"),
    }
}

#[test]
#[ignore]
fn demo_npcs_resolve() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    for id in [20001u32, 20120, 30001, 30006, 12077, 20432, 31001, 7] {
        match tables.npcgrp.get(id) {
            Some(n) => eprintln!("npc {id}: mesh {:?} tex {:?}", n.mesh, n.textures.iter().take(2).collect::<Vec<_>>()),
            None => eprintln!("npc {id}: MISSING"),
        }
    }
}

#[test]
#[ignore]
fn part_bones_line_up_with_the_body() {
    use killer_assets::characters::load_part;
    use killer_assets::pawn::Part;
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    for (row, t) in tables.chargrp.iter().enumerate() {
        let Some(body) = load_part(&mut client, &Part::new(&t.body_meshes[0], vec![t.body_textures[0].clone()])) else { eprintln!("row {row}: body {} not loaded", t.body_meshes[0]); continue };
        let names: Vec<&str> = body.bones.iter().map(|b| b.name.as_str()).collect();
        for (what, mesh) in t.face_meshes.iter().take(1).map(|m| ("face", m)).chain(t.hair_meshes.iter().take(1).map(|m| ("hair", m))).chain(t.body_meshes.iter().skip(1).map(|m| ("body", m))) {
            if mesh.is_empty() { continue }
            let Some(part) = load_part(&mut client, &Part::new(mesh, vec![])) else { eprintln!("row {row} {what} {mesh}: not loaded"); continue };
            let mismatched: Vec<String> = part.bones.iter().enumerate().filter(|(i, b)| names.get(*i).is_none_or(|n| !n.eq_ignore_ascii_case(&b.name))).map(|(i, b)| format!("{i}:{}≠{}", b.name, names.get(i).unwrap_or(&"-"))).take(4).collect();
            eprintln!("row {row} {what} {mesh}: {} bones vs body {} ({}) {}", part.bones.len(), names.len(), t.body_meshes[0], if mismatched.is_empty() { "OK".into() } else { format!("MISMATCH {mismatched:?}") });
        }
    }
}

#[test]
#[ignore]
fn bind_poses_agree_with_the_face() {
    use killer_assets::characters::load_part;
    use killer_assets::pawn::Part;
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    for row in [0usize, 6] {
        let t = &tables.chargrp[row];
        let face = load_part(&mut client, &Part::new(&t.face_meshes[0], vec![])).unwrap();
        for mesh in t.body_meshes.iter() {
            let part = load_part(&mut client, &Part::new(mesh, vec![])).unwrap();
            let mut worst: Vec<(f32, String)> = part.bones.iter().enumerate().filter_map(|(i, b)| {
                let j = face.bones.iter().position(|f| f.name.eq_ignore_ascii_case(&b.name))?;
                let d = (part.bind[i].w_axis - face.bind[j].w_axis).length();
                Some((d, b.name.clone()))
            }).collect();
            worst.sort_by(|a, b| b.0.total_cmp(&a.0));
            eprintln!("row {row} {mesh} vs face {}: worst bind offsets {:?}", t.face_meshes[0], &worst[..4.min(worst.len())]);
        }
        let head = |m: &killer_assets::characters::CharacterMesh| m.bones.iter().position(|b| b.name.eq_ignore_ascii_case("Bip01 Head") || b.name.eq_ignore_ascii_case("Bip01_Head")).map(|i| m.bind[i].w_axis);
        eprintln!("row {row} head bone: face {:?}", head(&face));
    }
}

#[test]
#[ignore]
fn face_lods_weight_the_head() {
    use killer_assets::characters::load_part_lod;
    use killer_assets::pawn::Part;
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    for mesh in ["Fighter.MFighter_m000_f", "Elf.MElf_m000_f", "Fighter.MFighter_m001_u"] {
        for lod in 0..4 {
            let Some(m) = load_part_lod(&mut client, &Part::new(mesh, vec![]), lod) else { eprintln!("{mesh} lod {lod}: none"); break };
            let mut weight = vec![0f32; m.bones.len()];
            let mut bad = 0;
            for v in &m.vertices { for k in 0..4 { if v.weights[k] > 0.0 { match weight.get_mut(v.bones[k] as usize) { Some(w) => *w += v.weights[k], None => bad += 1 } } } }
            let mut top: Vec<(usize, f32)> = weight.iter().copied().enumerate().collect();
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            let names: Vec<String> = top.iter().take(3).map(|(i, w)| format!("{}={w:.0}", m.bones[*i].name)).collect();
            let zmax = m.vertices.iter().map(|v| v.position[2]).fold(f32::MIN, f32::max);
            eprintln!("{mesh} lod {lod}: {} verts, {} bones, out-of-range {bad}, top {names:?}, max z {zmax:.1}", m.vertices.len(), m.bones.len());
        }
    }
}

#[test]
#[ignore]
fn npc_and_character_sounds() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    for id in [20001u32, 20120, 30001] {
        let n = tables.npcgrp.get(id).unwrap();
        eprintln!("npc {id}: attack {:?} defense {:?} damage {:?} volume {} radius {}", n.attack_sounds, n.defense_sounds, n.damage_sounds, n.sound_volume, n.sound_radius);
    }
    let t = &tables.chargrp[6];
    eprintln!("chargrp elf male: attack {:?} defense {:?} damage {:?}", t.attack_sounds, t.defense_sounds, t.damage_sounds);
}

#[test]
#[ignore]
fn listed_npc_ids_resolve() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    for id in std::env::var("KILLER_NPC_IDS").unwrap_or_default().split(',').filter_map(|s| s.parse::<u32>().ok()) {
        eprintln!("id {id}: {}", tables.npcgrp.get(id).map_or("MISSING".to_string(), |n| n.mesh.clone()));
    }
}

#[test]
#[ignore]
fn skill_cast_effect_classes_resolve() {
    use killer_assets::skill_effects::{Context, Phase, plan, steps};
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let skill: i32 = std::env::var("SKILL").ok().and_then(|s| s.parse().ok()).unwrap_or(1177);
    let caster = killer_assets::skill_effects::Actor { radius: 8.0, height: 24.0, draw_scale: 1.0, skill_rate: 1.0, ..Default::default() };
    let context = Context { caster: Some(caster), target: Some(caster), cast_time: 1.0, ..Context::default() };
    for (phase, env) in [(Phase::Cast, 0u8), (Phase::Shot, 1u8)] {
        for planned in plan(phase, steps(phase, skill, env), &context) {
            let emitter = client.emitter_class(planned.class).is_some();
            let trailer = client.trailer_class(planned.class);
            eprintln!("{phase:?} {} relative={} owner={:?} bone={:?} emitter={emitter} trailer={trailer:?}", planned.class, planned.relative, planned.owner, planned.bone);
        }
    }
}

/// Census of the skill effect classes the planner spawns. Lists every relative-trail class (bRelativeTrail, with its
/// RelativeTrailOffset) and every affected skill with its name and phases. CENSUS_OUT=<file> also writes the list.
#[test]
#[ignore]
fn skill_effect_classes_census() {
    use killer_assets::skill_effects::{Context, Phase, plan, skills, steps};
    use std::collections::{BTreeMap, BTreeSet};
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    let caster = killer_assets::skill_effects::Actor { radius: 8.0, height: 24.0, draw_scale: 1.0, skill_rate: 1.0, ..Default::default() };
    let context = Context { caster: Some(caster), target: Some(caster), cast_time: 1.0, ..Context::default() };
    let (mut total, mut missing) = (BTreeSet::new(), BTreeSet::new());
    let mut relative: BTreeMap<&str, [f32; 3]> = BTreeMap::new();
    let mut hit: BTreeMap<i32, BTreeSet<String>> = BTreeMap::new();
    for phase in [Phase::Cast, Phase::PreShot, Phase::Shot] {
        for skill in skills(phase).collect::<Vec<_>>() {
            for env in [0u8, 1, 2, 3] {
                for planned in plan(phase, steps(phase, skill, env), &context) {
                    total.insert(planned.class);
                    if client.emitter_class(planned.class).is_none() {
                        missing.insert(planned.class);
                        hit.entry(skill).or_default().insert(format!("{phase:?} {} (no emitter)", planned.class));
                    } else if let Ok(trailer) = client.trailer_class(planned.class)
                        && trailer.relative_trail
                    {
                        relative.insert(planned.class, trailer.relative_offset);
                        hit.entry(skill).or_default().insert(format!("{phase:?} {}", planned.class));
                    }
                }
            }
        }
    }
    let name = |skill: i32| tables.skillname.iter().filter(|((id, _), _)| *id == skill as u32).min_by_key(|((_, level), _)| *level).map_or(String::from("?"), |(_, n)| n.name.clone());
    let mut out = format!("classes {} | no emitter {} | relative_trail {} | skills affected {}\n", total.len(), missing.len(), relative.len(), hit.len());
    out += &format!("missing: {missing:?}\nrelative-trail classes (RelativeTrailOffset):\n");
    for (class, offset) in &relative {
        out += &format!("  {class} {offset:?}\n");
    }
    out += "skills:\n";
    for (skill, phases) in &hit {
        out += &format!("  {skill}\t{}\t{}\n", name(*skill), phases.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    // Spawns the planner drops because their site is computed from something the port does not model.
    let mut unsupported: BTreeMap<i32, BTreeSet<String>> = BTreeMap::new();
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for phase in [Phase::Cast, Phase::PreShot, Phase::Shot] {
        for skill in skills(phase).collect::<Vec<_>>() {
            for env in [0u8, 1, 2, 3] {
                for step in steps(phase, skill, env) {
                    if let killer_assets::skill_effects::Step::Spawn { class, site } = step
                        && let killer_assets::skill_effects::Site::Unsupported(reason) = killer_assets::skill_effects::SITES[usize::from(*site)]
                    {
                        if unsupported.entry(skill).or_default().insert(format!("{phase:?} {class}")) {
                            *reasons.entry(reason.split(" (").next().unwrap_or(reason).split(" ('").next().unwrap_or(reason)).or_default() += 1;
                        }
                    }
                }
            }
        }
    }
    out += &format!("unsupported sites: {} skills, {} spawns; by reason {reasons:?}\n", unsupported.len(), unsupported.values().map(BTreeSet::len).sum::<usize>());
    for (skill, phases) in &unsupported {
        out += &format!("  {skill}\t{}\t{}\n", name(*skill), phases.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    eprint!("{out}");
    if let Ok(path) = std::env::var("CENSUS_OUT") {
        std::fs::write(path, out).unwrap();
    }
}

#[test]
#[ignore]
fn npc_meshes_by_id() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    let ids: Vec<u32> = std::env::var("NPCS").unwrap_or("1".into()).split(',').filter_map(|s| s.parse().ok()).collect();
    for id in ids {
        eprintln!("npc {id}: {:?}", tables.npcgrp.get(id).map(|n| (&n.class, &n.mesh)));
    }
}

/// NPCGRP_OUT=<file>: writes every npcgrp id with its class and mesh (tab-separated), to cross-check the NPC ids a
/// server sends against the client data (an unknown id draws the giant fallback rabbit).
#[test]
#[ignore]
fn dump_npcgrp_ids() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    let language = client.client_language();
    let tables = client.tables_for_language(&language).unwrap();
    let out: String = tables.npcgrp.iter().map(|n| format!("{}\t{}\t{}\n", n.id, n.class, n.mesh)).collect();
    std::fs::write(std::env::var("NPCGRP_OUT").expect("NPCGRP_OUT"), out).unwrap();
}

/// CLASS=Pkg.Class: every default property along the class chain (dev aid for porting class behaviour).
#[test]
#[ignore]
fn print_class_defaults() {
    let dir = PathBuf::from(std::env::var("KILLER_CLIENT_DIR").expect("KILLER_CLIENT_DIR"));
    let mut client = Client::open(&dir).unwrap();
    for class in std::env::var("CLASS").unwrap_or("LineageEffect.m_u000_b".into()).split(',') {
        for line in client.class_defaults_dump(class).unwrap() {
            eprintln!("{line}");
        }
    }
}
