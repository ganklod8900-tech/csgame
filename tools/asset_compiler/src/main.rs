//! Validate exported content, bake lossless animation tracks, build the editor index.
use anyhow::{Context, Result, ensure};
use bw_shared::Level;
use bw_weapons::Catalog;
use glam::{Mat4, Vec3};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tide_animation::{Sample, bake, fingerprint, unbake};
use tide_assets::Model;
use tide_core::{asset_dir, atomic_save, jobs};
#[derive(Serialize)]
struct Entry {
    file: String,
    checksum: String,
    size: usize,
    triangles: usize,
    vertices: usize,
    sphere: [f32; 4],
    clips: Vec<(String, f32)>,
    original_keys: usize,
    baked_keys: usize,
    skin_bindings: usize,
}
fn inspect(root: &Path, path: &Path, check: bool) -> Result<Entry> {
    let bytes = fs::read(path)?;
    let key = fingerprint(&bytes);
    let mut model = Model::decode(&bytes)?;
    let file = path
        .strip_prefix(root)?
        .to_string_lossy()
        .replace('\\', "/");
    let stem = path.file_stem().context("model stem")?;
    for v in &model.vertices {
        ensure!(
            v.uv.iter()
                .chain(&v.surface)
                .chain(&v.color)
                .chain(&v.weights)
                .all(|x| x.is_finite()),
            "invalid attributes"
        );
        ensure!(
            Vec3::from(v.normal).length_squared() > 0.9,
            "invalid normal"
        );
        ensure!(
            (v.weights.iter().sum::<f32>() - 1.).abs() < 0.012,
            "joint weights"
        );
        ensure!(
            v.joints
                .iter()
                .all(|j| (*j as usize) < model.rig.bindings.len()),
            "joint index"
        );
    }
    ensure!(model.rig.bindings.len() <= 32768, "palette capacity");
    let size = bytes.len();
    let center = (model.min + model.max) * 0.5;
    let radius = model.max.distance(center);
    ensure!(
        center.is_finite() && radius.is_finite() && radius > 0.,
        "invalid model bounds"
    );
    let mut pose = model.rig.rest_pose();
    let clips = model
        .rig
        .clips
        .iter()
        .map(|c| (c.name.clone(), c.duration))
        .collect::<Vec<_>>();
    for (name, len) in &clips {
        for t in [0., len * 0.25, len * 0.5, *len] {
            pose.evaluate(&model.rig, Sample::once(name, t).into(), Mat4::IDENTITY);
            ensure!(
                pose.world.iter().all(|m| m.is_finite()),
                "invalid animated transform"
            );
        }
    }
    let keys = |m: &Model| {
        m.rig
            .clips
            .iter()
            .flat_map(|c| &c.tracks)
            .map(|t| t.times.len())
            .sum::<usize>()
    };
    let original_keys = keys(&model);
    if !clips.is_empty() && path.parent() == Some(&root.join("models")) {
        let dest = root.join("animations").join(stem).with_extension("motion");
        let data = bake(&mut model.rig.clips, key)?;
        let decoded = unbake(&data, key).context("motion cache round trip")?;
        ensure!(decoded.len() == clips.len(), "missing clips");
        if check {
            ensure!(fs::read(&dest)? == data, "stale cache {}", dest.display());
        } else {
            tide_core::atomic_write(&dest, &data)?;
        }
    }
    Ok(Entry {
        file,
        checksum: format!("{key:016x}"),
        size,
        triangles: model.indices.len() / 3,
        vertices: model.vertices.len(),
        sphere: center.extend(radius).to_array(),
        clips,
        original_keys,
        baked_keys: keys(&model),
        skin_bindings: model.rig.bindings.len() - model.rig.nodes.len(),
    })
}
fn collect(root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for child in fs::read_dir(root)? {
        let entry = child?;
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), files)?;
        } else if entry.path().extension().is_some_and(|s| s == "glb")
            && !entry.file_name().to_string_lossy().ends_with(".new.glb")
        {
            files.push(entry.path())
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let check = std::env::args().any(|v| v == "--check");
    let root = asset_dir();
    let level = Level::load(&root)?;
    let audio = tide_audio::Bank::load(&root.join("sounds"))?;
    ensure!(audio.hrtf(), "headphone response missing");
    for id in [
        "coast",
        "summit",
        "call_rally",
        "call_danger",
        "step_snow0",
        "step_snow1",
        "step_snow2",
        "impact_snow",
    ] {
        audio.id(id)?;
    }
    serde_json::from_slice::<tide_particles::Tuning>(&fs::read(
        root.join("config/particles.json"),
    )?)?
    .validate()?;
    if !check {
        fs::create_dir_all(root.join("animations"))?;
    }
    let mut files = vec![];
    for sub in ["models", "maps"] {
        collect(&root.join(sub), &mut files)?
    }
    files.sort();
    let entries = jobs::batch(&files, |p| {
        inspect(&root, p, check).with_context(|| p.display().to_string())
    })?;
    let item = |stem: &str| {
        entries
            .iter()
            .find(|e| e.file == format!("models/{stem}.glb"))
            .with_context(|| format!("Missing model {stem}"))
    };
    for venue in bw_shared::Venue::ALL {
        let map = Level::load_at(&root, venue)?;
        let name = venue.key();
        ensure!(
            entries.iter().any(|e| e.file == format!("maps/{name}.glb")),
            "Missing {name} geometry"
        );
        ensure!(
            item(&format!("{name}_drive"))?
                .clips
                .iter()
                .any(|(id, duration)| id == "Current" && *duration > 0. && duration.is_finite()),
            "Missing {name} moving scenery"
        );
        let nav = tide_nav::NavMesh::load(venue.file(&root, "nav"), &map.world)
            .with_context(|| format!("Rebake navigation for {name}"))?;
        let places = tide_assets::places::Places::load(&venue.file(&root, "places.json"))?;
        for point in nav
            .cells()
            .chain(map.world.map.spawns.iter().map(|s| s.center))
            .chain(map.world.map.sites.iter().map(|s| s.center))
        {
            ensure!(
                places.at(point).is_some(),
                "Unnamed area on {name} at {point}"
            );
        }
        println!(
            "{}: {} named regions, content {:08x}",
            venue.title(),
            places.count(),
            bw_shared::wire::content_id(&map)
        );
    }
    bw_shared::practice::load_world(&root)?;
    ensure!(
        entries.iter().any(|e| e.file == "maps/slipway.glb"),
        "Missing Slipway"
    );
    for name in ["slipway_mark", "slipway_guard"] {
        ensure!(
            item(name)?
                .clips
                .iter()
                .any(|(label, duration)| label == "Stand" && (*duration - 0.2).abs() < 0.001),
            "{name} requires a six-frame Stand clip"
        );
    }
    for name in ["link", "link_world"] {
        let link = item(name)?;
        for action in ["Pair", "Reset"] {
            ensure!(
                link.clips
                    .iter()
                    .any(|(label, duration)| label == action && (*duration - 3.).abs() < 0.001),
                "{name} requires a 90-frame {action} action"
            );
        }
    }
    for (i, name) in Catalog::FILES.iter().enumerate() {
        ensure!(level.catalog.0[i].model == *name, "weapon model mismatch");
        let gun = item(name)?;
        for clip in [
            "Idle",
            "Fire",
            "Draw",
            "Reload",
            "Empty Reload",
            "Inspect",
            "Walk",
            "Run",
            "Equip",
            "Holster",
            "Switch",
        ] {
            ensure!(
                gun.clips.iter().any(|(n, _)| n == clip),
                "Missing {clip} on {name}"
            );
        }
        let full = item(&format!("{name}_world"))?.triangles;
        let lod = item(&format!("{name}_lod"))?.triangles;
        ensure!(lod <= full, "invalid LOD {name}");
        println!(
            "{name:<9} first {:>6}   world {full:>6}   LOD {lod:>6}",
            gun.triangles
        );
    }
    for actor in ["sounder", "cinder"] {
        let full = item(actor)?;
        let low = item(&format!("{actor}_lod"))?;
        ensure!(
            full.skin_bindings > 12
                && low.skin_bindings > 12
                && low.triangles < full.triangles
                && full.clips.len() >= 12
                && low.clips == full.clips,
            "invalid operator {actor}"
        );
    }
    use tide_assets::surface;
    for i in 0..surface::LAYERS {
        let img = image::open(root.join(format!("textures/normal_{i}.png")))?;
        ensure!(
            img.width() == surface::SIDE && img.height() == surface::SIDE,
            "normal texture dimensions"
        );
    }
    let resident = surface::compile(&root)?;
    let cache = root.join(surface::CACHE);
    if check {
        ensure!(fs::read(&cache)? == resident, "stale texture bundle");
    } else {
        tide_core::atomic_write(&cache, &resident)?;
    }
    let manifest = root.join("catalog.json");
    if check {
        let current = serde_json::to_vec_pretty(&entries)?;
        ensure!(fs::read(manifest)? == current, "stale asset catalog");
    } else {
        atomic_save(&manifest, &entries)?;
    }
    println!(
        "{} models, {} clips ({} -> {} keys), {} sounds. Content ID {:08x}",
        entries.len(),
        entries.iter().map(|e| e.clips.len()).sum::<usize>(),
        entries.iter().map(|e| e.original_keys).sum::<usize>(),
        entries.iter().map(|e| e.baked_keys).sum::<usize>(),
        audio.count(),
        bw_shared::wire::content_id(&level)
    );
    Ok(())
}
