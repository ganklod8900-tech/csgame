//! Material texture layout. A 64² mip for each source lives in a small
//! resident bundle. Workers decode full albedo + packed normal/roughness/
//! metalness pairs together. The renderer can publish the pair in one frame.
use anyhow::{Context, Result, ensure};
use image::{ImageReader, RgbaImage};
use std::path::{Path, PathBuf};
use tide_animation::fingerprint;

pub const LAYERS: usize = 7;
pub const LIGHT: usize = LAYERS;
pub const BAKES: [&str; 2] = ["caldera_light", "fjell_light"];
pub const SKY: usize = LIGHT + BAKES.len();
pub const COUNT: usize = SKY + 1;
pub const SIDE: u32 = 512;
pub const LIGHT_SIDE: u32 = 1024;
pub const BASE: u32 = 64;
pub const CACHE: &str = "textures/resident.tbm";
const HEADER: &[u8; 8] = b"TIDEMIP3";
const BYTES: usize = (BASE * BASE * 4) as usize;

pub fn paths(root: &Path, id: usize) -> Vec<PathBuf> {
    if (LIGHT..SKY).contains(&id) {
        vec![root.join(format!("textures/{}.png", BAKES[id - LIGHT]))]
    } else if id == SKY {
        vec![root.join("textures/atmosphere.png")]
    } else {
        ["albedo", "detail"]
            .map(|part| root.join(format!("textures/{part}_{id}.png")))
            .into()
    }
}
fn image(path: &Path, side: u32) -> Result<RgbaImage> {
    rgba(path, [side, side])
}

/// Decode RGBA artwork with an exact, validated extent before allocating pixels.
pub fn rgba(path: &Path, [width, height]: [u32; 2]) -> Result<RgbaImage> {
    let reader = ImageReader::open(path).with_context(|| path.display().to_string())?;
    // Reject bad extents before allocating a full decode buffer.
    let decoder = reader.into_decoder()?;
    use image::ImageDecoder;
    ensure!(
        decoder.dimensions() == (width, height),
        "Expected {width}x{height} texture in {}",
        path.display()
    );
    Ok(image::DynamicImage::from_decoder(decoder)?.into_rgba8())
}

/// A round-to-nearest box filter in packed linear space. Integer arithmetic
/// keeps the material bundle byte-identical across compilers and targets.
fn smaller(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut out = RgbaImage::new(w / 2, h / 2);
    let bytes = img.as_raw();
    let row = w as usize * 4;
    for (y, dst) in out.chunks_exact_mut(row / 2).enumerate() {
        let src = &bytes[y * row * 2..][..row * 2];
        for (x, p) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            for (i, v) in p.iter_mut().enumerate() {
                let k = x * 8 + i;
                let sum = src[k] as u16
                    + src[k + 4] as u16
                    + src[row + k] as u16
                    + src[row + k + 4] as u16;
                *v = ((sum + 2) / 4) as u8;
            }
        }
    }
    out
}
pub struct Pyramid(pub Vec<RgbaImage>);
impl Pyramid {
    pub fn new(base: RgbaImage) -> Self {
        let mut all = Vec::with_capacity(base.width().ilog2() as usize + 1);
        all.push(base);
        while all.last().unwrap().width() > 1 {
            all.push(smaller(all.last().unwrap()));
        }
        Self(all)
    }
    pub fn base(&self) -> &RgbaImage {
        &self.0[(self.0[0].width().ilog2() - BASE.ilog2()) as usize]
    }
}
pub struct Prepared {
    pub color: Pyramid,
    pub detail: Option<Pyramid>,
}
impl Prepared {
    pub fn load(root: &Path, id: usize) -> Result<Self> {
        ensure!(id < COUNT, "Invalid material layer");
        let files = paths(root, id);
        let main = image(
            &files[0],
            if (LIGHT..SKY).contains(&id) {
                LIGHT_SIDE
            } else {
                SIDE
            },
        )?;
        let detail = files.get(1).map(|f| image(f, SIDE)).transpose()?;
        Ok(Self {
            color: Pyramid::new(main),
            detail: detail.map(Pyramid::new),
        })
    }
    pub fn levels(&self) -> impl Iterator<Item = &Pyramid> {
        std::iter::once(&self.color).chain(self.detail.as_ref())
    }
}

pub fn compile(root: &Path) -> Result<Vec<u8>> {
    let layers = tide_core::jobs::batch(&(0..COUNT).collect::<Vec<_>>(), |&id| {
        Prepared::load(root, id)
    })?;
    let mut result = Vec::with_capacity(16 + (COUNT + LAYERS) * BYTES);
    result.extend_from_slice(HEADER);
    for layer in layers {
        for p in layer.levels() {
            result.extend_from_slice(p.base().as_raw());
        }
    }
    result.extend_from_slice(&fingerprint(&result).to_le_bytes());
    Ok(result)
}

pub fn decode(bytes: &[u8]) -> Result<Vec<Prepared>> {
    ensure!(
        bytes.len() == 16 + (COUNT + LAYERS) * BYTES && bytes.starts_with(HEADER),
        "Invalid texture bundle"
    );
    let (data, sum) = bytes.split_at(bytes.len() - 8);
    ensure!(
        fingerprint(data).to_le_bytes() == sum,
        "Damaged texture bundle"
    );
    let mut blocks = data[8..].as_chunks::<BYTES>().0.iter();
    let mut next =
        || Pyramid::new(RgbaImage::from_raw(BASE, BASE, blocks.next().unwrap().to_vec()).unwrap());
    Ok((0..COUNT)
        .map(|id| Prepared {
            color: next(),
            detail: (id < LAYERS).then(&mut next),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn correct_box_average_and_alpha() {
        let source = RgbaImage::from_raw(
            2,
            2,
            vec![0, 2, 9, 0, 4, 4, 9, 255, 8, 6, 9, 255, 12, 8, 9, 254],
        )
        .unwrap();
        assert_eq!(smaller(&source).as_raw(), &[6, 5, 9, 191]);
    }
    #[test]
    fn resident_matches_complete_texture_and_rejects_corruption() -> Result<()> {
        let root = Path::new("../../assets");
        let mut bytes = compile(root)?;
        let values = decode(&bytes)?;
        for id in [1, 5, LIGHT, LIGHT + 1, SKY] {
            let high = Prepared::load(root, id)?;
            for (p, coarse) in high.levels().zip(values[id].levels()) {
                assert_eq!(p.base(), &coarse.0[0]);
                assert_eq!(p.0.last().unwrap().dimensions(), (1, 1));
                assert_eq!(p.0.last(), coarse.0.last());
            }
        }
        bytes[90] ^= 1;
        assert!(decode(&bytes).is_err());
        assert!(decode(&bytes[..255]).is_err());
        Ok(())
    }
}
