use std::fmt::Write as _;
use std::path::PathBuf;

fn shared(rest: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../shared").join(rest)
}

#[derive(Default)]
struct Case {
    name: String,
    kind: String,
    cols: usize,
    rows: usize,
    seed: u32,
    intensity: u8,
    speed: u8,
    sky: u8,
    transparent: bool,
    base: u32,
    tab: usize,
    snaps: Vec<usize>,
    lines: Vec<String>,
}

fn dump_frame(out: &mut String, c: &Case, cells: &[bgcore::Cell], frame: usize) {
    let _ = writeln!(out, "frame {frame}");
    for y in 0..c.rows {
        let (from, to) = c.lines.get(y).map_or((0, 0), |l| bgcore::line_span(l, c.tab));
        let row: Vec<String> = (0..c.cols)
            .map(|x| {
                let cell = cells[y * c.cols + x];
                if (from..to).contains(&x) {
                    "T".to_string()
                } else {
                    format!("{:04X}/{:06x}/{:06x}", cell.ch as u32, cell.fg, cell.bg)
                }
            })
            .collect();
        let _ = writeln!(out, "{}", row.join(" "));
    }
}

fn run_case(c: &Case) -> String {
    let mut out = format!("case {}\n", c.name);
    let mut cells = Vec::new();
    let last = *c.snaps.last().unwrap();
    let photo = std::fs::read(shared(&format!("skies/starlight{}.bin", c.sky))).unwrap();
    assert_eq!(photo.len(), bgcore::SKY_BYTES);
    let mut stars = bgcore::Stars::new(c.seed, photo, bgcore::sky_flags(c.sky));
    stars.resize(c.cols, c.rows);
    for frame in 1..=last {
        stars.advance(1.0 / 24.0, c.speed);
        if c.snaps.contains(&frame) {
            stars.paint(c.base, c.intensity, c.transparent, &mut cells);
            dump_frame(&mut out, c, &cells, frame);
        }
    }
    out
}

fn golden(name: &str) -> String {
    std::fs::read_to_string(shared(&format!("golden/{name}.txt"))).unwrap()
}

#[test]
fn hash01_vectors() {
    let v: [(u64, u64, u64); 10] = [
        (0, 0, 0),
        (1, 0, 0),
        (7, 1, 1),
        (7, 2, 1),
        (42, 1000, 16),
        (2147483647, 123456789, 903),
        (5, 0, 7),
        (5, 1, 7),
        (5, 2, 7),
        (99, 1099511627775, 1073741823),
    ];
    let mut out = String::new();
    for (s, a, b) in v {
        let _ = writeln!(out, "hash01({s}, {a}, {b}) = {}", g17(bgcore::hash01(s, a, b)));
    }
    assert_eq!(out, golden("hash01"));
}

fn g17(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let exp = v.abs().log10().floor() as i32;
    let decimals = (16 - exp).max(0) as usize;
    let s = format!("{v:.decimals$}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    s
}

#[test]
fn every_case_matches_its_golden_frames() {
    let text = std::fs::read_to_string(shared("cases.txt")).unwrap();
    let mut c = Case::default();
    let mut in_lines = false;
    let mut failed = Vec::new();
    let mut ran = 0;
    for line in text.lines() {
        if in_lines {
            if line == "end" {
                in_lines = false;
                ran += 1;
                if run_case(&c) != golden(&c.name) {
                    failed.push(c.name.clone());
                }
                c = Case::default();
            } else {
                c.lines.push(line.to_string());
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "case" => c.name = rest.into(),
            "kind" => c.kind = rest.into(),
            "size" => {
                let (w, h) = rest.split_once(' ').unwrap();
                c.cols = w.parse().unwrap();
                c.rows = h.parse().unwrap();
            }
            "seed" => c.seed = rest.parse().unwrap(),
            "intensity" => c.intensity = rest.parse().unwrap(),
            "speed" => c.speed = rest.parse().unwrap(),
            "sky" => c.sky = rest.parse().unwrap(),
            "transparent" => c.transparent = rest == "1",
            "tab" => c.tab = rest.parse().unwrap(),
            "base" => c.base = u32::from_str_radix(rest, 16).unwrap(),
            "snap" => c.snaps = rest.split_whitespace().map(|f| f.parse().unwrap()).collect(),
            "lines" => in_lines = true,
            _ => panic!("cases.txt: cannot read {line:?}"),
        }
    }
    assert!(ran >= 7, "only {ran} cases ran");
    assert!(failed.is_empty(), "cases that differ from their golden frames: {failed:?}");
}
