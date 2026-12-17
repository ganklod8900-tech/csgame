use anyhow::{Result, ensure};
use tide_core::asset_dir;
use tide_nav::{NavMesh, Search};
use tide_physics::{Map, World};
fn main() -> Result<()> {
    let base = asset_dir().join("maps");
    let name = std::env::args().nth(1).unwrap_or_else(|| "caldera".into());
    let world = World::new(Map::load(base.join(format!("{name}.json")))?);
    let nav = NavMesh::bake(&world);
    let mut scratch = Search::default();
    let mut routes = 0;
    for s in &world.map.spawns {
        ensure!(
            !world.blocked(s.center, 0.32, 1.78),
            "Spawn intersects geometry: {s:?}"
        );
        for site in &world.map.sites {
            let path = nav.route(
                s.center,
                site.center + glam::Vec3::Z * (site.radius * 0.55),
                &mut scratch,
            );
            ensure!(
                path.last().is_some_and(|p| site.contains(*p)),
                "Unreachable site: {s:?} {site:?}"
            );
            routes += 1;
        }
    }
    let p = base.join(format!("{name}.nav"));
    nav.save(&p)?;
    let check = NavMesh::load(&p, &world)?;
    println!(
        "{} — {} walkable quads, {} solids, {routes} verified routes",
        world.map.name,
        check.cells().count(),
        world.map.solids.len()
    );
    Ok(())
}
