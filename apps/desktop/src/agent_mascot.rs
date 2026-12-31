//! Scout mascot performance and rotating spinner verbs for the agent working row.
//!
//! The mascot is two 3x3 sheets from page-mascot (`design/mascot/`), sliced by
//! `scripts/slice-mascot.mjs` into 18 aligned 128 px cells under `resources/mascot/` with one
//! shared crop rectangle. Animation is a pure function of the UI clock: no timers, no stored
//! per-frame history, deterministic for headless scenes and easy to test.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{Image, ImageCache};

/// Seconds each spinner verb stays on screen (normal motion).
pub const VERB_INTERVAL: f64 = 2.8;
/// Slower swap under system Reduce Motion.
pub const REDUCED_VERB_INTERVAL: f64 = 5.6;
/// One hop cycle (small jump with a reaction face, then look-around with squash recovery).
/// Each cycle shows one ground look direction, so 8 cycles (9.6 s) sweep the whole compass.
pub const HOP_PERIOD: f64 = 1.2;
/// Mascot image edge in points (the plan calls for a 44–48 px Scout).
pub const MASCOT_SIZE: f32 = 46.0;
/// Fixed height of the working row viewport, tall enough for the stretch + hop without clipping.
pub const WORKING_ROW_HEIGHT: f32 = 60.0;
/// Pinned clock used by the deterministic `dock-working` headless scenes.
pub const WORKING_SCENE_CLOCK: f64 = 14.65;

const HOP_AIR_FRACTION: f64 = 0.42;
const HOP_HEIGHT: f64 = 5.5;
const SWAY: f64 = 1.2;

/// Spinner verbs from the Claude Code spinner list (179 entries, alphabetical).
pub const VERBS: &[&str] = &[
    "Accomplishing",
    "Actioning",
    "Actualizing",
    "Architecting",
    "Baking",
    "Beaming",
    "Beboppin'",
    "Befuddling",
    "Billowing",
    "Blanching",
    "Bloviating",
    "Boogieing",
    "Boondoggling",
    "Booping",
    "Bootstrapping",
    "Brewing",
    "Bunning",
    "Burrowing",
    "Calculating",
    "Canoodling",
    "Caramelizing",
    "Cascading",
    "Catapulting",
    "Cerebrating",
    "Channeling",
    "Channelling",
    "Choreographing",
    "Churning",
    "Clauding",
    "Coalescing",
    "Cogitating",
    "Combobulating",
    "Composing",
    "Computing",
    "Concocting",
    "Considering",
    "Contemplating",
    "Cooking",
    "Crafting",
    "Creating",
    "Crunching",
    "Crystallizing",
    "Cultivating",
    "Deciphering",
    "Deliberating",
    "Determining",
    "Dilly-dallying",
    "Discombobulating",
    "Doing",
    "Doodling",
    "Drizzling",
    "Ebbing",
    "Effecting",
    "Elucidating",
    "Embellishing",
    "Enchanting",
    "Envisioning",
    "Evaporating",
    "Fermenting",
    "Fiddle-faddling",
    "Finagling",
    "Flambéing",
    "Flibbertigibbeting",
    "Flowing",
    "Flummoxing",
    "Fluttering",
    "Forging",
    "Forming",
    "Frolicking",
    "Frosting",
    "Gallivanting",
    "Galloping",
    "Garnishing",
    "Generating",
    "Gesticulating",
    "Germinating",
    "Gitifying",
    "Grooving",
    "Gusting",
    "Harmonizing",
    "Hashing",
    "Hatching",
    "Herding",
    "Honking",
    "Hullaballooing",
    "Hyperspacing",
    "Ideating",
    "Imagining",
    "Improvising",
    "Incubating",
    "Inferring",
    "Infusing",
    "Ionizing",
    "Jitterbugging",
    "Levitating",
    "Lollygagging",
    "Manifesting",
    "Marinating",
    "Meandering",
    "Metamorphosing",
    "Misting",
    "Moonwalking",
    "Moseying",
    "Mulling",
    "Mustering",
    "Musing",
    "Nebulizing",
    "Nesting",
    "Newspapering",
    "Noodling",
    "Nucleating",
    "Orbiting",
    "Orchestrating",
    "Osmosing",
    "Perambulating",
    "Percolating",
    "Perusing",
    "Philosophising",
    "Photosynthesizing",
    "Pollinating",
    "Pondering",
    "Pontificating",
    "Pouncing",
    "Precipitating",
    "Prestidigitating",
    "Processing",
    "Proofing",
    "Propagating",
    "Puttering",
    "Puzzling",
    "Quantumizing",
    "Razzle-dazzling",
    "Razzmatazzing",
    "Recombobulating",
    "Reticulating",
    "Roosting",
    "Ruminating",
    "Sautéing",
    "Scampering",
    "Schlepping",
    "Scurrying",
    "Sketching",
    "Slithering",
    "Smooshing",
    "Sock-hopping",
    "Spelunking",
    "Spinning",
    "Sprouting",
    "Stewing",
    "Sublimating",
    "Swirling",
    "Swooping",
    "Symbioting",
    "Synthesizing",
    "Tempering",
    "Thinking",
    "Thundering",
    "Tinkering",
    "Tomfoolering",
    "Topsy-turvying",
    "Transfiguring",
    "Transmuting",
    "Twisting",
    "Undulating",
    "Unfurling",
    "Unravelling",
    "Vibing",
    "Waddling",
    "Wandering",
    "Warping",
    "Whatchamacalliting",
    "Whirlpooling",
    "Whirring",
    "Whisking",
    "Wibbling",
    "Working",
    "Wrangling",
    "Zesting",
    "Zigzagging",
];

/// Cell file stems, in atlas order (directions row-major, then reactions row-major).
pub const CELLS: &[&str] = &[
    "look-up-left",
    "look-up",
    "look-up-right",
    "look-left",
    "look-center",
    "look-right",
    "look-down-left",
    "look-down",
    "look-down-right",
    "react-calm",
    "react-heart",
    "react-sparkle",
    "react-curious",
    "react-star",
    "react-blush",
    "react-sleepy",
    "react-dizzy",
    "react-laugh",
];

pub const LOOK_CENTER: usize = 4;
/// Grounded look-around order (clockwise from left).
const LOOK_CYCLE: [usize; 8] = [3, 0, 1, 2, 5, 8, 7, 6];
/// Airborne reaction beats, one per hop: sparkle, star, laugh, heart.
const REACTION_CYCLE: [usize; 4] = [11, 13, 17, 10];

const CELL_BYTES: [&[u8]; 18] = [
    include_bytes!("../resources/mascot/look-up-left.png"),
    include_bytes!("../resources/mascot/look-up.png"),
    include_bytes!("../resources/mascot/look-up-right.png"),
    include_bytes!("../resources/mascot/look-left.png"),
    include_bytes!("../resources/mascot/look-center.png"),
    include_bytes!("../resources/mascot/look-right.png"),
    include_bytes!("../resources/mascot/look-down-left.png"),
    include_bytes!("../resources/mascot/look-down.png"),
    include_bytes!("../resources/mascot/look-down-right.png"),
    include_bytes!("../resources/mascot/react-calm.png"),
    include_bytes!("../resources/mascot/react-heart.png"),
    include_bytes!("../resources/mascot/react-sparkle.png"),
    include_bytes!("../resources/mascot/react-curious.png"),
    include_bytes!("../resources/mascot/react-star.png"),
    include_bytes!("../resources/mascot/react-blush.png"),
    include_bytes!("../resources/mascot/react-sleepy.png"),
    include_bytes!("../resources/mascot/react-dizzy.png"),
    include_bytes!("../resources/mascot/react-laugh.png"),
];

static SYSTEM_REDUCE_MOTION: AtomicBool = AtomicBool::new(false);

/// Cached host Reduce Motion preference, refreshed by `views::view` from `Cx`.
pub fn note_system_reduced_motion(reduced: bool) {
    SYSTEM_REDUCE_MOTION.store(reduced, Ordering::Relaxed);
}

pub fn system_reduced_motion() -> bool {
    SYSTEM_REDUCE_MOTION.load(Ordering::Relaxed)
}

/// Predecoded mascot cells, loaded once at state bootstrap.
pub struct MascotImages {
    cells: Vec<Image>,
    _cache: ImageCache,
}

impl MascotImages {
    pub fn load() -> Self {
        let cache = ImageCache::new(Arc::new(|| {}));
        let cells: Vec<Image> = CELL_BYTES
            .iter()
            .map(|bytes| {
                let image = cache.load(bytes.to_vec());
                let _ = image.wait();
                image
            })
            .collect();
        debug_assert_eq!(cells.len(), CELLS.len());
        Self {
            cells,
            _cache: cache,
        }
    }

    pub fn image(&self, cell: usize) -> Option<&Image> {
        self.cells.get(cell)
    }

    #[cfg(test)]
    pub fn loaded_count(&self) -> usize {
        self.cells.len()
    }
}

/// A quantized animation frame. Quantization keeps `poll` change detection stable while still
/// yielding crisp 30 fps motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkingSample {
    pub cell: usize,
    pub verb_index: usize,
    pub dx_tenths: i32,
    pub dy_tenths: i32,
    pub sx_percent: i32,
    pub sy_percent: i32,
}

impl WorkingSample {
    pub fn dx(&self) -> f32 {
        self.dx_tenths as f32 / 10.0
    }

    pub fn dy(&self) -> f32 {
        self.dy_tenths as f32 / 10.0
    }

    pub fn sx(&self) -> f32 {
        self.sx_percent as f32 / 100.0
    }

    pub fn sy(&self) -> f32 {
        self.sy_percent as f32 / 100.0
    }

    /// Affine `[a, b, c, d, tx, ty]`: scale about center, then translate (dy is negative = up).
    pub fn transform(&self) -> [f32; 6] {
        [self.sx(), 0.0, 0.0, self.sy(), self.dx(), self.dy()]
    }
}

pub fn verb_interval(reduce_motion: bool) -> f64 {
    if reduce_motion {
        REDUCED_VERB_INTERVAL
    } else {
        VERB_INTERVAL
    }
}

pub fn verb_index_at(clock: f64, reduce_motion: bool) -> usize {
    let t = clock.max(0.0);
    ((t / verb_interval(reduce_motion)).floor() as usize) % VERBS.len()
}

/// The working row label: rotating verb plus an ellipsis, or "Stopping…".
pub fn working_label(clock: f64, stopping: bool, reduce_motion: bool) -> String {
    if stopping {
        return "Stopping…".into();
    }
    format!("{}…", VERBS[verb_index_at(clock, reduce_motion)])
}

fn quantize(cell: usize, verb_index: usize, dx: f64, dy: f64, sx: f64, sy: f64) -> WorkingSample {
    WorkingSample {
        cell,
        verb_index,
        dx_tenths: (dx * 10.0).round() as i32,
        dy_tenths: (dy * 10.0).round() as i32,
        sx_percent: (sx * 100.0).round() as i32,
        sy_percent: (sy * 100.0).round() as i32,
    }
}

/// Pure mascot sampler. `clock` is seconds; `stopping` shows the calm center frame; system
/// Reduce Motion freezes on the center frame and swaps verbs at half speed.
pub fn sample_working(clock: f64, stopping: bool, reduce_motion: bool) -> WorkingSample {
    let verb_index = verb_index_at(clock, reduce_motion);
    if stopping || reduce_motion {
        return WorkingSample {
            cell: LOOK_CENTER,
            verb_index,
            dx_tenths: 0,
            dy_tenths: 0,
            sx_percent: 100,
            sy_percent: 100,
        };
    }
    let t = clock.max(0.0);
    let cycle = (t / HOP_PERIOD).floor() as i64;
    let phase = (t / HOP_PERIOD).fract();
    let sway = (std::f64::consts::TAU * t / HOP_PERIOD).sin() * SWAY;
    if phase < HOP_AIR_FRACTION {
        let p = phase / HOP_AIR_FRACTION;
        let arc = (std::f64::consts::PI * p).sin();
        let height = arc * HOP_HEIGHT;
        let sx = 1.0 - 0.03 * arc;
        let sy = 1.0 + 0.06 * arc;
        let cell = REACTION_CYCLE[cycle.rem_euclid(4) as usize];
        quantize(cell, verb_index, sway, -height, sx, sy)
    } else {
        let q = (phase - HOP_AIR_FRACTION) / (1.0 - HOP_AIR_FRACTION);
        let settle = (1.0 - q).powi(2);
        let sx = 1.0 + 0.045 * settle;
        let sy = 1.0 - 0.08 * settle;
        let cell = LOOK_CYCLE[cycle.rem_euclid(8) as usize];
        quantize(cell, verb_index, sway, 0.0, sx, sy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verb_table_has_all_source_verbs_in_order() {
        assert_eq!(VERBS.len(), 179);
        assert_eq!(VERBS[0], "Accomplishing");
        assert_eq!(VERBS[3], "Architecting");
        assert_eq!(VERBS[5], "Beaming");
        assert_eq!(VERBS[VERBS.len() - 1], "Zigzagging");
        assert!(VERBS.contains(&"Flambéing"));
        assert!(VERBS.contains(&"Sautéing"));
        assert!(VERBS.contains(&"Dilly-dallying"));
        let mut unique = VERBS.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), VERBS.len());
    }

    #[test]
    fn verbs_rotate_every_2_8_seconds_and_slower_under_reduce_motion() {
        assert_eq!(verb_index_at(0.0, false), 0);
        assert_eq!(verb_index_at(2.79, false), 0);
        assert_eq!(verb_index_at(2.8, false), 1);
        assert_eq!(verb_index_at(14.65, false), 5);
        assert_eq!(VERBS[verb_index_at(14.65, false)], "Beaming");
        assert_eq!(
            verb_index_at(VERB_INTERVAL * VERBS.len() as f64 + 0.01, false),
            0
        );
        assert_eq!(verb_index_at(3.0, true), 0);
        assert_eq!(verb_index_at(5.6, true), 1);
        assert_eq!(verb_index_at(5.6, false), 2);
        assert_eq!(working_label(14.65, false, false), "Beaming…");
        assert_eq!(working_label(14.65, true, false), "Stopping…");
        assert_eq!(working_label(3.0, false, true), "Accomplishing…");
    }

    #[test]
    fn sampler_performs_look_around_hops_and_reaction_beats() {
        // Each grounded window shows the next compass direction, sweeping all eight.
        let cells: Vec<usize> = (0..8)
            .map(|cycle| {
                let t = (cycle as f64) * HOP_PERIOD + 0.7;
                sample_working(t, false, false).cell
            })
            .collect();
        assert_eq!(cells, LOOK_CYCLE.to_vec());
        // Hop begins at each 1.2 s cycle; apex uses the reaction beat for that cycle.
        for (cycle, expected) in [11usize, 13, 17, 10].into_iter().enumerate() {
            let t = (cycle as f64) * HOP_PERIOD + HOP_AIR_FRACTION * HOP_PERIOD * 0.5;
            let sample = sample_working(t, false, false);
            assert_eq!(sample.cell, expected, "cycle {cycle}");
            assert!(
                sample.dy_tenths < -40,
                "apex should be airborne: {sample:?}"
            );
            assert!(sample.sy_percent > 100, "air stretch: {sample:?}");
            assert!(sample.sx_percent < 100, "air narrow: {sample:?}");
        }
        // Landing squash recovers to neutral before the next hop.
        let landing = sample_working(HOP_AIR_FRACTION * HOP_PERIOD + 0.02, false, false);
        assert!(landing.sy_percent < 100, "landing squash: {landing:?}");
        assert!(landing.sx_percent > 100, "landing widen: {landing:?}");
        let late = sample_working(HOP_PERIOD - 0.05, false, false);
        assert!(late.sy_percent >= 92 && late.sy_percent <= 100);
        // Sway stays bounded inside the hop viewport.
        for step in 0..120 {
            let sample = sample_working(step as f64 / 30.0, false, false);
            assert!(sample.dx().abs() <= 1.3);
            assert!(sample.dy() >= -5.6 && sample.dy() <= 0.0);
        }
    }

    #[test]
    fn stopping_and_reduce_motion_freeze_on_the_calm_center_frame() {
        for (clock, stopping, reduce) in [
            (14.65, true, false),
            (14.65, false, true),
            (0.0, true, true),
        ] {
            let sample = sample_working(clock, stopping, reduce);
            assert_eq!(sample.cell, LOOK_CENTER);
            assert_eq!(sample.dx_tenths, 0);
            assert_eq!(sample.dy_tenths, 0);
            assert_eq!(sample.sx_percent, 100);
            assert_eq!(sample.sy_percent, 100);
        }
    }

    #[test]
    fn all_eighteen_cells_are_embedded_and_decode() {
        let images = MascotImages::load();
        assert_eq!(images.loaded_count(), CELLS.len());
        assert_eq!(CELLS.len(), 18);
        for index in 0..CELLS.len() {
            assert!(images.image(index).is_some(), "cell {index} missing");
        }
    }
}
