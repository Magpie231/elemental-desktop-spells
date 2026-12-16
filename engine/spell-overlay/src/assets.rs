//! `assets/<spell>/manifest.json` (schema version 1) and its textures.

use std::path::Path;

use serde_json::Value;

use crate::gpu::{Gpu, Image, Res};
use crate::ktx;

pub struct Flipbook {
    pub cols: f32,
    pub rows: f32,
    pub tile_px: f32,
    pub gutter_px: f32,
    pub frame_count: f32,
    pub native_fps: f32,
    pub mv_max_px: f32,
    pub hdr_peak: f32,
    /// rlt_a, bbf_e, emissive_hdr, mv
    pub tex: [Image; 4],
}

pub struct PbrSet {
    pub hdr_peak: f32,
    /// albedo, normal, orm, emissive_hdr, thickness
    pub tex: [Image; 5],
}

/// The 01_fire set (`assets/01_fire/manifest.json`).
pub struct FireAssets {
    pub tier: String,
    pub plume: Flipbook,
    pub burst: Flipbook,
    pub embers: Flipbook,
    /// Planckian blackbody ramp, 256x4 BC6H, 800 K .. 6500 K.
    pub lut: Image,
    /// Tileable heat-haze normal, BC5, OpenGL Y-up.
    pub haze: Image,
}

/// The 02_wind_smoke set (SPEC 02 section 4).
pub struct WindAssets {
    pub tier: String,
    pub ribbon: Flipbook,
    pub slash: Flipbook,
    pub debris: Flipbook,
    /// Tileable slipstream normal, BC5, OpenGL Y-up.
    pub shear: Image,
}

/// The 03_water_refraction set (SPEC 03 section 4). Each flipbook comes
/// with an animated tangent-space normal atlas (BC5, OpenGL Y-up).
pub struct WaterAssets {
    pub tier: String,
    pub splash: Flipbook,
    pub splash_normal: Image,
    pub stream: Flipbook,
    pub stream_normal: Image,
    pub droplets: Flipbook,
    pub droplets_normal: Image,
    /// Tileable ripple normal, BC5, OpenGL Y-up.
    pub ripple: Image,
    /// R caustic intensity, G ripple height, B foam, A transmission thickness.
    pub caustics: Image,
}

pub struct Assets {
    pub water: Option<WaterAssets>,
    pub wind: Option<WindAssets>,
    /// Present when `assets/01_fire` loaded; without it only spell 0 plays.
    pub fire: Option<FireAssets>,
    pub tier: String,
    pub rift: Flipbook,
    pub embers: Flipbook,
    pub sigil: PbrSet,
    pub blue_noise: Image,
}

fn num(v: &Value, what: &str) -> Res<f32> {
    v.as_f64().map(|f| f as f32).ok_or_else(|| format!("manifest: {what} missing"))
}

fn flipbook(gpu: &Gpu, dir: &Path, m: &Value, name: &str) -> Res<Flipbook> {
    let f = &m["flipbooks"][name];
    if f.is_null() {
        return Err(format!("manifest: flipbook {name} missing"));
    }
    let gutter = num(&f["gutter_px"], "gutter_px")?;
    if gutter < 4.0 {
        return Err(format!("manifest: {name} gutter_px {gutter} is below the 4 px contract"));
    }
    let tex = |key: &str| -> Res<Image> {
        let file = f["files"][key].as_str().ok_or_else(|| format!("manifest: {name}.files.{key} missing"))?;
        ktx::load(gpu, &dir.join(file))
    };
    Ok(Flipbook {
        cols: num(&f["atlas_grid"]["cols"], "atlas_grid.cols")?,
        rows: num(&f["atlas_grid"]["rows"], "atlas_grid.rows")?,
        tile_px: num(&f["tile_px"], "tile_px")?,
        gutter_px: gutter,
        frame_count: num(&f["frame_count"], "frame_count")?,
        native_fps: num(&f["native_fps"], "native_fps")?,
        mv_max_px: num(&f["mv_max_displacement_px"], "mv_max_displacement_px")?,
        hdr_peak: num(&f["hdr_peak_radiance"], "hdr_peak_radiance")?,
        tex: [tex("rlt_a")?, tex("bbf_e")?, tex("emissive_hdr")?, tex("mv")?],
    })
}

fn manifest(dir: &Path) -> Res<Value> {
    let path = dir.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let m: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if m["schema_version"] != 1 {
        return Err(format!("{}: schema_version {} (expected 1)", path.display(), m["schema_version"]));
    }
    if m["normal_y_convention"] != "opengl_y_up" || m["premultiplied_alpha"] != true {
        return Err(format!("{}: expected opengl_y_up normals and premultiplied alpha", path.display()));
    }
    Ok(m)
}

impl FireAssets {
    pub fn load(gpu: &Gpu, root: &Path) -> Res<FireAssets> {
        let dir = root.join(spell_ipc::SPELL_DIRS[spell_ipc::SPELL_FIRE as usize]);
        let m = manifest(&dir)?;
        let file = |v: &Value, what: &str| -> Res<Image> {
            let name = v.as_str().ok_or_else(|| format!("manifest: {what} missing"))?;
            ktx::load(gpu, &dir.join(name))
        };
        let lut = file(&m["lut"]["blackbody_lut"]["files"]["blackbody_lut"], "lut.blackbody_lut")?;
        if (lut.w, lut.h) != (256, 4) {
            return Err(format!("manifest: blackbody_lut is {}x{} (expected 256x4)", lut.w, lut.h));
        }
        Ok(FireAssets {
            tier: m["tier"].as_str().unwrap_or("?").to_string(),
            plume: flipbook(gpu, &dir, &m, "fire_plume")?,
            burst: flipbook(gpu, &dir, &m, "fire_burst")?,
            embers: flipbook(gpu, &dir, &m, "fire_embers")?,
            lut,
            haze: file(&m["pbr_sets"]["heat_haze"]["files"]["normal"], "pbr_sets.heat_haze.files.normal")?,
        })
    }
}

impl WindAssets {
    pub fn load(gpu: &Gpu, root: &Path) -> Res<WindAssets> {
        let dir = root.join(spell_ipc::SPELL_DIRS[spell_ipc::SPELL_WIND as usize]);
        let m = manifest(&dir)?;
        let shear = m["pbr_sets"]["wind_shear"]["files"]["normal"].as_str().ok_or("manifest: pbr_sets.wind_shear.files.normal missing")?;
        Ok(WindAssets {
            tier: m["tier"].as_str().unwrap_or("?").to_string(),
            ribbon: flipbook(gpu, &dir, &m, "smoke_ribbon")?,
            slash: flipbook(gpu, &dir, &m, "wind_slash")?,
            debris: flipbook(gpu, &dir, &m, "wind_debris")?,
            shear: ktx::load(gpu, &dir.join(shear))?,
        })
    }
}

impl WaterAssets {
    pub fn load(gpu: &Gpu, root: &Path) -> Res<WaterAssets> {
        let dir = root.join(spell_ipc::SPELL_DIRS[spell_ipc::SPELL_WATER as usize]);
        let m = manifest(&dir)?;
        let file = |v: &Value, what: &str| -> Res<Image> {
            let name = v.as_str().ok_or_else(|| format!("manifest: {what} missing"))?;
            ktx::load(gpu, &dir.join(name))
        };
        let normal = |name: &str| file(&m["flipbooks"][name]["files"]["normal"], &format!("flipbooks.{name}.files.normal"));
        Ok(WaterAssets {
            tier: m["tier"].as_str().unwrap_or("?").to_string(),
            splash: flipbook(gpu, &dir, &m, "water_splash")?,
            splash_normal: normal("water_splash")?,
            stream: flipbook(gpu, &dir, &m, "water_stream")?,
            stream_normal: normal("water_stream")?,
            droplets: flipbook(gpu, &dir, &m, "water_droplets")?,
            droplets_normal: normal("water_droplets")?,
            ripple: file(&m["pbr_sets"]["water_surface"]["files"]["ripple_normal"], "pbr_sets.water_surface.files.ripple_normal")?,
            caustics: file(&m["pbr_sets"]["water_surface"]["files"]["caustics"], "pbr_sets.water_surface.files.caustics")?,
        })
    }
}

impl Assets {
    /// `root` is the repository's `assets/` directory. Loads every spell's set.
    pub fn load(gpu: &Gpu, root: &Path) -> Res<Assets> {
        let dir = root.join(spell_ipc::SPELL_DIRS[spell_ipc::SPELL_KONSOLE_SUMMON as usize]);
        let m = manifest(&dir)?;
        let fire = match FireAssets::load(gpu, root) {
            Ok(f) => Some(f),
            Err(e) => {
                eprintln!("spell-overlay: 01_fire assets not loaded, Pyromancy is off: {e}");
                None
            }
        };
        let wind = match WindAssets::load(gpu, root) {
            Ok(f) => Some(f),
            Err(e) => {
                eprintln!("spell-overlay: 02_wind_smoke assets not loaded, Aeromancy is off: {e}");
                None
            }
        };
        let water = match WaterAssets::load(gpu, root) {
            Ok(f) => Some(f),
            Err(e) => {
                eprintln!("spell-overlay: 03_water_refraction assets not loaded, Hydromancy is off: {e}");
                None
            }
        };
        let s = &m["pbr_sets"]["sigil_eight"];
        let pbr = |key: &str| -> Res<Image> {
            let file = s["files"][key].as_str().ok_or_else(|| format!("manifest: sigil_eight.files.{key} missing"))?;
            ktx::load(gpu, &dir.join(file))
        };
        Ok(Assets {
            fire,
            wind,
            water,
            tier: m["tier"].as_str().unwrap_or("?").to_string(),
            rift: flipbook(gpu, &dir, &m, "rift_vortex")?,
            embers: flipbook(gpu, &dir, &m, "spark_embers")?,
            sigil: PbrSet { hdr_peak: num(&s["hdr_peak_radiance"], "sigil hdr_peak_radiance")?, tex: [pbr("albedo")?, pbr("normal")?, pbr("orm")?, pbr("emissive_hdr")?, pbr("thickness")?] },
            blue_noise: ktx::load(gpu, &root.join("common/blue_noise_256.ktx2"))?,
        })
    }

    pub fn destroy(&self, gpu: &Gpu) {
        for i in self.rift.tex.iter().chain(&self.embers.tex).chain(&self.sigil.tex).chain(std::iter::once(&self.blue_noise)) {
            gpu.destroy_image(i);
        }
        if let Some(f) = &self.water {
            for i in f.splash.tex.iter().chain(&f.stream.tex).chain(&f.droplets.tex).chain([&f.splash_normal, &f.stream_normal, &f.droplets_normal, &f.ripple, &f.caustics]) {
                gpu.destroy_image(i);
            }
        }
        if let Some(f) = &self.wind {
            for i in f.ribbon.tex.iter().chain(&f.slash.tex).chain(&f.debris.tex).chain([&f.shear]) {
                gpu.destroy_image(i);
            }
        }
        if let Some(f) = &self.fire {
            for i in f.plume.tex.iter().chain(&f.burst.tex).chain(&f.embers.tex).chain([&f.lut, &f.haze]) {
                gpu.destroy_image(i);
            }
        }
    }
}
