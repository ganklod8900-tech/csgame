use anyhow::Result;
use tide_core::asset_dir;
use tide_physics::{Map, World};
use tide_scene::Bake;
fn main() -> Result<()> {
    let base = asset_dir().join("maps");
    let name = std::env::args().nth(1).unwrap_or_else(|| "caldera".into());
    let world = World::new(Map::load(base.join(format!("{name}.json")))?);
    let bake = Bake::checked(&world)?;
    bake.save(&base.join(format!("{name}.nav")), &world)?;
    println!(
        "{} — {} walkable quads, {} solids, {} verified routes",
        world.map.name,
        bake.nav.cells().count(),
        world.map.solids.len(),
        bake.routes
    );
    Ok(())
}
