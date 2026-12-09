use super::*;
use crate::grid::Grid;

fn feed(term: &mut Term, s: &str) {
    term.advance(s.as_bytes());
}

fn screen_text(term: &Term) -> Vec<String> {
    let g = term.grid();
    let rows = g.rows();
    let mut out = Vec::new();
    for i in 0..rows {
        let abs = g.total_lines() - rows as u64 + i as u64;
        out.push(g.line(abs).unwrap().text());
    }
    out
}

#[test]
fn renders_plain_text() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "hello world\r\n");
    assert_eq!(screen_text(&t)[0], "hello world");
    assert_eq!(t.take_events(), vec![]);
}

#[test]
fn sgr_colors_and_attributes() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "\x1b[1;31mred-bold\x1b[0m plain");
    let cells = t.grid().line(t.grid().last_abs()).unwrap().cells();
    assert!(cells[0].style.bold);
    assert_eq!(cells[0].style.fg, Color::Indexed(1));
    assert_eq!(cells[10].style.fg, Color::Default);
    assert!(!cells[10].style.bold);
}

#[test]
fn cursor_positioning_and_erase() {
    let mut t = Term::new(20, 5, 100);
    feed(&mut t, "\x1b[2;3HX");
    assert_eq!(screen_text(&t)[1], "  X");
    feed(&mut t, "\x1b[2J");
    assert_eq!(screen_text(&t)[1], "");
}

#[test]
fn wrap_and_scrollback() {
    let mut t = Term::new(10, 3, 100);
    for i in 0..10 {
        feed(&mut t, &format!("L{i:02}\r\n"));
    }
    // 10 lines written into a 3-row screen: 10 land in scrollback.
    let g = t.grid();
    assert_eq!(g.total_lines(), 13); // 10 scrollback + 3 screen rows
    assert_eq!(g.line(0).unwrap().text(), "L00");
    assert_eq!(g.line(9).unwrap().text(), "L09");
}

#[test]
fn long_line_wraps_without_crlf() {
    let mut t = Term::new(5, 3, 100);
    feed(&mut t, "abcdefgh");
    assert_eq!(screen_text(&t)[0], "abcde");
    assert_eq!(screen_text(&t)[1], "fgh");
}

#[test]
fn wide_char_occupies_two_cells() {
    let mut t = Term::new(10, 3, 100);
    feed(&mut t, "漢字");
    let row = t.grid().line(t.grid().last_abs()).unwrap();
    let cells = row.cells();
    assert_eq!(cells[0].content, crate::style::CellContent::Char('漢'));
    assert_eq!(cells[1].content, crate::style::CellContent::WideContinuation);
    assert_eq!(row.text(), "漢字");
}

#[test]
fn osc133_full_lifecycle_emits_events() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "\x1b]133;A\x07");
    feed(&mut t, "~ $ ");
    feed(&mut t, "\x1b]133;B\x07");
    feed(&mut t, "ls -la");
    feed(&mut t, "\x1b]133;C\x07");
    feed(&mut t, "\r\nfile1\r\nfile2\r\n");
    feed(&mut t, "\x1b]133;D;0\x07");
    let events = t.take_events();
    assert_eq!(
        events,
        vec![
            TermEvent::PromptStart { git: None, prompt_abs: 0 },
            TermEvent::CommandStart { cmd: String::new(), cursor_abs: 0, cursor_col: 4 },
            TermEvent::OutputStart,
            TermEvent::CommandFinished { code: 0, cursor_abs: 3 },
        ]
    );
}

#[test]
fn osc133_git_metadata_parsed() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "\x1b]133;A;git=main:1\x07");
    let events = t.take_events();
    assert_eq!(
        events[0],
        TermEvent::PromptStart {
            git: Some(GitInfo {
                branch: "main".into(),
                dirty: true
            }),
            prompt_abs: 0,
        }
    );
}

#[test]
fn osc133_nonzero_exit() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "\x1b]133;A\x07\x1b]133;B\x07\x1b]133;C\x07\x1b]133;D;2\x07");
    assert!(t.take_events().contains(&TermEvent::CommandFinished {
        code: 2,
        cursor_abs: 0
    }));
}

#[test]
fn dsr_cursor_report_response() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "\x1b[5;10H\x1b[6n");
    let resp = t.take_responses();
    assert_eq!(resp.len(), 1);
    assert_eq!(resp[0].0, b"\x1b[5;10R".to_vec());
}

#[test]
fn title_and_cwd_events() {
    let mut t = Term::new(80, 24, 1000);
    feed(&mut t, "\x1b]0;my title\x07");
    feed(&mut t, "\x1b]7;file:///Users/x/dev\x07");
    let events = t.take_events();
    assert_eq!(
        events,
        vec![
            TermEvent::Title("my title".into()),
            TermEvent::Cwd("file:///Users/x/dev".into()),
        ]
    );
}

#[test]
fn grid_text_range_and_eviction() {
    let mut t = Term::new(10, 3, 5);
    for i in 0..20 {
        feed(&mut t, &format!("row{i:03}\r\n"));
    }
    let g = t.grid();
    assert_eq!(g.total_lines(), 23);
    // Scrollback cap 5 + 3 screen rows = 8 lines retained.
    assert!(g.line(0).is_none());
    assert_eq!(g.line(20).unwrap().text(), "");
    let txt = g.text_range(17, 19).unwrap();
    assert!(txt.contains("row017"));
}

#[test]
fn resize_refits_lines() {
    let mut t = Term::new(10, 3, 100);
    feed(&mut t, "0123456789\r\n");
    t.resize(20, 4);
    let g = t.grid();
    assert_eq!(g.line(g.last_abs() - 1).unwrap().text(), "0123456789");
}

#[test]
fn resize_keeps_cursor_glued_to_content() {
    // Fill 3 rows, cursor on the last one, then grow the screen: the cursor
    // must move down with its content so the shell keeps writing in place.
    let mut t = Term::new(10, 3, 100);
    feed(&mut t, "aaa\r\nbbb\r\nccc");
    let before = t.grid().cursor();
    assert_eq!(screen_text(&t), ["aaa", "bbb", "ccc"]);
    t.resize(10, 6);
    let rows: Vec<String> = (0..6)
        .map(|i| {
            let g = t.grid();
            let abs = g.total_lines() - 6 + i;
            g.line(abs).unwrap().text().to_string()
        })
        .collect();
    assert_eq!(rows, ["", "", "", "aaa", "bbb", "ccc"]);
    let after = t.grid().cursor();
    assert_eq!(after.row, before.row + 3);
    assert_eq!(after.col, before.col);

    // Shrink back: lines below the cursor are dropped first, cursor stays on
    // its content.
    t.resize(10, 3);
    assert_eq!(screen_text(&t), ["aaa", "bbb", "ccc"]);
    assert_eq!(t.grid().cursor().row, 2);
}

#[test]
fn resize_grow_top_half_appends_bottom() {
    // Cursor in the top half: blanks are appended at the bottom and the
    // cursor does not move.
    let mut t = Term::new(10, 4, 100);
    feed(&mut t, "\x1b[1;1Htop");
    let before = t.grid().cursor();
    t.resize(10, 6);
    let g = t.grid();
    assert_eq!(g.line(g.total_lines() - 6).unwrap().text(), "top");
    assert_eq!(g.cursor(), before);
}

// ---- alternate screen ----

#[test]
fn alt_screen_preserves_primary_content() {
    let mut t = Term::new(10, 4, 100);
    feed(&mut t, "primary\r\n");
    feed(&mut t, "\x1b[?1049h");
    assert!(t.grid().in_alt_screen());
    assert!(t.take_events().contains(&TermEvent::AltScreen(true)));
    // Alt screen starts blank and does not grow scrollback.
    assert_eq!(t.grid().total_lines(), 1);
    feed(&mut t, "alt line 1\r\nalt 2\r\nalt 3\r\nalt 4\r\nalt 5\r\n");
    assert_eq!(t.grid().total_lines(), 1, "alt screen never scrolls history");
    let alt_rows: Vec<String> = t
        .grid()
        .screen_lines()
        .iter()
        .map(|l| l.text())
        .collect();
    assert_eq!(alt_rows[0], "alt 2");
    assert_eq!(alt_rows[3], "alt 5");
    // Exit restores the primary screen and the cursor position.
    feed(&mut t, "\x1b[?1049l");
    assert!(!t.grid().in_alt_screen());
    assert_eq!(screen_text(&t), ["primary", "", "", ""]);
    assert_eq!(t.take_events(), vec![TermEvent::AltScreen(false)]);
}

#[test]
fn alt_screen_47_switches_without_cursor_save() {
    let mut t = Term::new(10, 3, 100);
    feed(&mut t, "\x1b[2;3Habc");
    feed(&mut t, "\x1b[?47h");
    assert!(t.grid().in_alt_screen());
    assert_eq!(t.grid().cursor(), (0, 0).into());
    feed(&mut t, "\x1b[?47l");
    assert!(!t.grid().in_alt_screen());
    // 47 does not save/restore the cursor.
    assert_eq!(t.grid().cursor().row, 1);
    assert_eq!(t.grid().cursor().col, 3);
}

#[test]
fn alt_screen_repeat_switches_emit_single_event() {
    let mut t = Term::new(10, 3, 100);
    feed(&mut t, "\x1b[?1049h\x1b[?1049h");
    assert_eq!(t.take_events(), vec![TermEvent::AltScreen(true)]);
    feed(&mut t, "\x1b[?1049l\x1b[?1049l");
    assert_eq!(t.take_events(), vec![TermEvent::AltScreen(false)]);
}

// ---- mouse tracking + bracketed paste ----

#[test]
fn mouse_modes_and_paste_flags() {
    let mut t = Term::new(10, 3, 100);
    assert_eq!(t.grid().mouse_mode(), MouseMode::Off);
    assert!(!t.grid().sgr_mouse());
    assert!(!t.grid().bracketed_paste());
    feed(&mut t, "\x1b[?1000h\x1b[?1006h\x1b[?2004h");
    assert_eq!(t.grid().mouse_mode(), MouseMode::Button);
    assert!(t.grid().sgr_mouse());
    assert!(t.grid().bracketed_paste());
    feed(&mut t, "\x1b[?1002h");
    assert_eq!(t.grid().mouse_mode(), MouseMode::Drag);
    feed(&mut t, "\x1b[?1003h");
    assert_eq!(t.grid().mouse_mode(), MouseMode::Any);
    feed(&mut t, "\x1b[?1003l\x1b[?1000l\x1b[?1002l\x1b[?1006l\x1b[?2004l");
    assert_eq!(t.grid().mouse_mode(), MouseMode::Off);
    assert!(!t.grid().sgr_mouse());
    assert!(!t.grid().bracketed_paste());
}

#[test]
fn primary_device_attributes_get_a_response() {
    let mut t = Term::new(20, 5, 100);
    feed(&mut t, "\x1b[c");
    assert_eq!(t.take_responses(), vec![PtyResponse(b"\x1b[?6c".to_vec())]);
    // `[0c` is the explicit same query.
    feed(&mut t, "\x1b[0c");
    assert_eq!(t.take_responses(), vec![PtyResponse(b"\x1b[?6c".to_vec())]);
}

#[test]
fn da1_response_echo_does_not_retrigger_the_answer() {
    // Our own answer (`[?6c`) comes back through tty echo; answering it
    // again would loop forever (the freeze the user saw).
    let mut t = Term::new(20, 5, 100);
    feed(&mut t, "\x1b[c");          // a program asks
    assert_eq!(t.take_responses().len(), 1);
    feed(&mut t, "\x1b[?6c");        // our answer echoes back
    assert!(t.take_responses().is_empty(), "echo must not be answered");
    // Even parameterized response forms stay silent.
    feed(&mut t, "\x1b[?62;c");
    assert!(t.take_responses().is_empty());
}
