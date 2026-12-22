mod scroll_tests {
    use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn rapid_scrolling_keeps_every_line_drawn() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edit-scroll-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let path = dir.join("long.txt");
        let lines = 500;
        let text: String = (1..=lines).map(|i| format!("line {i} the quick brown fox\n")).collect();
        std::fs::write(&path, text).unwrap();
        let mut app = crate::app::App::new(Some(path));
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let wheel = |kind| MouseEvent { kind, column: 30, row: 10, modifiers: KeyModifiers::NONE };
        for round in 0..600 {
            let kind = if (round / 41) % 2 == 0 { MouseEventKind::ScrollDown } else { MouseEventKind::ScrollUp };
            app.on_mouse(wheel(kind));
            if round % 3 == 0 {
                term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
            }
            let buf = term.backend().buffer().clone();
            let text = app.layout.text;
            for r in 0..text.height {
                let n = app.scroll_y + r as usize;
                if n >= lines || round % 3 != 0 {
                    continue;
                }
                let row: String = (text.x..text.x + text.width).map(|x| buf[(x, text.y + r)].symbol().to_string()).collect();
                assert!(row.starts_with(&format!("line {} the quick", n + 1)), "round {round}, row {r}: {row:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod confirm_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::{App, Mode};

    fn app_with_changes(dir: &std::path::Path) -> App {
        std::env::set_var("XDG_CONFIG_HOME", dir);
        let _ = std::fs::remove_file(dir.join("starlighteditor/places"));
        let path = dir.join("note.txt");
        std::fs::write(&path, "old\n").unwrap();
        let mut app = App::new(Some(path));
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(matches!(app.mode, Mode::Confirm(_)), "quitting with changes asks first");
        app
    }

    #[test]
    fn save_changes_dialog_answers_to_y_n_c() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edit-confirm-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut app = app_with_changes(&dir);
        app.on_key(KeyEvent::new(KeyCode::Char('C'), KeyModifiers::SHIFT));
        assert!(app.mode == Mode::Edit && !app.quit);
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.mode == Mode::Edit && !app.quit);

        let mut app = app_with_changes(&dir);
        app.on_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(app.quit);
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "old\n");

        let mut app = app_with_changes(&dir);
        app.on_key(KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT));
        assert!(app.quit);
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "xold\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod nav_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn wasd_mode_moves_and_never_types() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-nav-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let path = dir.join("n.txt");
        std::fs::write(&path, "one two\nthree\n").unwrap();
        let mut app = crate::app::App::new(Some(path));
        let key = |c: KeyCode, m: KeyModifiers| KeyEvent::new(c, m);
        app.on_key(key(KeyCode::F(4), KeyModifiers::NONE));
        assert!(app.nav);
        for c in "ddx".chars() {
            app.on_key(key(KeyCode::Char(c), KeyModifiers::NONE));
        }
        assert_eq!(app.doc.lines, vec!["one two", "three"], "letters must not type in WASD mode");
        assert_eq!((app.doc.cursor.line, app.doc.cursor.col), (0, 2));
        app.on_key(key(KeyCode::Char('e'), KeyModifiers::NONE));
        assert_eq!(app.doc.cursor.col, 4, "E jumps to the next word");
        app.on_key(key(KeyCode::Char('S'), KeyModifiers::SHIFT));
        assert!(app.doc.selection().is_some(), "Shift+S selects downwards");
        app.on_key(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.nav);
        app.on_key(key(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(app.doc.dirty, "typing works again after Esc");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod redraw_tests {
    use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn pointer_moves_over_the_same_thing_draw_nothing() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-redraw-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let moved = |column, row| MouseEvent { kind: MouseEventKind::Moved, column, row, modifiers: KeyModifiers::NONE };
        assert!(app.on_mouse(moved(30, 10)), "first move over the text changes the hover");
        assert!(!app.on_mouse(moved(31, 10)), "still over the text: no frame needed");
        assert!(app.on_mouse(moved(3, 0)), "over the File title: it lights up");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod save_as_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::App;

    #[test]
    fn save_as_never_overwrites_an_existing_file() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-saveas-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let (original, copy) = (dir.join("example.c"), dir.join("copy.c"));
        std::fs::write(&original, "old\n").unwrap();
        let mut app = App::new(Some(original.clone()));
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        let save_as = |app: &mut App, to: &std::path::Path| {
            app.on_key(KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE));
            app.input.set(&to.to_string_lossy());
            app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        };
        save_as(&mut app, &original);
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "old\n", "the existing file is left alone");
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        save_as(&mut app, &copy);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "xold\n");
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "old\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod replace_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn replace_one_then_all_each_undo_in_one_step() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-replace-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.doc.lines = vec!["cat dog cat".into(), "Cat".into()];
        let key = |app: &mut crate::app::App, c: KeyCode, m: KeyModifiers| app.on_key(KeyEvent::new(c, m));
        key(&mut app, KeyCode::Char('h'), KeyModifiers::CONTROL);
        for c in "cat".chars() {
            key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
        }
        key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
        for c in "owl".chars() {
            key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
        }
        assert_eq!(app.doc.lines[0], "cat dog cat", "typing in the Replace field changes nothing yet");
        key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.doc.lines[0], "owl dog cat");
        key(&mut app, KeyCode::Enter, KeyModifiers::ALT);
        assert_eq!(app.doc.lines, vec!["owl dog owl", "owl"], "Replace All ignores case unless Aa is on");
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
        assert_eq!(app.doc.lines, vec!["owl dog cat", "Cat"]);
        key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
        assert_eq!(app.doc.lines, vec!["cat dog cat", "Cat"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod wrap_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn soft_wrap_shows_long_lines_on_several_rows_and_down_follows_them() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-wrap-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.doc.lines = vec!["alpha beta gamma delta epsilon zeta eta theta".into(), "end".into()];
        app.run(crate::app::Action::ToggleWrap);
        let mut term = Terminal::new(TestBackend::new(30, 12)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let t = app.layout.text;
        let row = |term: &Terminal<TestBackend>, r: u16| -> String {
            let buf = term.backend().buffer();
            (t.x..t.x + t.width).map(|x| buf[(x, t.y + r)].symbol().to_string()).collect::<String>().trim_end().to_string()
        };
        assert_eq!(row(&term, 0), "alpha beta gamma delta");
        assert_eq!(row(&term, 1), "epsilon zeta eta theta");
        assert_eq!(row(&term, 2), "end");
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.doc.cursor.line, 0, "Down goes to the next screen row of the same line");
        assert_eq!(app.doc.cursor.col, 23);
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.doc.cursor.line, 1);
        app.run(crate::app::Action::ToggleWrap);
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        assert!(row(&term, 0).starts_with("alpha beta gamma delta e"), "off again: one row per line");
        assert!(std::fs::read_to_string(dir.join("starlighteditor/settings")).unwrap().contains("soft_wrap=false"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod reopen_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn a_file_reopens_where_the_cursor_was_left() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-reopen-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let path = dir.join("r.txt");
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let mut app = crate::app::App::new(Some(path.clone()));
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(app.quit);
        let app = crate::app::App::new(Some(path));
        assert_eq!((app.doc.cursor.line, app.doc.cursor.col), (2, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod edge_space_tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn leading_and_trailing_spaces_show_the_background() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edge-space-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.line_numbers = false;
        let mut line = " ".repeat(60);
        line += "hello       world";
        line += &" ".repeat(20);
        app.doc.lines = vec![line; 20];
        for (kind, on) in [(crate::domain::background::Kind::Galaxy(0), true), (crate::domain::background::Kind::Off, false)] {
            app.backdrop.kind = kind;
            let mut term = Terminal::new(TestBackend::new(110, 24)).unwrap();
            let (mut edge, mut middle, mut pad) = (false, false, false);
            for _ in 0..120 {
                app.backdrop.advance(1.0 / 24.0);
                app.layer_key = None;
                term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
                let buf = term.backend().buffer();
                let x0 = app.layout.text.x;
                for y in app.layout.text.y..app.layout.text.y + app.layout.text.height.min(20) {
                    let at = |c: u16| buf[(x0 + c, y)].symbol() != " ";
                    edge |= (0..57).chain(80..97).any(at);
                    pad |= (57..60).chain(77..80).any(at);
                    middle |= (65..72).any(at);
                }
            }
            assert_eq!(edge, on, "{kind:?}: background in the leading and trailing spaces");
            assert!(!middle, "{kind:?}: spaces between words stay solid");
            assert!(!pad, "{kind:?}: three solid cells either side of the text");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod caret_block_tests {
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use ratatui::Terminal;

    #[test]
    fn starlight_paints_a_teal_block() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("caret-block-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.caret_shape = crate::domain::settings::CaretShape::Block;
        app.poke_caret();
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let (x, y) = app.caret.expect("caret");
        assert!(app.caret_painted);
        assert_eq!(term.backend().buffer()[(x, y)].bg, Color::Rgb(0x14, 0xb8, 0xa6));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod script_tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn clusters_are_drawn_whole() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("script-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.line_numbers = false;
        app.backdrop.kind = crate::domain::background::Kind::Off;
        app.doc.lines = vec!["e\u{301}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}中ที่a".into()];
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let buf = term.backend().buffer();
        let (x, y) = (app.layout.text.x, app.layout.text.y);
        let cells: Vec<&str> = (0..8).map(|i| buf[(x + i, y)].symbol()).collect();
        assert_eq!(cells[0], "e\u{301}");
        assert_eq!(cells[1], "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}");
        assert_eq!(cells[3], "中");
        assert_eq!(cells[5], "ที่");
        assert_eq!(cells[6], "a");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod menu_key_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    use crate::app::{App, Mode, ABOUT_MENU};

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn arrows_reach_about_and_enter_opens_it() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-about-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = App::new(None);
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        press(&mut app, KeyCode::F(2));
        press(&mut app, KeyCode::Left);
        assert_eq!(app.menu.as_ref().map(|m| m.index), Some(ABOUT_MENU));
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        press(&mut app, KeyCode::Right);
        assert_eq!(app.menu.as_ref().map(|m| m.index), Some(0));
        for _ in 0..ABOUT_MENU {
            press(&mut app, KeyCode::Right);
        }
        assert_eq!(app.menu.as_ref().map(|m| m.index), Some(ABOUT_MENU));
        press(&mut app, KeyCode::Up);
        assert_eq!(app.mode, Mode::Edit);
        press(&mut app, KeyCode::Enter);
        assert!(app.menu.is_none());
        assert_eq!(app.mode, Mode::About);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod settings_tests {
    #[test]
    fn old_settings_carry_over_and_digital_rain_falls_back() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edit-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("edit")).unwrap();
        std::fs::write(dir.join("edit/settings"), "background=matrix\nmatrix_intensity=6\nmatrix_speed=2\nstarlight1_speed=7\n").unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let app = crate::app::App::new(None);
        assert_eq!(app.backdrop.kind, crate::domain::background::Kind::Galaxy(0));
        assert_eq!(app.backdrop.speed(), 7, "settings from the old folder were carried over");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod rename_tests {
    #[test]
    fn galaxy_settings_carry_over_to_starlight() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-starlight-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sedit")).unwrap();
        std::fs::write(dir.join("sedit/settings"), "background=galaxy8\ngalaxy8_intensity=6\ngalaxy8_speed=2\ngalaxy_speed=9\n").unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        assert_eq!(app.backdrop.kind, crate::domain::background::Kind::Galaxy(4));
        assert_eq!(app.backdrop.kind.name(), "Starlight 5");
        assert_eq!((app.backdrop.intensity(), app.backdrop.speed()), (6, 2));
        assert_eq!(app.backdrop.levels[crate::domain::background::Kind::Galaxy(0).index()].speed, 9, "Galaxy's speed is now Starlight 1's");
        app.save_settings();
        let saved = std::fs::read_to_string(dir.join("starlighteditor/settings")).unwrap();
        assert!(saved.contains("background=starlight5") && saved.contains("starlight5_speed=2") && !saved.contains("galaxy"), "{saved}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod write_tests {
    #[test]
    fn settings_are_written_only_when_they_change() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-write-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let file = dir.join("starlighteditor/settings");
        let mut app = crate::app::App::new(None);
        app.save_settings();
        assert!(file.is_file(), "the first save writes the file");
        std::fs::remove_file(&file).unwrap();
        app.save_settings();
        assert!(!file.exists(), "nothing changed, so nothing is written");
        app.line_numbers = !app.line_numbers;
        app.save_settings();
        assert!(file.is_file(), "a change is written");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod menu_hint_tests {
    #[test]
    fn menu_shortcut_hints_are_unchanged() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-hints-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let app = crate::app::App::new(None);
        let hints: Vec<String> = (0..5)
            .map(|m| app.menu_items(m).iter().map(|i| i.key.to_string()).filter(|k| !k.is_empty()).collect::<Vec<_>>().join(" "))
            .collect();
        assert_eq!(
            hints,
            [
                "Ctrl+Shift+N Ctrl+O Ctrl+S F12 Ctrl+Q",
                "Ctrl+Z Ctrl+R Ctrl+X Ctrl+C Ctrl+V Ctrl+K Ctrl+U Ctrl+A F4 Tab Shift+Tab Ctrl+F F3 Shift+F3 Ctrl+H Ctrl+G",
                "F10 F11 F5 F7 F6",
                "Ctrl+T",
                "F5 F7 F6 F9 F8",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod layering_tests {
    fn sources(dir: &str) -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(dir);
        let mut out = Vec::new();
        for e in std::fs::read_dir(&root).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "rs") {
                out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
            }
        }
        assert!(!out.is_empty(), "{dir}");
        out
    }

    fn assert_never_uses(dir: &str, forbidden: &[&str]) {
        for (path, text) in sources(dir) {
            for f in forbidden {
                assert!(!text.contains(f), "{path} uses {f}");
            }
        }
    }

    #[test]
    fn dependencies_point_inward() {
        assert_never_uses("domain", &["crate::store", "crate::platform", "crate::app", "crate::ui", "crate::term", "crate::i18n", "ratatui", "crossterm"]);
        assert_never_uses("store", &["crate::platform", "crate::app", "crate::ui", "crate::term", "crate::i18n", "ratatui", "crossterm"]);
        assert_never_uses("platform", &["crate::store", "crate::app", "crate::ui", "crate::term", "crate::domain", "ratatui"]);
        assert_never_uses("app", &["crate::ui", "crate::term", "std::fs"]);
    }
}

mod file_safety_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::{App, Mode};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("starlighteditor-{name}-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        dir
    }

    #[test]
    fn a_file_changed_by_another_program_needs_a_second_save() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = folder("changed");
        let path = dir.join("a.txt");
        std::fs::write(&path, "mine\n").unwrap();
        let mut app = App::new(Some(path.clone()));
        app.on_key(key(KeyCode::Char('x')));
        std::fs::write(&path, "written elsewhere\n").unwrap();
        app.on_key(ctrl('s'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "written elsewhere\n");
        assert!(app.doc.dirty);
        app.on_key(ctrl('s'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xmine\n");
        app.on_key(key(KeyCode::Char('y')));
        app.on_key(ctrl('s'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xymine\n", "the editor's own save is not a change elsewhere");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_save_as_keeps_the_original_file() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = folder("saveas");
        let path = dir.join("a.txt");
        std::fs::write(&path, "one\n").unwrap();
        let mut app = App::new(Some(path.clone()));
        app.on_key(key(KeyCode::Char('x')));
        app.on_key(key(KeyCode::F(12)));
        app.input.set(&dir.join("missing/b.txt").to_string_lossy());
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.doc.path.as_deref(), Some(path.as_path()));
        app.on_key(ctrl('s'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xone\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_save_question_fits_a_long_file_name() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = folder("question");
        let path = dir.join(format!("{}.txt", "n".repeat(120)));
        std::fs::write(&path, "one\n").unwrap();
        let mut app = App::new(Some(path));
        app.on_key(key(KeyCode::Char('x')));
        app.on_key(ctrl('q'));
        assert!(matches!(app.mode, Mode::Confirm(_)));
        for width in [20, 40, 80] {
            let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 24)).unwrap();
            term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
            let shown: String = term.backend().buffer().content().iter().map(|c| c.symbol().to_string()).collect();
            assert!(width < 40 || shown.contains("nn…?"), "width {width}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_matches_the_same_text_in_plain_and_accented_lines() {
        use crate::domain::text::Needle;
        assert_eq!(Needle::new("aB", false).matches_in("ab AB xaB"), vec![(0, 2), (3, 5), (7, 9)]);
        assert_eq!(Needle::new("aB", true).matches_in("ab AB xaB"), vec![(7, 9)]);
        assert_eq!(Needle::new("é", false).matches_in("É e é"), vec![(0, 1), (4, 5)]);
        assert_eq!(Needle::new("é", false).matches_in("plain"), vec![]);
        assert_eq!(Needle::new("aa", false).matches_in("aaaa"), vec![(0, 2), (2, 4)]);
    }
}
