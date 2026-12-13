use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: u32,
    pub bg: u32,
}

pub const LEVELS: u8 = 10;
const STRENGTH: [f64; 10] = [0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0];

fn level_index(level: u8) -> usize {
    usize::from(level.clamp(1, LEVELS) - 1)
}

fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn strength(level: u8) -> f64 {
    STRENGTH[level_index(level)]
}

pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let (x, y) = (f64::from((a >> shift) & 0xff), f64::from((b >> shift) & 0xff));
        (round(x + (y - x) * t) as u32) << shift
    };
    ch(16) | ch(8) | ch(0)
}

pub fn hash01(seed: u64, a: u64, b: u64) -> f64 {
    const P: u64 = 67_108_859;
    let mix = |h: u64| {
        let h = h % P;
        let h = (h * h + 11) % P;
        let h = (h * 40503 + h / 4093 + 7) % P;
        (h * h + 23) % P
    };
    mix(mix(mix(seed) + a) + b * 977 + 1) as f64 / P as f64
}

pub const SKY_W: usize = 168;
pub const SKY_H: usize = 112;
pub const SKY_BYTES: usize = SKY_W * SKY_H * 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkyFlags {
    pub core: bool,
    pub stars_only: bool,
    pub green_only: bool,
}

pub fn sky_flags(starlight_number: u8) -> SkyFlags {
    SkyFlags { core: starlight_number == 1, stars_only: starlight_number == 3, green_only: starlight_number == 6 }
}

const SPEED_STARS: [f64; 10] = [0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0];
const LV: usize = 9;
const LIFT: f64 = 0.18;
const TRAIL: usize = 4;
const BIG_GAP: usize = 8;
const STAR_GAP: usize = 2;
const MIN_GAP: f64 = 21.0;
const FIRST_AT: f64 = 6.0;
const FLARE_FALL: f64 = 3.0;
const SIZE_BELOW: [f64; 4] = [0.05, 0.22, 0.50, 0.992];
const SIZE_BANDS: [(usize, usize); 6] = [(7, 9), (6, 8), (4, 6), (3, 5), (2, 3), (0, 2)];
const BRAILLE: [char; 8] = ['\u{2801}', '\u{2802}', '\u{2804}', '\u{2840}', '\u{2808}', '\u{2810}', '\u{2820}', '\u{2880}'];
const SIZED: [char; 4] = ['.', '·', '∙', '•'];
const GIANT: [char; 5] = ['✧', '☆', '✦', '★', '✴'];
const HEAD: char = '✦';
const TRAIL_GLYPHS: [char; 4] = ['•', '∙', '·', '.'];
const GREEN_KIND: [usize; 9] = [5, 7, 8, 3, 5, 8, 8, 7, 8];
const STAR_COLORS: [[u32; 6]; 9] = [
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

#[derive(Clone, Copy)]
struct Star {
    x: usize,
    y: usize,
    mag: f64,
    size: usize,
    kind: usize,
    dot: usize,
    rate: f64,
    p1: f64,
    p2: f64,
}

struct Meteor {
    start: f64,
    speed: f64,
    s: f64,
    path: Vec<(usize, usize)>,
}

pub struct Stars {
    seed: u64,
    photo: Vec<u8>,
    flags: SkyFlags,
    cols: usize,
    rows: usize,
    rgb: Vec<[f64; 3]>,
    stars: Vec<Star>,
    steps: Vec<u8>,
    flare: Vec<f64>,
    meteors: Vec<Meteor>,
    trails: Vec<(usize, usize, char, f64)>,
    spawned: u64,
    last_meteor: f64,
    time: f64,
    ramp: [[u32; LV]; 9],
}

fn lum(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn clouds(rgb: [f64; 3]) -> f64 {
    const AT: [(f64, f64); 4] = [(10.0, 60.0), (295.0, 55.0), (232.0, 38.0), (188.0, 32.0)];
    let [r, g, b] = rgb;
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
    let w = AT.map(|(centre, reach)| {
        let gap = (hue - centre).abs();
        (1.0 - gap.min(360.0 - gap) / reach).max(0.0)
    });
    let total: f64 = w.iter().sum();
    let strength = (lum(rgb) / 95.0).clamp(0.0, 1.0).powf(0.6);
    if total <= 0.0 {
        return strength;
    }
    w.iter().fold(0.0, |sum, v| sum + v / total * strength)
}

fn star_level(st: &Star, t: f64, flare: f64) -> f64 {
    let tw = (0.5 + 0.5 * (TAU * st.rate * t + st.p1).sin() * (TAU * 0.41 * st.rate * t + st.p2).sin()) * 1.25;
    let tw = tw.clamp(0.0, 1.0);
    let flicker = (tw - 0.5) * 2.0 * 0.38 * (0.30 + 0.70 * st.mag.sqrt());
    (st.mag * 0.62 + 0.12 + flicker + 0.55 * flare).clamp(0.0, 1.0)
}

fn glyph_of(st: &Star) -> char {
    match st.size {
        0 => BRAILLE[st.dot % 8],
        5 => GIANT[st.dot % 5],
        n => SIZED[n - 1],
    }
}

fn rgb8(c: [f64; 3]) -> u32 {
    c.iter().fold(0, |out, v| (out << 8) | round(*v).clamp(0.0, 255.0) as u32)
}

impl Stars {
    pub fn new(seed: u32, photo: Vec<u8>, flags: SkyFlags) -> Stars {
        let mut ramp = [[0u32; LV]; 9];
        for (k, shades) in ramp.iter_mut().enumerate() {
            for (i, v) in shades.iter_mut().enumerate() {
                let pos = i as f64 / (LV - 1) as f64 * 5.0;
                let j = (pos.floor() as usize).min(4);
                *v = mix(STAR_COLORS[k][j], STAR_COLORS[k][j + 1], pos - j as f64);
            }
        }
        Stars {
            seed: u64::from(seed & 0x7fff_ffff),
            photo,
            flags,
            cols: 0,
            rows: 0,
            rgb: Vec::new(),
            stars: Vec::new(),
            steps: Vec::new(),
            flare: Vec::new(),
            meteors: Vec::new(),
            trails: Vec::new(),
            spawned: 0,
            last_meteor: FIRST_AT - MIN_GAP,
            time: 0.0,
            ramp,
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.cols = cols;
        self.rows = rows;
        self.meteors.clear();
        self.trails.clear();
        self.build_field();
    }

    fn photo_at(&self, x: usize, y: usize) -> [f64; 3] {
        let (win_w, win_h) = (self.cols as f64, 2.0 * self.rows as f64);
        let (img_w, img_h) = (SKY_W as f64, SKY_H as f64);
        let scale = (win_w / img_w).max(win_h / img_h);
        let u = (x as f64 + 0.5) / scale + (img_w - win_w / scale) / 2.0;
        let v = (2.0 * (y as f64 + 0.5)) / scale + (img_h - win_h / scale) / 2.0;
        let (u, v) = ((u - 0.5).clamp(0.0, img_w - 1.001), (v - 0.5).clamp(0.0, img_h - 1.001));
        let (iu, iv) = (u.floor() as usize, v.floor() as usize);
        let (fu, fv) = (u - iu as f64, v - iv as f64);
        let px = |i: usize, j: usize, c: usize| f64::from(self.photo.get((j * SKY_W + i) * 3 + c).copied().unwrap_or(0));
        std::array::from_fn(|c| lerp(lerp(px(iu, iv, c), px(iu + 1, iv, c), fu), lerp(px(iu, iv + 1, c), px(iu + 1, iv + 1, c), fu), fv))
    }

    fn build_field(&mut self) {
        let (cols, rows, seed, f) = (self.cols, self.rows, self.seed, self.flags);
        let aspect = 2.0 * rows as f64 / cols.max(1) as f64;
        let mut rgbs = Vec::with_capacity(cols * rows);
        let mut stars = Vec::new();
        for y in 0..rows {
            for x in 0..cols {
                let idx = (y * cols + x) as u64;
                let px = (x as f64 + 0.5) / cols as f64 - 0.5;
                let py = ((y as f64 + 0.5) / rows as f64 - 0.5) * aspect;
                let dx = (px - 0.03) / 0.15;
                let dy = (py + 0.01) / 0.15f64.min(0.40 * aspect);
                let dc = (dx * dx + dy * dy).sqrt();
                let rgb = self.photo_at(x, y);
                rgbs.push(rgb);
                let hollow = if f.core { (-(dc * dc * dc)).exp() } else { ((lum(rgb) - 35.0) / 90.0).clamp(0.0, 1.0) };
                let p = if f.stars_only { 0.20 } else { 0.15 + 0.16 * clouds(rgb).min(1.0) + 0.14 * hollow };
                let h = |salt: u64| hash01(seed, idx, salt);
                let (u1, u2, u3, u4) = (h(1), h(2), h(3), h(4));
                if u1 >= p {
                    continue;
                }
                let mag = (u2.powf(2.3) + 0.30 * hollow * u2).clamp(0.0, 1.0);
                let mut size = SIZE_BELOW.iter().position(|&b| mag < b).unwrap_or(4);
                if size == 4 && h(18) > 0.30 {
                    size = 3;
                }
                let mut dot = (h(16) * 8.0).floor() as usize % 8;
                if u3 < 0.09 && mag > 0.20 {
                    size = 5;
                    let big = (mag - 0.20) / (1.0 - 0.20);
                    dot = ((big * 3.0 + h(17) * 2.0).floor() as usize).min(4);
                }
                let o = hollow;
                let w = [
                    0.24 * (1.0 - o) + 0.04 * o,
                    0.07,
                    0.14 + 0.60 * o,
                    0.06 + 0.18 * o,
                    0.15,
                    0.07 * (1.0 - o) + 0.02 * o,
                    0.08 + 0.08 * o,
                    0.07 + 0.08 * o,
                    0.07 + 0.08 * o,
                ];
                let total = w.iter().fold(0.0, |s, v| s + v);
                let mut acc = 0.0;
                let mut kind = 3;
                for (k, wk) in w.iter().enumerate() {
                    acc += wk / total;
                    if u4 <= acc {
                        kind = k;
                        break;
                    }
                }
                if f.green_only {
                    kind = GREEN_KIND[kind];
                }
                let (lo, hi) = SIZE_BANDS[size];
                let band = (lo + (h(10) * (hi - lo + 1) as f64).floor() as usize).min(hi);
                stars.push(Star {
                    x,
                    y,
                    mag,
                    size,
                    kind,
                    dot,
                    rate: lerp(0.12, 1.07, (band as f64 / 9.0).powf(1.15)) * lerp(0.7, 1.3, h(11)),
                    p1: h(12) * TAU,
                    p2: h(13) * TAU,
                });
            }
        }
        if !f.core {
            let mut last: Option<(usize, usize)> = None;
            for st in stars.iter_mut().filter(|s| s.size >= 4) {
                match last {
                    Some((row, x)) if row == st.y && st.x - x < BIG_GAP => {
                        st.size = 1;
                        st.mag = st.mag.min(SIZE_BELOW[1]);
                    }
                    _ => last = Some((st.y, st.x)),
                }
            }
        }
        if f.stars_only {
            let mut kept: Vec<Star> = Vec::with_capacity(stars.len());
            for st in stars {
                if kept.last().is_none_or(|k| k.y != st.y || st.x - k.x >= STAR_GAP) {
                    kept.push(st);
                }
            }
            stars = kept;
        }
        self.steps = vec![0; stars.len()];
        self.flare = vec![0.0; stars.len()];
        self.rgb = rgbs;
        self.stars = stars;
    }

    fn path(&self, x0: usize, y0: usize, across: usize, right: bool) -> Vec<(usize, usize)> {
        let mut path = Vec::new();
        for (i, y) in (y0..self.rows).enumerate() {
            let x = if right { Some(x0 + i * across) } else { x0.checked_sub(i * across) };
            match x.filter(|&x| x < self.cols) {
                Some(x) => path.push((x, y)),
                None => break,
            }
        }
        path
    }

    fn plan(&self, n: u64, right: bool) -> Option<Meteor> {
        let (cols, rows, seed) = (self.cols, self.rows, self.seed);
        if cols < 4 || rows < 3 {
            return None;
        }
        let span = 6 - 2 + 1;
        let across = 2 + (hash01(seed, n, 5) * span as f64).floor() as usize % span;
        let x0 = (hash01(seed, n, 2) * cols as f64).floor() as usize % cols;
        let y0 = (hash01(seed, n, 6) * (rows / 3).max(1) as f64).floor() as usize;
        let mut path = self.path(x0, y0, across, right);
        if path.len() < 3 {
            let off = (hash01(seed, n, 3) * cols as f64 * 0.4).floor() as usize;
            path = self.path(if right { off } else { cols - 1 - off }, y0, across, right);
        }
        (path.len() >= 3).then(|| Meteor { start: 0.0, speed: lerp(5.5, 7.0, hash01(seed, n, 4)), s: 0.0, path })
    }

    fn start_shower(&mut self, t: f64) {
        let (seed, wave) = (self.seed, self.spawned);
        let count = if hash01(seed, wave, 900) < 0.35 { 3 } else { 2 };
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
            start += lerp(0.15, 1.1, hash01(seed, n, 903));
        }
    }

    fn move_meteors(&mut self, dt: f64) {
        let t = self.time;
        self.trails.clear();
        for m in &mut self.meteors {
            if t >= m.start {
                m.s += m.speed * dt;
            }
        }
        self.meteors.retain(|m| (m.s.floor() as usize) < m.path.len() + TRAIL);
        if self.meteors.is_empty() && t - self.last_meteor >= MIN_GAP {
            self.last_meteor = t;
            self.start_shower(t);
        }
        for f in &mut self.flare {
            *f = (*f - FLARE_FALL * dt).max(0.0);
        }
        for m in self.meteors.iter().filter(|m| t >= m.start) {
            let step = m.s.floor() as usize;
            for back in 0..=TRAIL {
                let Some(&(x, y)) = step.checked_sub(back).and_then(|i| m.path.get(i)) else { continue };
                if back == 0 {
                    self.trails.push((x, y, HEAD, 1.0));
                } else {
                    self.trails.push((x, y, TRAIL_GLYPHS[back - 1], 1.0 - back as f64 / (TRAIL + 1) as f64));
                }
            }
            if let Some(&(hx, hy)) = m.path.get(step) {
                for (j, st) in self.stars.iter().enumerate() {
                    if st.y == hy && st.x.abs_diff(hx) <= 1 {
                        self.flare[j] = 1.0;
                    }
                }
            }
        }
    }

    pub fn advance(&mut self, dt: f64, speed_level: u8) -> bool {
        let dt = dt.min(0.25) * SPEED_STARS[level_index(speed_level)];
        self.time += dt;
        let mut changed = !self.trails.is_empty();
        self.move_meteors(dt);
        changed |= !self.trails.is_empty();
        for (i, st) in self.stars.iter().enumerate() {
            let level = star_level(st, self.time, self.flare[i]);
            let want = (round((LIFT + (1.0 - LIFT) * level) * (LV - 1) as f64) as usize).clamp(1, LV - 1);
            let have = usize::from(self.steps[i]);
            let now = if want == 0 || want == LV - 1 || want.abs_diff(have) >= 2 { want } else { have };
            if now != have {
                self.steps[i] = now as u8;
                changed = true;
            }
        }
        changed
    }

    pub fn paint(&self, base: u32, intensity_level: u8, transparent: bool, out: &mut Vec<Cell>) {
        let s = strength(intensity_level);
        let wash = if transparent || self.flags.stars_only { 0.0 } else { s };
        let bright = (s * 1.6).min(1.0);
        let black = self.flags.stars_only && !transparent;
        out.clear();
        out.extend(self.rgb.iter().map(|&rgb| {
            let bg = if black { 0x000000 } else { mix(base, rgb8(rgb), wash) };
            Cell { ch: ' ', fg: bg, bg }
        }));
        for (st, &step) in self.stars.iter().zip(&self.steps) {
            if step == 0 {
                continue;
            }
            let c = &mut out[st.y * self.cols + st.x];
            c.ch = glyph_of(st);
            c.fg = mix(c.bg, self.ramp[st.kind][usize::from(step)], bright);
        }
        let (trail_a, trail_b) = (self.ramp[6][6], STAR_COLORS[3][5]);
        for &(x, y, ch, v) in &self.trails {
            let c = &mut out[y * self.cols + x];
            let hot = mix(trail_a, trail_b, (v * 1.25).min(1.0));
            c.ch = ch;
            c.fg = mix(c.bg, hot, ((0.25 + v * 1.1) * bright.max(0.6)).min(1.0));
        }
    }
}

pub fn solid_span(first: usize, end: usize) -> (usize, usize) {
    (first.saturating_sub(3), end + 3)
}

pub fn char_width(c: char) -> usize {
    const WIDE: [(u32, u32); 14] = [
        (0x1100, 0x115F),
        (0x2E80, 0x303E),
        (0x3041, 0x33FF),
        (0x3400, 0x4DBF),
        (0x4E00, 0x9FFF),
        (0xA000, 0xA4CF),
        (0xAC00, 0xD7A3),
        (0xF900, 0xFAFF),
        (0xFE30, 0xFE4F),
        (0xFF00, 0xFF60),
        (0xFFE0, 0xFFE6),
        (0x1F300, 0x1F64F),
        (0x1F900, 0x1F9FF),
        (0x20000, 0x3FFFD),
    ];
    let c = c as u32;
    if WIDE.iter().any(|&(lo, hi)| (lo..=hi).contains(&c)) {
        2
    } else {
        1
    }
}

pub fn line_span(line: &str, tab_width: usize) -> (usize, usize) {
    let tab_width = tab_width.max(1);
    let (mut col, mut first, mut end) = (0, None, 0);
    for c in line.chars() {
        let w = if c == '\t' { tab_width - col % tab_width } else { char_width(c) };
        if c != ' ' && c != '\t' {
            first.get_or_insert(col);
            end = col + w;
        }
        col += w;
    }
    first.map_or((0, 0), |first| solid_span(first, end))
}
