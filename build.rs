use std::{env, fmt::Write as _, fs, path::Path};

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim().trim_start_matches('#'), 16).ok()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let src = "themes/iterm2_color_schemes.txt";
    println!("cargo:rerun-if-changed={src}");
    let text = fs::read_to_string(src)?;
    let mut out = String::from("pub(crate) static BUILT_IN: &[ThemeData] = &[\n");
    let mut name: Option<String> = None;
    let mut ansi = [None::<u32>; 16];
    let (mut bg, mut fg, mut sel_bg, mut cursor) = (None, None, None, None);
    let opt = |c: Option<u32>| c.map_or("None".into(), |v| format!("Some(0x{v:06x})"));
    let flush = |name: &Option<String>, ansi: &[Option<u32>; 16], bg: Option<u32>, fg: Option<u32>, sel_bg, cursor, out: &mut String| {
        if let (Some(n), Some(bg), Some(fg)) = (name, bg, fg) {
            if ansi.iter().all(Option::is_some) {
                let a: Vec<String> = ansi.iter().flatten().map(|c| format!("0x{c:06x}")).collect();
                let _ = writeln!(
                    out,
                    "    ThemeData {{ name: {n:?}, bg: 0x{bg:06x}, fg: 0x{fg:06x}, sel_bg: {}, cursor: {}, ansi: [{}] }},",
                    opt(sel_bg),
                    opt(cursor),
                    a.join(", ")
                );
            }
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            flush(&name, &ansi, bg, fg, sel_bg, cursor, &mut out);
            name = Some(line[1..line.len() - 1].to_string());
            ansi = [None; 16];
            (bg, fg, sel_bg, cursor) = (None, None, None, None);
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "palette" => {
                if let Some((i, c)) = v.split_once('=') {
                    if let (Ok(i), Some(c)) = (i.trim().parse::<usize>(), hex(c)) {
                        if i < 16 {
                            ansi[i] = Some(c);
                        }
                    }
                }
            }
            "background" => bg = hex(v),
            "foreground" => fg = hex(v),
            "selection-background" => sel_bg = hex(v),
            "cursor-color" => cursor = hex(v),
            _ => {}
        }
    }
    flush(&name, &ansi, bg, fg, sel_bg, cursor, &mut out);
    out.push_str("];\n");
    let dest = Path::new(&env::var("OUT_DIR")?).join("themes_data.rs");
    fs::write(dest, out)?;
    Ok(())
}
