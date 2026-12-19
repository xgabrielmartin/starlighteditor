use std::f32::consts::TAU;
use std::time::Duration;

pub(crate) const FRAME: Duration = Duration::from_micros(1_000_000 / 24);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Off,
    Galaxy(u8),
}

const SKIES: [&[u8]; 7] = [
    include_bytes!("../galaxy_bg.bin"),
    include_bytes!("../skies/starlight2.bin"),
    include_bytes!("../skies/starlight3.bin"),
    include_bytes!("../skies/starlight4.bin"),
    include_bytes!("../skies/starlight5.bin"),
    include_bytes!("../skies/starlight6.bin"),
    include_bytes!("../skies/starlight7.bin"),
];
const GREEN_ONLY: [bool; 7] = [false, false, false, false, false, true, false];
const STARS_ONLY: [bool; 7] = [false, false, true, false, false, false, false];
const REMOVED: [&str; 3] = ["galaxy2", "galaxy3", "galaxy4"];
const SKY_NAMES: [&str; 7] = ["starlight1", "starlight2", "starlight3", "starlight4", "starlight5", "starlight6", "starlight7"];
pub(crate) const OLD_SKY_NAMES: [&str; 7] = ["galaxy", "galaxy5", "galaxy6", "galaxy7", "galaxy8", "galaxy9", "galaxy10"];
pub(crate) const SKY_LABELS: [&str; 7] = ["Starlight 1", "Starlight 2", "Starlight 3", "Starlight 4", "Starlight 5", "Starlight 6", "Starlight 7"];
pub(crate) const KINDS_COUNT: usize = 1 + SKIES.len();

impl Kind {
    pub(crate) fn all() -> impl Iterator<Item = Kind> {
        [Kind::Off].into_iter().chain((0..SKIES.len() as u8).map(Kind::Galaxy))
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Off => "off",
            Kind::Galaxy(n) => SKY_LABELS[n as usize],
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Kind::Off => "off",
            Kind::Galaxy(n) => SKY_NAMES[n as usize],
        }
    }
    pub(crate) fn parse(s: &str) -> Option<Kind> {
        match s {
            "off" => Some(Kind::Off),
            _ if REMOVED.contains(&s) => Some(Kind::Galaxy(0)),
            _ => SKY_NAMES
                .iter()
                .chain(OLD_SKY_NAMES.iter())
                .chain(SKY_LABELS.iter())
                .position(|n| n.eq_ignore_ascii_case(s))
                .map(|i| Kind::Galaxy((i % SKY_NAMES.len()) as u8)),
        }
    }
    pub(crate) fn next(self) -> Kind {
        match self {
            Kind::Off => Kind::Galaxy(0),
            Kind::Galaxy(n) => Kind::Galaxy((n + 1) % SKIES.len() as u8),
        }
    }
    pub(crate) fn index(self) -> usize {
        match self {
            Kind::Off => 0,
            Kind::Galaxy(n) => 1 + n as usize,
        }
    }
}

pub(crate) const LEVELS: u8 = 10;
const STRENGTH: [f32; 10] = [0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0];
const SPEED: [f32; 10] = [0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0];

fn strength(level: u8) -> f32 {
    STRENGTH[(level.clamp(1, LEVELS) - 1) as usize]
}

pub(crate) fn speed(level: u8) -> f32 {
    SPEED[(level.clamp(1, LEVELS) - 1) as usize]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cell {
    pub(crate) ch: char,
    pub(crate) fg: u32,
    pub(crate) bg: u32,
}

pub(crate) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn seed_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x5eed, |d| d.as_nanos() as u64)
}

pub(crate) struct Backdrop {
    pub(crate) kind: Kind,
    pub(crate) levels: [Levels; KINDS_COUNT],
    pub(crate) transparent: bool,
    pub(crate) stamp: u64,
    galaxy: Galaxy,
    size: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Levels {
    pub(crate) intensity: u8,
    pub(crate) speed: u8,
}

pub(crate) const DEFAULT_LEVELS: [Levels; KINDS_COUNT] = {
    let mut v = [Levels { intensity: 10, speed: 3 }; KINDS_COUNT];
    v[0] = Levels { intensity: 4, speed: 5 };
    v
};

impl Backdrop {
    pub(crate) fn intensity(&self) -> u8 {
        self.levels[self.kind.index()].intensity
    }
    pub(crate) fn speed(&self) -> u8 {
        self.levels[self.kind.index()].speed
    }
    pub(crate) fn set_intensity(&mut self, v: u8) {
        self.levels[self.kind.index()].intensity = v.clamp(1, LEVELS);
    }
    pub(crate) fn set_speed(&mut self, v: u8) {
        self.levels[self.kind.index()].speed = v.clamp(1, LEVELS);
    }

    pub(crate) fn new() -> Backdrop {
        let seed = seed_now();
        Backdrop {
            kind: Kind::Galaxy(0),
            levels: DEFAULT_LEVELS,
            transparent: false,
            stamp: 0,
            galaxy: Galaxy::new(seed),
            size: (0, 0),
        }
    }

    pub(crate) fn animating(&self) -> bool {
        self.kind != Kind::Off
    }

    pub(crate) fn resize(&mut self, cols: usize, rows: usize) {
        if self.size != (cols, rows) {
            self.size = (cols, rows);
            self.stamp += 1;
            self.galaxy.resize(cols, rows);
        }
    }

    pub(crate) fn advance(&mut self, dt: f32) -> bool {
        let dt = dt.min(0.25) * speed(self.speed());
        let changed = match self.kind {
            Kind::Off => false,
            Kind::Galaxy(n) => {
                self.galaxy.use_sky(n);
                self.galaxy.advance(dt)
            }
        };
        if changed {
            self.stamp += 1;
        }
        changed
    }

    pub(crate) fn layer(&mut self, base: u32, dim: f32, out: &mut Vec<Cell>) {
        if let Kind::Galaxy(n) = self.kind {
            self.galaxy.use_sky(n);
            self.galaxy.ensure_field();
        }
        let (cols, rows) = self.size;
        out.clear();
        out.resize(cols * rows, Cell { ch: ' ', fg: base, bg: base });
        let s = strength(self.intensity()) * dim;
        match self.kind {
            Kind::Off => {}
            Kind::Galaxy(n) => {
                let stars_only = STARS_ONLY[n as usize];
                let black = stars_only && !self.transparent;
                let nebula = !stars_only && !(self.transparent && !cfg!(target_os = "macos"));
                self.galaxy.paint(base, s, nebula, black, out);
            }
        }
    }
}

const CLASSES: usize = 10;
const KINDS: usize = 9;
const STOPS: usize = 6;
const LV: usize = 9;
const CLOUDS: usize = 4;
const SIZE_BANDS: [(usize, usize); 6] = [(7, 9), (6, 8), (4, 6), (3, 5), (2, 3), (0, 2)];
const TWINKLE: (f32, f32) = (0.12, 1.07);
const SIZE_BELOW: [f32; 4] = [0.05, 0.22, 0.50, 0.992];
const BIG_CIRCLE_CHANCE: f32 = 0.30;
const GIANT_SHARE: f32 = 0.09;
const GIANT_MIN_MAG: f32 = 0.20;
const LIFT: f32 = 0.18;
const FLOOR_STEP: usize = 1;
const MIN_GAP: f32 = 21.0;
const SHOWER_OF_THREE: f32 = 0.35;
const SHOWER_STAGGER: (f32, f32) = (0.15, 1.1);
const FIRST_AT: f32 = 6.0;
const METEOR_SPEED: (f32, f32) = (5.5, 7.0);
const SPREAD: (usize, usize) = (2, 6);
const TRAIL: usize = 4;
const FLARE_FALL: f32 = 3.0;

const BRAILLE: [char; 8] = ['\u{2801}', '\u{2802}', '\u{2804}', '\u{2840}', '\u{2808}', '\u{2810}', '\u{2820}', '\u{2880}'];
const SIZED: [char; 4] = ['.', '·', '∙', '•'];
const GIANT: [char; 5] = ['✧', '☆', '✦', '★', '✴'];
const HEAD: char = '✦';
const TRAIL_GLYPHS: [(f32, char); 5] = [(0.42, '•'), (0.24, '∙'), (0.15, '·'), (0.09, '.'), (0.0, ' ')];

const STAR_COLORS: [[u32; STOPS]; KINDS] = [
    [0x4a0b1b, 0x6e1129, 0x931a38, 0xb8284a, 0xdd4a66, 0xf58a9c],
    [0x6b4d0c, 0x9a7213, 0xc79a1c, 0xe6b930, 0xf7d25f, 0xfff0b3],
    [0x14214f, 0x1d3377, 0x2b4aa3, 0x3f66d0, 0x6b91ee, 0xa9c2ff],
    [0x4a4a55, 0x7b7b88, 0xa9a9b6, 0xd2d2dc, 0xeeeef5, 0xffffff],
    [0x2e1058, 0x44198a, 0x5e2cb8, 0x7a4fd9, 0x9d7cf0, 0xc8b4ff],
    [0x123a1c, 0x1b5a2a, 0x2a8040, 0x45a85c, 0x71cc86, 0xaef0bd],
    [0x0a4a66, 0x0c6e96, 0x1294c4, 0x2cb8ea, 0x6fd6ff, 0xbdeeff],
    [0x16604f, 0x23917b, 0x3cc2a6, 0x62e6c6, 0x9bf7de, 0xd4fff2],
    [0x0b4647, 0x106d6f, 0x1a9a9a, 0x2ec4c0, 0x63e3dc, 0xb0f7f2],
];

const PHOTO_W: usize = 168;
const PHOTO_H: usize = 112;

fn hash01(seed: u64, a: u64, b: u64) -> f32 {
    let mut z = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(a.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(b.wrapping_mul(0x94D0_49BB_1331_11EB).wrapping_add(0x2545_F491_4F6C_DD1D));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64 / (1u64 << 53) as f64) as f32
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn photo_at(photo: &[u8], cols: usize, rows: usize, x: usize, y: usize) -> [f32; 3] {
    let (win_w, win_h) = (cols as f32, 2.0 * rows as f32);
    let (img_w, img_h) = (PHOTO_W as f32, PHOTO_H as f32);
    let scale = (win_w / img_w).max(win_h / img_h);
    let (u, v) = ((x as f32 + 0.5) / scale + (img_w - win_w / scale) / 2.0, (2.0 * (y as f32 + 0.5)) / scale + (img_h - win_h / scale) / 2.0);
    let (u, v) = ((u - 0.5).clamp(0.0, img_w - 1.001), (v - 0.5).clamp(0.0, img_h - 1.001));
    let (iu, iv, fu, fv) = (u.floor() as usize, v.floor() as usize, u.fract(), v.fract());
    let px = |i: usize, j: usize, c: usize| f32::from(photo.get((j * PHOTO_W + i) * 3 + c).copied().unwrap_or(0));
    std::array::from_fn(|c| lerp(lerp(px(iu, iv, c), px(iu + 1, iv, c), fu), lerp(px(iu, iv + 1, c), px(iu + 1, iv + 1, c), fu), fv))
}

fn photo_clouds([r, g, b]: [f32; 3]) -> [f32; CLOUDS] {
    const AT: [(f32, f32); CLOUDS] = [(10.0, 60.0), (295.0, 55.0), (232.0, 38.0), (188.0, 32.0)];
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let hue = if d <= 0.0 {
        230.0
    } else if hi == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if hi == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let mut w = [0.0f32; CLOUDS];
    for (j, &(center, reach)) in AT.iter().enumerate() {
        let gap = (hue - center).abs();
        w[j] = (1.0 - gap.min(360.0 - gap) / reach).max(0.0);
    }
    let total: f32 = w.iter().sum();
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let strength = (lum / 95.0).clamp(0.0, 1.0).powf(0.6);
    if total <= 0.0 {
        return [0.0, 0.0, strength, 0.0];
    }
    w.map(|v| v / total * strength)
}

#[derive(Clone, Copy)]
struct Star {
    x: u16,
    y: u16,
    mag: f32,
    size: u8,
    kind: u8,
    #[allow(dead_code)]
    band: u8,
    rate: f32,
    p1: f32,
    p2: f32,
    dot: u8,
}

fn star_level(s: &Star, t: f32, flare: f32) -> f32 {
    let tw = (0.5 + 0.5 * (TAU * s.rate * t + s.p1).sin() * (TAU * 0.41 * s.rate * t + s.p2).sin()) * 1.25;
    let tw = tw.clamp(0.0, 1.0);
    let amp = 0.38;
    let flicker = (tw - 0.5) * 2.0 * amp * (0.30 + 0.70 * s.mag.sqrt());
    (s.mag * 0.62 + 0.12 + flicker + 0.55 * flare).clamp(0.0, 1.0)
}

fn sticky(shown: &mut u8, want: usize, top: usize) -> usize {
    let have = *shown as usize;
    let now = if want == 0 || want == top || want.abs_diff(have) >= 2 { want } else { have };
    *shown = now as u8;
    now
}

fn glyph_of(s: &Star) -> char {
    match s.size {
        0 => BRAILLE[s.dot as usize % 8],
        5 => GIANT[s.dot as usize % GIANT.len()],
        n => SIZED[n as usize - 1],
    }
}

const BIG_GAP: u16 = 8;

const STAR_GAP: u16 = 2;

fn space_out(stars: &mut Vec<Star>) {
    let mut kept: Vec<Star> = Vec::with_capacity(stars.len());
    for s in stars.drain(..) {
        let crowded = kept.iter().rev().take_while(|k| k.y + 1 >= s.y).any(|k| {
            k.y == s.y && s.x - k.x < STAR_GAP
        });
        if !crowded {
            kept.push(s);
        }
    }
    *stars = kept;
}

fn spread_big_stars(stars: &mut [Star]) {
    let mut last: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    for s in stars.iter_mut() {
        if s.size < 4 {
            continue;
        }
        match last.get(&s.y) {
            Some(&x) if s.x - x < BIG_GAP => {
                s.size = 1;
                s.mag = s.mag.min(SIZE_BELOW[1]);
            }
            _ => {
                last.insert(s.y, s.x);
            }
        }
    }
}

struct Field {
    cols: usize,
    stars: Vec<Star>,
    photo: Vec<[f32; 3]>,
}

impl Field {
    fn new(cols: usize, rows: usize, seed: u64, sky: u8) -> Field {
        let photo = SKIES[sky as usize];
        let mut field = Field { cols, stars: Vec::new(), photo: Vec::with_capacity(cols * rows) };
        let aspect = 2.0 * rows as f32 / cols.max(1) as f32;
        for y in 0..rows {
            for x in 0..cols {
                let idx = (y * cols + x) as u64;
                let px = (x as f32 + 0.5) / cols as f32 - 0.5;
                let py = ((y as f32 + 0.5) / rows as f32 - 0.5) * aspect;
                let (cx, cy) = (0.03, -0.01);
                let dc = (((px - cx) / 0.15).powi(2) + ((py - cy) / 0.15f32.min(0.40 * aspect)).powi(2)).sqrt();
                let rgb = photo_at(photo, cols, rows, x, y);
                let hollow = if sky == 0 {
                    (-dc.powi(3)).exp()
                } else {
                    let lum = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
                    ((lum - 35.0) / 90.0).clamp(0.0, 1.0)
                };
                let cloud = photo_clouds(rgb);
                field.photo.push(rgb);

                let p = if STARS_ONLY[sky as usize] { 0.20 } else { 0.15 + 0.16 * cloud.iter().sum::<f32>().min(1.0) + 0.14 * hollow };
                let (u1, u2, u3, u4) = (hash01(seed, idx, 1), hash01(seed, idx, 2), hash01(seed, idx, 3), hash01(seed, idx, 4));
                if u1 >= p {
                    continue;
                }
                let mag = (u2.powf(2.3) + 0.30 * hollow * u2).clamp(0.0, 1.0);
                let mut size = SIZE_BELOW.iter().position(|&b| mag < b).unwrap_or(4) as u8;
                if size == 4 && hash01(seed, idx, 18) > BIG_CIRCLE_CHANCE {
                    size = 3;
                }
                let mut dot = (hash01(seed, idx, 16) * 8.0) as u8 % 8;
                if u3 < GIANT_SHARE && mag > GIANT_MIN_MAG {
                    size = 5;
                    let big = (mag - GIANT_MIN_MAG) / (1.0 - GIANT_MIN_MAG);
                    dot = ((big * 3.0 + hash01(seed, idx, 17) * 2.0) as usize).min(GIANT.len() - 1) as u8;
                }
                let w = [
                    0.24 * (1.0 - hollow) + 0.04 * hollow,
                    0.07,
                    0.14 + 0.60 * hollow,
                    0.06 + 0.18 * hollow,
                    0.15,
                    0.07 * (1.0 - hollow) + 0.02 * hollow,
                    0.08 + 0.08 * hollow,
                    0.07 + 0.08 * hollow,
                    0.07 + 0.08 * hollow,
                ];
                let total: f32 = w.iter().sum();
                let mut acc = 0.0;
                let mut kind = 3;
                for (k, wk) in w.iter().enumerate() {
                    acc += wk / total;
                    if u4 <= acc {
                        kind = k as u8;
                        break;
                    }
                }
                if GREEN_ONLY[sky as usize] {
                    kind = [5, 7, 8, 3, 5, 8, 8, 7, 8][kind as usize];
                }
                let h = |salt: u64| hash01(seed, idx, 10 + salt);
                let (lo, hi) = SIZE_BANDS[size as usize];
                let band = (lo + (h(0) * (hi - lo + 1) as f32) as usize).min(hi) as u8;
                field.stars.push(Star {
                    x: x as u16,
                    y: y as u16,
                    mag,
                    size,
                    kind,
                    band,
                    rate: lerp(TWINKLE.0, TWINKLE.1, (f32::from(band) / (CLASSES - 1) as f32).powf(1.15)) * lerp(0.7, 1.3, h(1)),
                    p1: h(2) * TAU,
                    p2: h(3) * TAU,
                    dot,
                });
            }
        }
        if sky != 0 {
            spread_big_stars(&mut field.stars);
        }
        if STARS_ONLY[sky as usize] {
            space_out(&mut field.stars);
        }
        field
    }
}

struct Meteor {
    start: f32,
    path: Vec<(u16, u16)>,
    speed: f32,
    s: f32,
}

struct Galaxy {
    seed: u64,
    cols: usize,
    rows: usize,
    sky: u8,
    field: Option<Field>,
    ramp: [[u32; LV]; KINDS],
    trail: (u32, u32),
    sky_colors: Option<((u32, u32, bool), Vec<u32>)>,
    steps: Vec<u8>,
    flare: Vec<f32>,
    meteors: Vec<Meteor>,
    trails: Vec<(u16, u16, char, f32)>,
    spawned: u64,
    last_meteor: f32,
    time: f32,
}

impl Galaxy {
    fn new(seed: u64) -> Galaxy {
        let mut ramp = [[0u32; LV]; KINDS];
        for (r, shades) in ramp.iter_mut().zip(STAR_COLORS.iter()) {
            for (s, v) in r.iter_mut().enumerate() {
                let pos = s as f32 / (LV - 1) as f32 * (STOPS - 1) as f32;
                let i = (pos.floor() as usize).min(STOPS - 2);
                *v = mix(shades[i], shades[i + 1], pos - i as f32);
            }
        }
        let trail = (ramp[6][6], STAR_COLORS[3][STOPS - 1]);
        Galaxy {
            seed,
            cols: 0,
            rows: 0,
            sky: 0,
            field: None,
            ramp,
            trail,
            sky_colors: None,
            steps: Vec::new(),
            flare: Vec::new(),
            meteors: Vec::new(),
            trails: Vec::new(),
            spawned: 0,
            last_meteor: FIRST_AT - MIN_GAP,
            time: 0.0,
        }
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        self.cols = cols;
        self.rows = rows;
        self.field = None;
    }

    fn use_sky(&mut self, sky: u8) {
        if self.sky != sky {
            self.sky = sky;
            self.field = None;
        }
    }

    fn ensure_field(&mut self) {
        if self.field.is_none() && self.cols > 0 && self.rows > 0 {
            let f = Field::new(self.cols, self.rows, self.seed, self.sky);
            self.steps = vec![0; f.stars.len()];
            self.flare = vec![0.0; f.stars.len()];
            self.meteors.clear();
            self.sky_colors = None;
            self.field = Some(f);
        }
    }

    fn advance(&mut self, dt: f32) -> bool {
        self.ensure_field();
        self.time += dt;
        let t = self.time;
        let streaks = !self.trails.is_empty();
        self.move_meteors(dt);
        let mut changed = streaks || !self.trails.is_empty();
        let Some(field) = &self.field else { return changed };
        for (i, s) in field.stars.iter().enumerate() {
            let level = star_level(s, t, self.flare[i]);
            let want = ((LIFT + (1.0 - LIFT) * level) * (LV - 1) as f32).round() as usize;
            let before = self.steps[i];
            sticky(&mut self.steps[i], want.clamp(FLOOR_STEP, LV - 1), LV - 1);
            changed |= self.steps[i] != before;
        }
        changed
    }

    fn move_meteors(&mut self, dt: f32) {
        let t = self.time;
        self.trails.clear();
        for m in &mut self.meteors {
            if t >= m.start {
                m.s += m.speed * dt;
            }
        }
        self.meteors.retain(|m| (m.s as usize) < m.path.len() + TRAIL);
        if self.meteors.is_empty() && t - self.last_meteor >= MIN_GAP {
            self.last_meteor = t;
            self.start_shower(t);
        }
        for f in &mut self.flare {
            *f = (*f - FLARE_FALL * dt).max(0.0);
        }
        let Some(field) = &self.field else { return };
        for m in self.meteors.iter().filter(|m| t >= m.start) {
            let step = m.s as usize;
            for back in 0..=TRAIL {
                let Some(i) = step.checked_sub(back) else { continue };
                let Some(&(x, y)) = m.path.get(i) else { continue };
                let (glyph, v) = if back == 0 { (HEAD, 1.0) } else { (TRAIL_GLYPHS[back - 1].1, 1.0 - back as f32 / (TRAIL + 1) as f32) };
                self.trails.push((x, y, glyph, v));
            }
            if let Some(&(hx, hy)) = m.path.get(step) {
                for (i, st) in field.stars.iter().enumerate() {
                    if st.y == hy && st.x.abs_diff(hx) <= 1 {
                        self.flare[i] = 1.0;
                    }
                }
            }
        }
    }

    fn start_shower(&mut self, t: f32) {
        let seed = self.seed;
        let wave = self.spawned;
        let count = if hash01(seed, wave, 900) < SHOWER_OF_THREE { 3 } else { 2 };
        let first_right = hash01(seed, wave, 901) < 0.5;
        let mut start = t;
        for k in 0..count {
            let n = self.spawned;
            self.spawned += 1;
            let right = if k == 0 || hash01(seed, n, 902) < 0.5 { first_right } else { !first_right };
            if let Some(mut m) = self.plan(n, right) {
                m.start = start;
                self.meteors.push(m);
            }
            start += lerp(SHOWER_STAGGER.0, SHOWER_STAGGER.1, hash01(seed, n, 903));
        }
    }

    fn plan(&self, n: u64, right: bool) -> Option<Meteor> {
        let (cols, rows) = (self.cols, self.rows);
        if cols < 4 || rows < 3 {
            return None;
        }
        let seed = self.seed;
        let span = SPREAD.1 - SPREAD.0 + 1;
        let across = SPREAD.0 + (hash01(seed, n, 5) * span as f32) as usize % span;
        let x0 = (hash01(seed, n, 2) * cols as f32) as usize % cols;
        let y0 = (hash01(seed, n, 6) * (rows / 3).max(1) as f32) as usize;
        let mut path = Vec::new();
        for (i, y) in (y0..rows).enumerate() {
            let x = if right { Some(x0 + i * across) } else { x0.checked_sub(i * across) };
            match x.filter(|&x| x < cols) {
                Some(x) => path.push((x as u16, y as u16)),
                None => break,
            }
        }
        if path.len() < 3 {
            let x0 = if right { (hash01(seed, n, 3) * cols as f32 * 0.4) as usize } else { cols - 1 - (hash01(seed, n, 3) * cols as f32 * 0.4) as usize };
            path.clear();
            for (i, y) in (y0..rows).enumerate() {
                let x = if right { Some(x0 + i * across) } else { x0.checked_sub(i * across) };
                match x.filter(|&x| x < cols) {
                    Some(x) => path.push((x as u16, y as u16)),
                    None => break,
                }
            }
        }
        (path.len() >= 3).then(|| Meteor { start: 0.0, path, speed: lerp(METEOR_SPEED.0, METEOR_SPEED.1, hash01(seed, n, 4)), s: 0.0 })
    }

    fn paint(&mut self, base: u32, s: f32, nebula: bool, black: bool, out: &mut [Cell]) {
        let Some(field) = &self.field else { return };
        if field.photo.len() != out.len() {
            return;
        }
        let wash = if nebula { s } else { 0.0 };
        let star = (s * 1.6).min(1.0);
        let key = (base, wash.to_bits(), black);
        if self.sky_colors.as_ref().is_none_or(|(k, _)| *k != key) {
            let px = |p: f32| p.round().clamp(0.0, 255.0) as u32;
            let sky = field
                .photo
                .iter()
                .map(|&[r, g, b]| if black { 0x000000 } else { mix(base, (px(r) << 16) | (px(g) << 8) | px(b), wash) })
                .collect();
            self.sky_colors = Some((key, sky));
        }
        let Some((_, sky)) = &self.sky_colors else { return };
        for (cell, &bg) in out.iter_mut().zip(sky) {
            cell.bg = bg;
            cell.fg = bg;
        }
        for (i, st) in field.stars.iter().enumerate() {
            let step = self.steps.get(i).copied().unwrap_or(0) as usize;
            if step == 0 {
                continue;
            }
            let at = st.y as usize * field.cols + st.x as usize;
            let c = &mut out[at];
            c.ch = glyph_of(st);
            c.fg = mix(c.bg, self.ramp[st.kind as usize][step], star);
        }
        for &(cx, cy, glyph, v) in &self.trails {
            if glyph == ' ' {
                continue;
            }
            let at = cy as usize * field.cols + cx as usize;
            let hot = mix(self.trail.0, self.trail.1, (v * 1.25).min(1.0));
            let c = &mut out[at];
            c.ch = glyph;
            c.fg = mix(c.bg, hot, ((0.25 + v * 1.1) * star.max(0.6)).min(1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn galaxy_paints_stars() {
        let mut b = Backdrop::new();
        b.kind = Kind::Galaxy(0);
        b.set_intensity(10);
        b.resize(80, 24);
        for _ in 0..30 {
            b.advance(1.0 / 24.0);
        }
        let mut out = Vec::new();
        b.layer(0, 1.0, &mut out);
        assert_eq!(out.len(), 80 * 24);
        assert!(out.iter().filter(|c| c.ch != ' ').count() > 50);
    }
}

#[cfg(test)]
#[test]
#[ignore = "prints frames for eyeballing"]
fn meteor_frames_dump() {
    let mut g = Galaxy::new(7);
    g.resize(100, 30);
    let mut shown = 0;
    for _ in 0..(24 * 40) {
        g.advance(1.0 / 24.0);
        if !g.trails.is_empty() && shown < 40 {
            shown += 1;
            let mut grid = vec![vec!['.'; 100]; 30];
            for &(x, y, ch, _) in &g.trails {
                grid[y as usize][x as usize] = ch;
            }
            let ys: Vec<usize> = (0..30).filter(|&y| grid[y].iter().any(|&c| c != '.')).collect();
            println!("t={:.2} rows {:?}", g.time, ys);
            for y in ys {
                println!("{}", grid[y].iter().collect::<String>());
            }
        }
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;

    #[test]
    fn every_sky_draws_stars_and_shooting_stars() {
        let glyphs: Vec<char> = BRAILLE.iter().chain(SIZED.iter()).chain(GIANT.iter()).chain(TRAIL_GLYPHS.iter().map(|g| &g.1)).chain([HEAD].iter()).copied().collect();
        let mut fields = Vec::new();
        for n in 0..SKIES.len() as u8 {
            assert_eq!(SKIES[n as usize].len(), PHOTO_W * PHOTO_H * 3, "sky {n} has the wrong size");
            let mut b = Backdrop::new();
            b.kind = Kind::Galaxy(n);
            b.set_speed(7);
            b.resize(100, 30);
            let mut seen_meteor = false;
            for _ in 0..(24 * 15) {
                b.advance(1.0 / 24.0);
                if !b.galaxy.trails.is_empty() {
                    seen_meteor = true;
                }
                for m in &b.galaxy.meteors {
                    for w in m.path.windows(2) {
                        assert_eq!(w[1].1, w[0].1 + 1, "sky {n}: a shooting star skipped or repeated a row");
                    }
                }
            }
            assert!(seen_meteor, "sky {n}: no shooting star in 15 s");
            let mut out = Vec::new();
            b.layer(0, 1.0, &mut out);
            let stars: Vec<char> = out.iter().map(|c| c.ch).filter(|c| *c != ' ').collect();
            assert!(stars.len() > 150, "sky {n}: only {} stars", stars.len());
            assert!(stars.iter().all(|c| glyphs.contains(c)), "sky {n}: a glyph Galaxy doesn't use");
            fields.push(out.iter().map(|c| c.bg).collect::<Vec<u32>>());
        }
        for i in 0..fields.len() {
            if STARS_ONLY[i] {
                assert!(fields[i].iter().all(|&bg| bg == 0x000000), "sky {i} should be pure black");
                continue;
            }
            for j in i + 1..fields.len() {
                if !STARS_ONLY[j] {
                    assert_ne!(fields[i], fields[j], "Starlight {} and {} look the same", i + 1, j + 1);
                }
            }
        }
    }

    #[test]
    fn galaxies_cycle_and_keep_their_own_levels() {
        assert_eq!(Kind::Off.next(), Kind::Galaxy(0), "F5 from Off goes to Starlight 1");
        let mut k = Kind::Galaxy(0);
        for _ in 0..KINDS_COUNT * 2 {
            k = k.next();
            assert_ne!(k, Kind::Off, "F5 never lands on Off");
        }
        assert_eq!(Kind::Galaxy(6).next(), Kind::Galaxy(0), "F5 wraps Starlight 7 to Starlight 1");
        assert_eq!(Kind::parse("galaxy7"), Some(Kind::Galaxy(3)), "old names still load");
        assert_eq!(Kind::parse("starlight4"), Some(Kind::Galaxy(3)));
        assert_eq!(Kind::parse("Starlight 4"), Some(Kind::Galaxy(3)));
        assert_eq!(Kind::Galaxy(0).name(), "Starlight 1");
        assert_eq!(Kind::parse("galaxy2"), Some(Kind::Galaxy(0)), "a removed galaxy falls back to Galaxy");
        let mut b = Backdrop::new();
        b.kind = Kind::Galaxy(3);
        b.set_speed(5);
        b.kind = Kind::Galaxy(2);
        assert_eq!(b.speed(), 3, "each Starlight keeps its own speed (default 3)");
    }
}

#[cfg(test)]
#[test]
fn galaxy6_is_the_plain_black_one() {
    assert_eq!(SKY_LABELS[2], "Starlight 3");
    assert!(STARS_ONLY[2] && STARS_ONLY.iter().filter(|&&b| b).count() == 1);
}

#[cfg(test)]
#[test]
fn big_stars_keep_their_distance_and_galaxy6_is_even() {
    for sky in 1..SKIES.len() as u8 {
        let f = Field::new(160, 40, 7, sky);
        let mut big: Vec<(u16, u16)> = f.stars.iter().filter(|s| s.size >= 4).map(|s| (s.y, s.x)).collect();
        big.sort_unstable();
        for w in big.windows(2) {
            if w[0].0 == w[1].0 {
                assert!(w[1].1 - w[0].1 >= BIG_GAP, "sky {sky}: big stars at {:?} and {:?}", w[0], w[1]);
            }
        }
    }
    let f = Field::new(160, 40, 7, 2);
    let mut quads = [0usize; 4];
    for s in &f.stars {
        quads[usize::from(s.x >= 80) + 2 * usize::from(s.y >= 20)] += 1;
    }
    let mean = f.stars.len() as f32 / 4.0;
    assert!(quads.iter().all(|&q| (q as f32) < mean * 1.25), "uneven: {quads:?}");
}

#[cfg(test)]
#[test]
fn shooting_stars_come_in_showers_of_two_or_three() {
    let mut sizes = std::collections::HashSet::new();
    let (mut same, mut opposite) = (0, 0);
    for seed in 1..40u64 {
        let mut g = Galaxy::new(seed);
        g.resize(120, 40);
        g.ensure_field();
        let mut most = 0;
        for _ in 0..(24 * 30) {
            g.advance(1.0 / 24.0);
            most = most.max(g.meteors.len());
            if g.meteors.len() >= 2 {
                let dir = |m: &Meteor| m.path[1].0 > m.path[0].0;
                if dir(&g.meteors[0]) == dir(&g.meteors[1]) {
                    same += 1;
                } else {
                    opposite += 1;
                }
            }
        }
        if most > 0 {
            sizes.insert(most);
        }
        assert!(most <= 3, "seed {seed}: {most} shooting stars at once");
    }
    assert!(sizes.contains(&2) && sizes.contains(&3), "showers seen: {sizes:?}");
    assert!(same > 0 && opposite > 0, "directions: {same} same, {opposite} opposite");
}

#[cfg(test)]
#[test]
#[ignore = "writes the field to $DUMP for comparing with Urchin"]
fn dump_starlight1_field() {
    use std::fmt::Write as _;
    let f = Field::new(100, 30, 7, 0);
    let mut out = String::new();
    for s in &f.stars {
        let _ = writeln!(out, "{} {} {} {} {} {} {:.4}", s.x, s.y, s.size, s.kind, s.band, s.dot, s.mag);
    }
    for p in &f.photo {
        let _ = writeln!(out, "{:.2} {:.2} {:.2}", p[0], p[1], p[2]);
    }
    std::fs::write(std::env::var("DUMP").unwrap(), out).unwrap();
}

#[cfg(test)]
#[test]
fn starlight3_never_puts_stars_side_by_side() {
    let sky = STARS_ONLY.iter().position(|&b| b).unwrap() as u8;
    for seed in [1u64, 7, 42, 99] {
        let f = Field::new(180, 50, seed, sky);
        let mut at: Vec<(u16, u16)> = f.stars.iter().map(|s| (s.y, s.x)).collect();
        at.sort_unstable();
        for w in at.windows(2) {
            if w[0].0 == w[1].0 {
                assert!(w[1].1 - w[0].1 >= STAR_GAP, "seed {seed}: stars at {:?} and {:?}", w[0], w[1]);
            }
        }
        assert!(f.stars.len() > 180 * 50 / 8, "seed {seed}: only {} stars", f.stars.len());
    }
}

#[cfg(test)]
#[test]
fn starlight6_is_all_greens() {
    let f = Field::new(160, 40, 7, 5);
    assert!(f.stars.iter().all(|s| [3u8, 5, 7, 8].contains(&s.kind)), "a non-green star colour in Starlight 6");
    for p in &f.photo {
        assert!(p[1] >= p[2] - 1.0 && p[1] >= p[0] - 1.0, "not green: {p:?}");
    }
}

#[cfg(test)]
#[test]
fn nebula_stays_still_only_stars_twinkle() {
    for n in 0..SKIES.len() as u8 {
        let mut b = Backdrop::new();
        b.kind = Kind::Galaxy(n);
        b.resize(100, 30);
        b.advance(1.0 / 24.0);
        let (mut first, mut later) = (Vec::new(), Vec::new());
        b.layer(0x101010, 1.0, &mut first);
        for _ in 0..(24 * 8) {
            b.advance(1.0 / 24.0);
        }
        b.layer(0x101010, 1.0, &mut later);
        let bgs = |v: &[Cell]| v.iter().map(|c| c.bg).collect::<Vec<u32>>();
        assert_eq!(bgs(&first), bgs(&later), "Starlight {}: the sky colour changed", n + 1);
        assert_ne!(first.iter().map(|c| c.fg).collect::<Vec<_>>(), later.iter().map(|c| c.fg).collect::<Vec<_>>(), "Starlight {}: stars should twinkle", n + 1);
    }
}

#[cfg(test)]
#[test]
fn twinkles_alternate() {
    let mut g = Galaxy::new(7);
    g.resize(120, 40);
    g.ensure_field();
    let f = g.field.as_ref().unwrap();
    let stars = f.stars.clone();
    let mut worst: f32 = 0.0;
    for k in 0..200 {
        let t = k as f32 * 0.05;
        let base: Vec<f32> = stars.iter().map(|s| s.mag * 0.62 + 0.12).collect();
        let bright = stars.iter().zip(&base).filter(|(s, b)| star_level(s, t, 0.0) > **b + 0.15).count();
        worst = worst.max(bright as f32 / stars.len() as f32);
    }
    assert!(worst < 0.4, "{:.0}% of stars peaked together", worst * 100.0);
}
