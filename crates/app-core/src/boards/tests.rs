use std::fs;

use super::*;
use crate::error::FsError;
use crate::path::RelPath;
use crate::workspace::Workspace;

const RED: Color = Color::Fixed(0xE5484D);
const NONE: [u64; 0] = [];

fn p(x: f32, y: f32) -> Pos {
    Pos::new(x, y)
}

fn stroke(points: &[(f32, f32)], width: f32) -> Shape {
    let points = points.iter().map(|(x, y)| p(*x, *y)).collect();
    Shape::Stroke(Stroke::new(points, Color::Ink, width).unwrap())
}

fn text(at: (f32, f32), text: &str) -> Shape {
    Shape::Text(Text::new(p(at.0, at.1), text, 16., RED))
}

/// Every text is 100 by 20.
fn measure(_: &Item, _: &Text) -> (f32, f32) {
    (100., 20.)
}

fn board(shapes: impl IntoIterator<Item = Shape>) -> Board {
    let mut board = Board::default();
    for shape in shapes {
        board.add(shape);
    }
    board
}

fn ids(board: &Board) -> Vec<u64> {
    board.items().map(|item| item.id).collect()
}

fn set(ids: &[u64]) -> HashSet<u64> {
    ids.iter().copied().collect()
}

fn read(json: &str) -> Board {
    Board::from_json(json).unwrap_or_else(|reason| panic!("{reason}:\n{json}"))
}

// --- The file ----------------------------------------------------------

const EXAMPLE: &str = r##"{
  "version": 1,
  "items": [
    {"id": 1, "type": "stroke", "color": "ink", "width": 2, "points": [[10, 12.5], [14, 18]]},
    {"id": 2, "type": "text", "color": "#E5484D", "size": 16, "at": [40, 60], "text": "Hook\nfirst 2 seconds"}
  ]
}
"##;

#[test]
fn the_documented_file_reads_and_writes_the_same_bytes() {
    let board = read(EXAMPLE);
    assert_eq!(board.to_json(), EXAMPLE);
    let shapes: Vec<&Shape> = board.items().map(|item| &item.shape).collect();
    assert_eq!(
        shapes,
        [
            &stroke(&[(10., 12.5), (14., 18.)], 2.),
            &text((40., 60.), "Hook\nfirst 2 seconds"),
        ]
    );
    assert!(!board.is_read_only());
}

#[test]
fn boards_round_trip() {
    let mut board = board([
        stroke(&[(0., 0.)], 8.),
        text((-12.34, 1e9), "日本語 \"quoted\" \\ \t tab\n\nthird line"),
        stroke(&[(1.04, 1.06), (-0.04, 2.), (f32::MIN, f32::MAX)], 0.),
    ]);
    board.remove(&set(&[1]));
    let json = board.to_json();
    assert_eq!(read(&json), board, "{json}");
    assert_eq!(read(&json).to_json(), json);
    // What is in memory is what the file holds: one decimal, no -0, within
    // the board.
    assert!(json.contains("[-12.3, 1000000]"), "{json}");
    assert!(json.contains("[[1, 1.1], [0, 2], [-1000000, 1000000]]"), "{json}");
    assert!(json.contains("\"width\": 0.1,"), "{json}");
    assert!(json.ends_with("\n  ]\n}\n"));

    // An empty board.
    let empty = Board::default();
    assert_eq!(empty.to_json(), "{\n  \"version\": 1,\n  \"items\": []\n}\n");
    assert_eq!(read(&empty.to_json()), empty);
}

#[test]
fn numbers_stay_put_when_saved_again_and_again() {
    let mut x = -999_999.9f32;
    while x < 1_000_000. {
        let once = round(x);
        assert_eq!(round(once), once, "{x}");
        x += 7_919.37;
    }
}

#[test]
fn what_is_not_understood_is_kept_in_its_place() {
    // Of an unknown type, malformed in each way, and with fields of its own.
    let strange = [
        r#"{"id": 9, "type": "arrow", "from": 1.234567890123456789, "to":  2}"#,
        r#"{ "type" : "stroke" }"#,
        r#"{"id": 3, "type": "stroke", "color": "ink", "width": 2, "points": []}"#,
        r#"{"id": 3, "type": "stroke", "color": "ink", "width": 2, "points": [[1, 2, 0.5]]}"#,
        r#"{"id": 3, "type": "stroke", "color": "ink", "width": 2, "points": [[1, 1e400]]}"#,
        r#"{"id": 3, "type": "stroke", "color": "ink", "width": 2, "points": [[1, 5000000]]}"#,
        r#"{"id": 3, "type": "stroke", "color": "ink", "width": 0, "points": [[1, 2]]}"#,
        r#"{"id": 3, "type": "stroke", "color": "red", "width": 2, "points": [[1, 2]]}"#,
        r##"{"id": 3, "type": "stroke", "color": "#12345", "width": 2, "points": [[1, 2]]}"##,
        r##"{"id": 3, "type": "stroke", "color": "#+12345", "width": 2, "points": [[1, 2]]}"##,
        r#"{"id": "x", "type": "stroke", "color": "ink", "width": 2, "points": [[1, 2]]}"#,
        r#"{"id": -4, "type": "stroke", "color": "ink", "width": 2, "points": [[1, 2]]}"#,
        r#"{"id": 3, "type": "text", "color": "ink", "size": 16, "at": [1], "text": "x"}"#,
        r#"{"id": 3, "type": "text", "color": "ink", "size": 16, "at": [1, 2], "text": 7}"#,
        r#"{"id": 3, "type": "text", "color": "ink", "size": "16", "at": [1, 2], "text": "x"}"#,
        "null",
        "[1, [2,   3]]",
        "\"a string\"",
        "{\"spread\":\n   \"over lines\"}",
    ];
    for raw in strange {
        let known = r#"{"id": 1, "type": "stroke", "color": "ink", "width": 2, "points": [[1, 2]]}"#;
        let json = format!(
            "{{\n  \"version\": 1,\n  \"items\": [\n    {known},\n    {raw},\n    {}\n  ]\n}}\n",
            known.replace("\"id\": 1", "\"id\": 2")
        );
        let mut board = read(&json);
        assert_eq!(ids(&board), [1, 2], "{raw}");
        assert!(!board.is_read_only());
        assert_eq!(board.to_json(), json, "{raw}");
        // It keeps its place while what is around it changes.
        board.move_by(&set(&[1]), 5., 0.);
        board.add(text((0., 0.), "new"));
        assert_eq!(board.to_json().lines().nth(4), json.lines().nth(4), "{raw}");
        board.remove(&set(&[1, 2]));
        assert!(board.to_json().contains(raw), "{raw}");
    }
}

#[test]
fn unknown_fields_are_kept() {
    let json = r##"{
  "version": 1,
  "items": [
    {"id": 1, "type": "text", "color": "#E5484D", "size": 16, "at": [0, 0], "text": "a", "link": {"b": [1.50, null]}, "locked": true}
  ],
  "camera": {"x": 1.25},
  "title": "Launch"
}
"##;
    let mut board = read(json);
    assert_eq!(board.to_json(), json);
    // Also when the item itself changes.
    board.move_by(&set(&[1]), 10., 0.);
    assert!(board.set_text(1, "b"));
    assert_eq!(
        board.to_json(),
        json.replace("[0, 0]", "[10, 0]").replace("\"a\"", "\"b\"")
    );
}

#[test]
fn a_newer_version_is_read_only() {
    for (version, read_only) in [
        ("1", false),
        ("0", false),
        ("1.0", false),
        ("2", true),
        ("1.5", true),
        ("\"1\"", true),
        ("null", true),
    ] {
        let json = EXAMPLE.replace("\"version\": 1", &format!("\"version\": {version}"));
        let board = read(&json);
        assert_eq!(board.is_read_only(), read_only, "{version}");
        // Shown all the same.
        assert_eq!(ids(&board), [1, 2]);
        assert_eq!(History::new(board).change(|b| _ = b.add(text((0., 0.), "x"))), !read_only);
    }
    // No version is taken for the first.
    assert!(!read("{\"items\": []}").is_read_only());
}

#[test]
fn what_is_not_a_board_is_refused() {
    for json in [
        "", " ", "{", "not json", "{\"items\": [}", "{\"items\": []} x", "{'items': []}",
        "{\"items\": [1,]}",
    ] {
        assert_eq!(Board::from_json(json), Err("the file is not valid JSON"), "{json}");
    }
    for json in ["[]", "1", "null", "\"items\"", "{}", "{\"items\": {}}", "{\"items\": null}"] {
        let reason = Board::from_json(json).unwrap_err();
        assert!(reason.contains("not a board"), "{json}: {reason}");
    }
}

#[test]
fn repeated_and_missing_ids_get_fresh_ones() {
    let item = |id: &str| format!("{{{id}\"type\": \"text\", \"color\": \"ink\", \"size\": 16, \"at\": [0, 0], \"text\": \"x\"}}");
    let json = format!(
        "{{\"items\": [{}, {}, {}, {}, {}]}}",
        item("\"id\": 4, "),
        item("\"id\": 4, "),
        item(""),
        item("\"id\": 7, "),
        // Kept as it is, so the id is its own whatever comes before.
        "{\"id\": 4, \"type\": \"arrow\"}",
    );
    let mut board = read(&json);
    assert_eq!(ids(&board), [8, 9, 10, 7]);
    assert_eq!(read(&board.to_json()), board);
    assert_eq!(board.add(text((0., 0.), "y")), 11);

    // The largest id a file can claim leaves room for more items.
    let mut board = read(&format!("{{\"items\": [{}, {}]}}", item("\"id\": 9007199254740991, "), item("")));
    assert_eq!(ids(&board), [MAX_ID, 1]);
    assert_eq!(board.add(text((0., 0.), "y")), 2);
    assert_eq!(read(&board.to_json()), board);
}

#[test]
fn an_id_is_never_given_out_twice() {
    let mut board = board([text((0., 0.), "a"), text((0., 0.), "b")]);
    board.remove(&set(&[2]));
    assert_eq!(board.add(text((0., 0.), "c")), 3);
    board.remove(&set(&[3, 1]));
    // Not after saving and reading either.
    let mut again = read(&board.to_json());
    assert!(board.to_json().contains("\"next_id\": 4"), "{}", board.to_json());
    assert_eq!(again, board);
    assert_eq!(again.add(text((0., 0.), "d")), 4);
    // The field is there only while it says something.
    assert!(!again.to_json().contains("next_id"));

    // An undo does not free an id.
    let mut history = History::new(Board::default());
    assert!(history.change(|b| _ = b.add(text((0., 0.), "a"))));
    assert!(history.undo());
    assert!(history.change(|b| _ = b.add(text((0., 0.), "b"))));
    assert_eq!(ids(history.board()), [2]);

    // One that is not an id is kept as it is.
    let odd = "{\n  \"version\": 1,\n  \"items\": [],\n  \"next_id\": \"x\"\n}\n";
    assert_eq!(read(odd).to_json(), odd);
}

// --- The workspace -------------------------------------------------------

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn the_file_appears_with_the_first_item() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    assert!(ws.read_storyboard().unwrap().is_none());
    assert_eq!(ws.save_storyboard(&Board::default(), None).unwrap(), None);
    assert!(names(dir.path()).is_empty());

    let mut board = board([text((40., 60.), "Hook")]);
    let stamp = ws.save_storyboard(&board, None).unwrap().unwrap();
    assert_eq!(names(dir.path()), [BOARDS_DIR]);
    assert_eq!(names(&dir.path().join(BOARDS_DIR)), ["storyboard.json"]);
    let (read, seen) = ws.read_storyboard().unwrap().unwrap();
    assert_eq!(read, board);
    assert!(seen.same_content(&stamp));

    // The same board is the same bytes; an emptied one is saved too.
    assert!(ws.save_storyboard(&read, Some(&seen)).unwrap().unwrap().same_content(&stamp));
    board.remove(&set(&[1]));
    ws.save_storyboard(&board, Some(&stamp)).unwrap().unwrap();
    assert!(ws.read_storyboard().unwrap().unwrap().0.is_empty());
    // With no temporary file left behind.
    assert_eq!(names(&dir.path().join(BOARDS_DIR)), ["storyboard.json"]);
}

#[test]
fn ours_wins_over_a_change_from_outside_but_not_over_what_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let file = dir.path().join(STORYBOARD_FILE);
    let mine = board([text((0., 0.), "mine")]);
    let stamp = ws.save_storyboard(&mine, None).unwrap().unwrap();

    fs::write(&file, EXAMPLE).unwrap();
    let stamp = ws.save_storyboard(&mine, Some(&stamp)).unwrap().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), mine.to_json());

    // Deleted: it is written again.
    fs::remove_file(&file).unwrap();
    let stamp = ws.save_storyboard(&mine, Some(&stamp)).unwrap().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), mine.to_json());

    for theirs in ["not json", "{}", &EXAMPLE.replace("\"version\": 1", "\"version\": 2")] {
        fs::write(&file, theirs).unwrap();
        for known in [None, Some(&stamp)] {
            let refused = ws.save_storyboard(&mine, known);
            assert!(matches!(refused, Err(FsError::InvalidOperation { .. })), "{refused:?}");
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    }
}

#[test]
fn a_read_only_board_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let file = dir.path().join(STORYBOARD_FILE);
    let newer = EXAMPLE.replace("\"version\": 1", "\"version\": 2");
    fs::create_dir(dir.path().join(BOARDS_DIR)).unwrap();
    fs::write(&file, &newer).unwrap();
    let (board, stamp) = ws.read_storyboard().unwrap().unwrap();
    assert!(board.is_read_only());
    assert!(ws.save_storyboard(&board, Some(&stamp)).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), newer);
}

#[test]
fn a_file_that_is_not_a_board_is_an_error_to_show() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    fs::create_dir(dir.path().join(BOARDS_DIR)).unwrap();
    for bytes in [&b"{\"items\": ["[..], b"[]", b"\xFF\xFE"] {
        fs::write(dir.path().join(STORYBOARD_FILE), bytes).unwrap();
        assert!(matches!(
            ws.read_storyboard(),
            Err(FsError::InvalidOperation { path, .. }) if path == STORYBOARD_FILE
        ));
    }
    // A file where the folder should be.
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    fs::write(dir.path().join(BOARDS_DIR), "a file").unwrap();
    assert!(ws.save_storyboard(&board([text((0., 0.), "x")]), None).is_err());
    assert_eq!(fs::read_to_string(dir.path().join(BOARDS_DIR)).unwrap(), "a file");
}

#[test]
fn folders_are_created_down_to_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    for _ in 0..2 {
        ws.create_dir_all(&RelPath::new("a/b/c").unwrap()).unwrap();
        assert!(dir.path().join("a/b/c").is_dir());
    }
    ws.create_dir_all(&RelPath::root()).unwrap();
    assert!(ws.create_dir_all(&RelPath::new(".git/x").unwrap()).is_err());
}

// --- Finding items -------------------------------------------------------

#[test]
fn a_stroke_is_hit_near_its_line() {
    let board = board([stroke(&[(0., 0.), (100., 0.), (100., 100.)], 4.)]);
    let hit = |x, y, tolerance| board.hit(p(x, y), tolerance, &measure).is_some();
    // On the line and on its width.
    assert!(hit(50., 0., 0.) && hit(50., 2., 0.) && hit(100., 60., 0.));
    assert!(!hit(50., 2.1, 0.));
    // Within the tolerance beyond its width, past its ends too.
    assert!(hit(50., 5., 3.) && hit(-5., 0., 3.));
    assert!(!hit(50., 5.1, 3.) && !hit(-5.1, 0., 3.));
    // Inside its box but far from the line.
    assert!(!hit(50., 50., 3.));

    // A dot.
    let dot = super::tests::board([stroke(&[(10., 10.)], 8.)]);
    assert!(dot.hit(p(13., 10.), 0., &measure).is_some());
    assert!(dot.hit(p(15., 10.), 0., &measure).is_none());
    assert!(dot.hit(p(15., 10.), 1., &measure).is_some());
}

#[test]
fn a_text_is_hit_inside_its_box_and_the_topmost_item_wins() {
    let board = board([
        text((0., 0.), "below"),
        stroke(&[(50., -50.), (50., 50.)], 2.),
        text((90., 10.), "above"),
    ]);
    let hit = |x, y| board.hit(p(x, y), 0., &measure).map(|item| item.id);
    assert_eq!(hit(1., 1.), Some(1));
    assert_eq!(hit(50., 10.), Some(2));
    assert_eq!(hit(95., 15.), Some(3));
    assert_eq!(hit(101., 5.), None);
    assert_eq!(board.hit(p(101., 5.), 2., &measure).map(|item| item.id), Some(1));
    // The size is the caller's.
    let wide = |_: &Item, _: &Text| (200., 20.);
    assert_eq!(board.hit(p(150., 5.), 0., &wide).map(|item| item.id), Some(1));
}

#[test]
fn a_rectangle_picks_what_it_touches() {
    let board = board([
        stroke(&[(0., 0.), (100., 100.)], 2.),
        text((200., 0.), "x"),
        stroke(&[(0., 200.)], 10.),
    ]);
    let touching = |a: (f32, f32), b: (f32, f32)| {
        board.touching(&Area::between(p(a.0, a.1), p(b.0, b.1)), &measure)
    };
    // Around everything, from any corner.
    assert_eq!(touching((-20., -20.), (400., 400.)), [1, 2, 3]);
    assert_eq!(touching((400., 400.), (-20., -20.)), [1, 2, 3]);
    // Across the middle of the line, with no point of it inside.
    assert_eq!(touching((45., 40.), (60., 55.)), [1]);
    // In the line's box, but not on the line.
    assert_eq!(touching((60., 0.), (90., 30.)), NONE);
    // The edge of a text, and beside it.
    assert_eq!(touching((250., 20.), (260., 30.)), [2]);
    assert_eq!(touching((250., 21.), (260., 30.)), NONE);
    // The width of a dot.
    assert_eq!(touching((4., 195.), (20., 205.)), [3]);
    assert_eq!(touching((6., 195.), (20., 205.)), NONE);
}

#[test]
fn a_segment_finds_what_it_crosses() {
    let board = board([
        stroke(&[(0., 0.), (100., 0.)], 2.),
        text((0., 50.), "x"),
        stroke(&[(50., 200.)], 4.),
    ]);
    let along = |a: (f32, f32), b: (f32, f32), tolerance| {
        board.along(p(a.0, a.1), p(b.0, b.1), tolerance, &measure)
    };
    // A fast drag, whose ends are far from what it passes.
    assert_eq!(along((50., -500.), (50., 500.), 0.), [1, 2, 3]);
    assert_eq!(along((50., -500.), (50., 30.), 0.), [1]);
    // Alongside, within reach and not.
    assert_eq!(along((0., 6.), (100., 6.), 5.), [1]);
    assert_eq!(along((0., 6.1), (100., 6.1), 5.), NONE);
    // On the line itself, and a drag that did not move.
    assert_eq!(along((10., 0.), (90., 0.), 0.), [1]);
    assert_eq!(along((10., 0.), (10., 0.), 0.), [1]);
    assert_eq!(along((10., 60.), (10., 60.), 0.), [2]);
    assert_eq!(along((200., 0.), (200., 300.), 5.), NONE);
}

#[test]
fn areas_hold_their_items() {
    let mut board = board([stroke(&[(10., 10.), (30., -20.)], 4.)]);
    assert_eq!(
        board.area(&measure),
        Some(Area::between(p(8., -22.), p(32., 12.)))
    );
    board.add(text((100., 100.), "x"));
    let area = board.area(&measure).unwrap();
    assert_eq!(area, Area::between(p(8., -22.), p(200., 120.)));
    assert_eq!((area.width(), area.height()), (192., 142.));
    assert_eq!(area.center(), p(104., 49.));
    assert_eq!(Board::default().area(&measure), None);
}

// --- Changing ------------------------------------------------------------

#[test]
fn moving_takes_the_items_together_and_stays_on_the_board() {
    let mut board = board([
        stroke(&[(0., 0.), (10., 10.)], 2.),
        text((50., 50.), "x"),
        text((0., 0.), "stays"),
    ]);
    board.move_by(&set(&[1, 2]), 3.04, -7.);
    let shapes: Vec<Shape> = board.items().map(|item| item.shape.clone()).collect();
    assert_eq!(
        shapes,
        [
            stroke(&[(3., -7.), (13., 3.)], 2.),
            text((53., 43.), "x"),
            text((0., 0.), "stays")
        ]
    );
    // As far as the board goes, without changing shape.
    board.move_by(&set(&[1, 2]), 1e30, 0.);
    let area = board.item(1).unwrap().area(&measure);
    assert_eq!(area.width(), 12.);
    let Shape::Text(moved) = &board.item(2).unwrap().shape else { panic!() };
    assert_eq!(moved.at.x, MAX_COORD);
    assert_eq!(read(&board.to_json()), board);
    // A number that is none moves nothing.
    let before = board.clone();
    board.move_by(&set(&[1, 2]), f32::NAN, f32::INFINITY);
    board.move_by(&set(&[99]), 5., 5.);
    assert_eq!(read(&board.to_json()), board);
    assert_eq!(board.item(3), before.item(3));
}

#[test]
fn texts_change_and_strokes_do_not() {
    let mut board = board([text((1., 2.), "a"), stroke(&[(0., 0.)], 2.)]);
    assert!(board.set_text(1, "b\nc"));
    assert_eq!(board.item(1).unwrap().shape, text((1., 2.), "b\nc"));
    assert!(!board.set_text(2, "x") && !board.set_text(3, "x"));
}

#[test]
fn a_stroke_needs_a_point_and_real_numbers() {
    assert!(Stroke::new(vec![], Color::Ink, 2.).is_none());
    assert!(Stroke::new(vec![p(f32::NAN, 0.)], Color::Ink, 2.).is_none());
    assert!(Stroke::new(vec![p(0., 0.)], Color::Ink, f32::INFINITY).is_none());
    // Points that are the same once rounded are one.
    let dot = Stroke::new(vec![p(1., 1.), p(1.01, 1.01)], Color::Ink, 2.).unwrap();
    assert_eq!(dot.points(), [p(1., 1.)]);
}

#[test]
fn a_trail_is_thinned_and_ends_where_the_pen_left() {
    let mut trail = Trail::start(p(0., 0.), 2.);
    for n in 1..=95 {
        trail.push(p(n as f32 / 10., 0.));
    }
    let points: Vec<Pos> = trail.points().collect();
    let kept: Vec<f32> = points.iter().map(|p| p.x).collect();
    assert_eq!(kept, [0., 2., 4., 6., 8., 9.5]);
    // An end on a kept point is not repeated; a press alone is a dot.
    let mut trail = Trail::start(p(0., 0.), 2.);
    trail.push(p(4., 0.));
    assert_eq!(trail.points().count(), 2);
    assert_eq!(Trail::start(p(5., 5.), 2.).points().collect::<Vec<_>>(), [p(5., 5.)]);
}

// --- Undo and redo ---------------------------------------------------------

#[test]
fn every_kind_of_step_is_undone_and_redone() {
    let mut history = History::new(board([text((0., 0.), "start")]));
    let mut states = vec![history.board().slots.clone()];
    assert!(!history.can_undo() && !history.can_redo());
    assert!(!history.undo() && !history.redo());
    let steps: [&dyn Fn(&mut Board); 5] = [
        // A finished stroke, a move, a text edit.
        &|b| _ = b.add(stroke(&[(0., 0.), (50., 50.)], 2.)),
        &|b| b.move_by(&set(&[1, 2]), 10., 0.),
        &|b| _ = b.set_text(1, "edited"),
        // One erasing drag takes several items at once.
        &|b| b.remove(&set(&[1, 2])),
        &|b| _ = b.add(text((9., 9.), "last")),
    ];
    for step in steps {
        assert!(history.change(step));
        states.push(history.board().slots.clone());
    }
    for state in states.iter().rev().skip(1) {
        assert!(history.undo());
        assert_eq!(&history.board().slots, state);
    }
    assert!(!history.can_undo());
    for state in &states[1..] {
        assert!(history.redo());
        assert_eq!(&history.board().slots, state);
    }
    assert!(!history.can_redo());
}

#[test]
fn a_new_action_drops_the_redo_steps_and_nothing_is_no_step() {
    let mut history = History::new(Board::default());
    for n in 0..3 {
        assert!(history.change(|b| _ = b.add(text((n as f32, 0.), "x"))));
    }
    assert!(history.undo() && history.undo());
    // What changes nothing is not an action: the redo steps stay.
    assert!(!history.change(|_| {}));
    assert!(!history.change(|b| b.remove(&set(&[42]))));
    assert!(!history.change(|b| b.move_by(&set(&[1]), 0., 0.04)));
    assert!(!history.change(|b| _ = b.set_text(1, "x")));
    assert!(history.can_redo());
    assert!(history.change(|b| _ = b.add(text((9., 0.), "y"))));
    assert!(!history.can_redo() && !history.redo());
    assert_eq!(ids(history.board()), [1, 4]);
}

#[test]
fn steps_are_capped_and_share_their_items() {
    let mut history = History::new(board([stroke(&[(0., 0.), (9., 9.)], 2.)]));
    let first = history.board().item(1).unwrap().clone();
    for n in 0..MAX_UNDO_STEPS + 20 {
        assert!(history.change(|b| _ = b.add(text((n as f32, 0.), "x"))));
    }
    // The same item in every state, not a copy of it.
    assert!(Arc::ptr_eq(&first, history.board().item(1).unwrap()));
    let mut undone = 0;
    while history.undo() {
        undone += 1;
        assert!(Arc::ptr_eq(&first, history.board().item(1).unwrap()));
    }
    assert_eq!(undone, MAX_UNDO_STEPS);
    assert_eq!(history.board().items().count(), 21);
}

// --- Shapes, images and cards ------------------------------------------------

const SHAPES: &str = r##"{
  "version": 1,
  "items": [
    {"id": 1, "type": "rect", "color": "ink", "width": 2, "at": [10, 20], "size": [100, 50]},
    {"id": 2, "type": "ellipse", "color": "#3B82F6", "width": 4, "at": [-50, 0], "size": [40, 40], "fill": true},
    {"id": 3, "type": "line", "color": "ink", "width": 2, "from": [0, 0], "to": [100, 0.5]},
    {"id": 4, "type": "arrow", "color": "#E5484D", "width": 8, "from": [0, 100], "to": [0, 300]},
    {"id": 5, "type": "image", "path": "assets/a b.png", "at": [200, 0], "size": [320, 180]},
    {"id": 6, "type": "card", "path": "clips/2026-12-02 Title.md", "at": [600, 0]}
  ]
}
"##;

fn rect(a: (f32, f32), b: (f32, f32), fill: bool) -> Shape {
    Shape::Rect(Figure::new(p(a.0, a.1), p(b.0, b.1), Color::Ink, 2., fill).unwrap())
}

fn ellipse(a: (f32, f32), b: (f32, f32), fill: bool) -> Shape {
    Shape::Ellipse(Figure::new(p(a.0, a.1), p(b.0, b.1), Color::Ink, 2., fill).unwrap())
}

fn arrow(from: (f32, f32), to: (f32, f32), width: f32) -> Shape {
    Shape::Arrow(Line::new(p(from.0, from.1), p(to.0, to.1), Color::Ink, width).unwrap())
}

#[test]
fn shapes_images_and_cards_read_and_write_the_same_bytes() {
    let board = read(SHAPES);
    assert_eq!(board.to_json(), SHAPES);
    let shapes: Vec<&Shape> = board.items().map(|item| &item.shape).collect();
    assert_eq!(shapes[0], &rect((10., 20.), (110., 70.), false));
    let Shape::Ellipse(ellipse) = shapes[1] else { panic!() };
    assert!(ellipse.fill && ellipse.width == 4. && ellipse.color == Color::Fixed(0x3B82F6));
    assert_eq!(shapes[2], &Shape::Line(Line::new(p(0., 0.), p(100., 0.5), Color::Ink, 2.).unwrap()));
    let Shape::Arrow(arrow) = shapes[3] else { panic!() };
    assert_eq!((arrow.from, arrow.to, arrow.width), (p(0., 100.), p(0., 300.), 8.));
    assert_eq!(
        shapes[4],
        &Shape::Image(Picture::new("assets/a b.png", p(200., 0.), (320., 180.)).unwrap())
    );
    assert_eq!(
        shapes[5],
        &Shape::Card(Card::new("clips/2026-12-02 Title.md", p(600., 0.)).unwrap())
    );
    // An older build keeps them as items it does not know; this one writes
    // them back unchanged, wherever they are.
    let mut moved = read(SHAPES);
    moved.move_by(&set(&[1, 2, 3, 4, 5, 6]), 10., -10.);
    let again = read(&moved.to_json());
    assert_eq!(again, moved);
    assert!(moved.to_json().contains("\"at\": [20, 10], \"size\": [100, 50]"), "{}", moved.to_json());
    assert!(moved.to_json().contains("\"from\": [10, 90], \"to\": [10, 290]"));
}

#[test]
fn new_shapes_round_trip_with_odd_numbers() {
    let mut board = board([
        // Corners in any order; numbers to one decimal, within the board.
        rect((10.04, 50.), (-3.33, -7.77), true),
        ellipse((0., 0.), (0., 30.), false),
        Shape::Line(Line::new(p(-1e9, 5.55), p(1e9, -5.55), RED, 1e9).unwrap()),
        arrow((0., 0.), (0., 0.), 0.),
        Shape::Image(Picture::new("日本語/写真.jpg", p(999_990., 999_990.), (1e9, 1e9)).unwrap()),
        Shape::Card(Card::new("a.md", p(-0.04, 0.04)).unwrap()),
    ]);
    let json = board.to_json();
    assert_eq!(read(&json), board, "{json}");
    assert_eq!(read(&json).to_json(), json);
    assert!(json.contains("\"at\": [-3.3, -7.8], \"size\": [13.3, 57.8], \"fill\": true"), "{json}");
    assert!(json.contains("\"width\": 1000, \"from\": [-1000000, 5.6], \"to\": [1000000, -5.6]"), "{json}");
    assert!(json.contains("\"width\": 0.1, \"from\": [0, 0], \"to\": [0, 0]"), "{json}");
    assert!(json.contains("\"at\": [999990, 999990], \"size\": [10, 10]"), "{json}");
    assert!(json.contains("\"type\": \"card\", \"path\": \"a.md\", \"at\": [0, 0]"), "{json}");
    board.remove(&set(&[1, 2, 3, 4, 5, 6]));
    assert!(board.is_empty());

    // What cannot be one is none.
    assert!(Figure::new(p(f32::NAN, 0.), p(0., 0.), Color::Ink, 2., false).is_none());
    assert!(Line::new(p(0., 0.), p(0., 0.), Color::Ink, f32::NAN).is_none());
    for (path, size) in [
        ("../a.png", (10., 10.)),
        ("/a.png", (10., 10.)),
        ("a\\b.png", (10., 10.)),
        ("./a.png", (10., 10.)),
        ("", (10., 10.)),
        ("a.png", (0., 10.)),
        ("a.png", (10., f32::INFINITY)),
    ] {
        assert!(Picture::new(path, p(0., 0.), size).is_none(), "{path} {size:?}");
    }
    assert!(Card::new("../x.md", p(0., 0.)).is_none());
    assert!(Card::new("x.md", p(f32::NAN, 0.)).is_none());
}

#[test]
fn shapes_that_are_not_understood_are_kept() {
    let strange = [
        r#"{"id": 3, "type": "rect", "color": "ink", "width": 2, "at": [0, 0], "size": [-1, 5]}"#,
        r#"{"id": 3, "type": "rect", "color": "ink", "width": 2, "at": [0, 0], "size": [5]}"#,
        r#"{"id": 3, "type": "rect", "color": "ink", "width": 2, "at": [999999, 0], "size": [5, 5]}"#,
        r#"{"id": 3, "type": "rect", "color": "ink", "width": 2, "at": [0, 0], "size": [5, 5], "fill": "yes"}"#,
        r#"{"id": 3, "type": "ellipse", "color": "ink", "at": [0, 0], "size": [5, 5]}"#,
        r#"{"id": 3, "type": "line", "color": "ink", "width": 2, "from": [0, 0]}"#,
        r#"{"id": 3, "type": "arrow", "width": 2, "from": [0, 0], "to": [1, 1]}"#,
        r#"{"id": 3, "type": "image", "path": "../secret.png", "at": [0, 0], "size": [5, 5]}"#,
        r#"{"id": 3, "type": "image", "path": "C:/x.png", "at": [0, 0], "size": [5, 5]}"#,
        r#"{"id": 3, "type": "image", "path": "a//b.png", "at": [0, 0], "size": [5, 5]}"#,
        r#"{"id": 3, "type": "image", "path": "a.png", "at": [0, 0], "size": [0, 5]}"#,
        r#"{"id": 3, "type": "image", "path": 7, "at": [0, 0], "size": [5, 5]}"#,
        r#"{"id": 3, "type": "card", "path": "", "at": [0, 0]}"#,
        r#"{"id": 3, "type": "card", "path": "a.md"}"#,
    ];
    for raw in strange {
        let json = format!("{{\n  \"version\": 1,\n  \"items\": [\n    {raw}\n  ]\n}}\n");
        let board = read(&json);
        assert!(board.is_empty(), "{raw}");
        assert_eq!(board.to_json(), json, "{raw}");
    }
    // Fields of their own stay with them.
    let json = SHAPES.replace("\"fill\": true", "\"fill\": true, \"rounded\": 4");
    let mut board = read(&json);
    board.move_by(&set(&[2]), 1., 0.);
    assert!(board.to_json().contains("\"at\": [-49, 0], \"size\": [40, 40], \"fill\": true, \"rounded\": 4}"));
}

#[test]
fn a_board_of_this_build_goes_through_an_older_build_without_loss() {
    // An older build knows strokes and texts only. The new kinds are items
    // of a type it does not know: renamed to types this build does not know
    // either, they take the same way through the reader.
    const NEW_KINDS: [&str; 6] = ["rect", "ellipse", "line", "arrow", "image", "card"];
    let kind = |name: &str| format!("\"type\": \"{name}\"");
    let to_older = |json: &str| {
        NEW_KINDS
            .iter()
            .fold(json.to_string(), |json, name| json.replace(&kind(name), &kind(&format!("older-{name}"))))
    };
    let from_older = |json: &str| {
        NEW_KINDS
            .iter()
            .fold(json.to_string(), |json, name| json.replace(&kind(&format!("older-{name}")), &kind(name)))
    };
    let mut ours = read(SHAPES);
    let text_id = ours.add(text((0., 500.), "kept"));
    let json = ours.to_json();

    // The older build sees the text alone, and works on it.
    let mut older = read(&to_older(&json));
    assert_eq!(ids(&older), [text_id]);
    older.move_by(&set(&[text_id]), 5., 5.);
    let drawn = older.add(stroke(&[(0., 0.), (10., 10.)], 2.));
    // Its fresh id is none of the items it kept.
    assert!(drawn > text_id, "{drawn}");
    // Selecting everything and erasing it takes only what it knows.
    let all: HashSet<u64> = older.items().map(|item| item.id).collect();
    older.remove(&all);
    older.add(text((1., 1.), "after"));

    // Back in this build, every new item is there as it was, in its place.
    let back = read(&from_older(&older.to_json()));
    for id in 1..=6 {
        assert_eq!(back.item(id), ours.item(id), "{id}");
    }
    assert_eq!(ids(&back)[..6], [1, 2, 3, 4, 5, 6]);
    assert_eq!(back.items().count(), 7);
    // The lines of the new items are the very bytes this build wrote.
    for line in json.lines().filter(|line| NEW_KINDS.iter().any(|name| line.contains(&kind(name)))) {
        assert!(back.to_json().contains(line.trim_end_matches(',')), "{line}");
    }
}

#[test]
fn a_rectangle_is_hit_by_its_outline_and_when_filled_inside() {
    let board = board([rect((0., 0.), (100., 50.), false), rect((200., 0.), (300., 50.), true)]);
    let hit = |x, y, tolerance| board.hit(p(x, y), tolerance, &measure).map(|item| item.id);
    // On each edge, with its width.
    assert_eq!(hit(50., 0., 0.), Some(1));
    assert_eq!(hit(100.9, 25., 0.), Some(1));
    assert_eq!(hit(50., 51., 0.), Some(1));
    assert_eq!(hit(50., 52.1, 0.), None);
    assert_eq!(hit(50., 54., 3.), Some(1));
    // Not inside an empty one; inside a filled one.
    assert_eq!(hit(50., 25., 3.), None);
    assert_eq!(hit(250., 25., 0.), Some(2));
    assert_eq!(hit(305., 25., 0.), None);
    assert_eq!(hit(305., 25., 5.), Some(2));
}

#[test]
fn an_ellipse_is_hit_by_its_outline_and_when_filled_inside() {
    let board = board([ellipse((0., 0.), (100., 50.), false), ellipse((200., 0.), (300., 50.), true)]);
    let hit = |x, y| board.hit(p(x, y), 1., &measure).map(|item| item.id);
    assert_eq!(hit(50., 0.), Some(1));
    assert_eq!(hit(0., 25.), Some(1));
    assert_eq!(hit(100., 25.), Some(1));
    // Inside, and in the corner of its box outside it.
    assert_eq!(hit(50., 25.), None);
    assert_eq!(hit(4., 4.), None);
    assert_eq!(hit(250., 25.), Some(2));
    assert_eq!(hit(204., 4.), None);
    assert_eq!(hit(250., -1.5), Some(2));
}

#[test]
fn lines_and_arrows_are_hit_along_them_and_by_the_head() {
    let line = Line::new(p(0., 0.), p(100., 0.), Color::Ink, 2.).unwrap();
    let head = line.head().unwrap();
    // Either side of the tip, back along the line.
    assert!(head[0].x < 100. && head[1].x < 100.);
    assert!((head[0].y + head[1].y).abs() < 0.001 && head[0].y.abs() > 3.);
    // A short arrow keeps its head within half of it.
    let short = Line::new(p(0., 0.), p(10., 0.), Color::Ink, 8.).unwrap();
    assert!(short.head().unwrap().iter().all(|end| end.distance(short.to) <= 5.001));
    assert!(Line::new(p(1., 1.), p(1., 1.), Color::Ink, 2.).unwrap().head().is_none());

    let board = board([Shape::Line(line.clone()), arrow((0., 100.), (100., 100.), 2.)]);
    let hit = |x, y| board.hit(p(x, y), 0., &measure).map(|item| item.id);
    assert_eq!(hit(50., 1.), Some(1));
    assert_eq!(hit(50., 2.), None);
    assert_eq!(hit(50., 100.), Some(2));
    // The head of the arrow, off its line.
    let [left, _] = Line::new(p(0., 100.), p(100., 100.), Color::Ink, 2.).unwrap().head().unwrap();
    assert_eq!(hit(left.x, left.y), Some(2));
    assert_eq!(hit(left.x - 10., left.y), None);
    // Its area holds the head.
    let area = board.item(2).unwrap().area(&measure);
    assert!(area.contains(left) && area.min.y < 100. - 3.);
}

#[test]
fn images_and_cards_are_hit_inside_their_box() {
    let board = board([
        Shape::Image(Picture::new("a.png", p(0., 0.), (100., 50.)).unwrap()),
        Shape::Card(Card::new("n.md", p(200., 0.)).unwrap()),
    ]);
    let hit = |x, y| board.hit(p(x, y), 0., &measure).map(|item| item.id);
    assert_eq!(hit(50., 25.), Some(1));
    assert_eq!(hit(101., 25.), None);
    assert_eq!(hit(200. + CARD_SIZE.0 - 1., CARD_SIZE.1 - 1.), Some(2));
    assert_eq!(hit(200. + CARD_SIZE.0 + 1., 1.), None);
    assert_eq!(
        board.item(2).unwrap().area(&measure),
        Area::at(p(200., 0.), CARD_SIZE)
    );
}

#[test]
fn a_rectangle_and_an_eraser_find_shapes_by_what_is_drawn() {
    let board = board([
        rect((0., 0.), (100., 100.), false),
        rect((200., 0.), (300., 100.), true),
        ellipse((400., 0.), (500., 100.), false),
        ellipse((600., 0.), (700., 100.), true),
        arrow((0., 300.), (100., 300.), 2.),
    ]);
    let touching = |a: (f32, f32), b: (f32, f32)| {
        board.touching(&Area::between(p(a.0, a.1), p(b.0, b.1)), &measure)
    };
    // Inside each one, away from its outline.
    assert_eq!(touching((40., 40.), (60., 60.)), NONE);
    assert_eq!(touching((240., 40.), (260., 60.)), [2]);
    assert_eq!(touching((440., 40.), (460., 60.)), NONE);
    assert_eq!(touching((640., 40.), (660., 60.)), [4]);
    // Around all of them.
    assert_eq!(touching((-10., -10.), (710., 310.)), [1, 2, 3, 4, 5]);
    // Across an outline.
    assert_eq!(touching((-10., 40.), (10., 60.)), [1]);
    assert_eq!(touching((440., -10.), (460., 10.)), [3]);
    assert_eq!(touching((40., 295.), (60., 305.)), [5]);

    let along = |a: (f32, f32), b: (f32, f32)| board.along(p(a.0, a.1), p(b.0, b.1), 2., &measure);
    // A drag inside an empty one takes nothing, inside a filled one takes it.
    assert_eq!(along((30., 50.), (70., 50.)), NONE);
    assert_eq!(along((230., 50.), (270., 50.)), [2]);
    assert_eq!(along((430., 50.), (470., 50.)), NONE);
    assert_eq!(along((630., 50.), (670., 50.)), [4]);
    // A drag across them all.
    assert_eq!(along((-50., 50.), (750., 50.)), [1, 2, 3, 4]);
}

// --- Resizing ----------------------------------------------------------------

#[test]
fn a_resize_takes_every_kind_of_item_from_one_box_to_another() {
    let mut board = board([
        stroke(&[(0., 0.), (100., 50.)], 4.),
        text((0., 0.), "x"),
        rect((0., 0.), (100., 100.), true),
        arrow((0., 0.), (100., 100.), 2.),
        Shape::Image(Picture::new("a.png", p(50., 50.), (50., 50.)).unwrap()),
        Shape::Card(Card::new("n.md", p(100., 100.)).unwrap()),
    ]);
    let ids = set(&[1, 2, 3, 4, 5, 6]);
    let from = Area::between(p(0., 0.), p(100., 100.));
    let to = Area::between(p(10., 10.), p(210., 210.));
    board.scale(&ids, &from, &to);
    let shapes: Vec<Shape> = board.items().map(|item| item.shape.clone()).collect();
    // Places go along; widths stay.
    assert_eq!(shapes[0], stroke(&[(10., 10.), (210., 110.)], 4.));
    let Shape::Text(written) = &shapes[1] else { panic!() };
    assert_eq!((written.at, written.size, written.text.as_str()), (p(10., 10.), 32., "x"));
    assert_eq!(shapes[2], Shape::Rect(Figure::new(p(10., 10.), p(210., 210.), Color::Ink, 2., true).unwrap()));
    assert_eq!(shapes[3], arrow((10., 10.), (210., 210.), 2.));
    let Shape::Image(image) = &shapes[4] else { panic!() };
    assert_eq!((image.at, image.size), (p(110., 110.), (100., 100.)));
    // A card only moves.
    let Shape::Card(card) = &shapes[5] else { panic!() };
    assert_eq!(card.at, p(210., 210.));
    assert_eq!(read(&board.to_json()), board);

    // Not the same in both directions: the text takes the mean.
    let mut board = super::tests::board([text((0., 0.), "x"), rect((0., 0.), (100., 100.), false)]);
    board.scale(&set(&[1, 2]), &from, &Area::between(p(0., 0.), p(400., 100.)));
    let Shape::Text(written) = &board.item(1).unwrap().shape else { panic!() };
    assert_eq!(written.size, 32.);
    let Shape::Rect(rect) = &board.item(2).unwrap().shape else { panic!() };
    assert_eq!(rect.size, (400., 100.));
}

#[test]
fn a_flat_box_and_a_resize_to_nothing_stay_sound() {
    // A horizontal line has no height: it only moves up and down.
    let mut board = board([Shape::Line(Line::new(p(0., 0.), p(100., 0.), Color::Ink, 2.).unwrap())]);
    let from = board.item(1).unwrap().frame(&measure);
    assert_eq!(from, Area::between(p(0., 0.), p(100., 0.)));
    board.scale(&set(&[1]), &from, &Area::between(p(0., 20.), p(50., 40.)));
    let Shape::Line(line) = &board.item(1).unwrap().shape else { panic!() };
    assert_eq!((line.from, line.to), (p(0., 20.), p(50., 20.)));
    // A text never shrinks below the smallest size, nor grows past the largest.
    let mut board = super::tests::board([text((0., 0.), "x")]);
    let from = Area::between(p(0., 0.), p(100., 20.));
    board.scale(&set(&[1]), &from, &Area::between(p(0., 0.), p(0., 0.)));
    let Shape::Text(written) = &board.item(1).unwrap().shape else { panic!() };
    assert_eq!(written.size, MIN_EXTENT);
    board.scale(&set(&[1]), &from, &Area::between(p(0., 0.), p(1e9, 1e9)));
    let Shape::Text(written) = &board.item(1).unwrap().shape else { panic!() };
    assert_eq!(written.size, MAX_EXTENT);
}

#[test]
fn a_resize_is_one_step_and_nothing_is_no_step() {
    let mut history = History::new(board([rect((0., 0.), (10., 10.), false), text((50., 50.), "x")]));
    let from = Area::between(p(0., 0.), p(10., 10.));
    assert!(!history.change(|b| b.scale(&set(&[1]), &from, &from)));
    assert!(history.change(|b| b.scale(&set(&[1, 2]), &from, &Area::between(p(0., 0.), p(20., 20.)))));
    assert!(history.undo());
    assert_eq!(history.board().item(1).unwrap().shape, rect((0., 0.), (10., 10.), false));
}

#[test]
fn the_ends_of_a_line_move_and_only_those_of_a_line() {
    let mut board = board([arrow((0., 0.), (10., 0.), 2.), text((0., 0.), "x")]);
    assert!(board.set_ends(1, p(5., 5.), p(-20.04, 30.)));
    assert_eq!(board.item(1).unwrap().shape, arrow((5., 5.), (-20., 30.), 2.));
    assert!(!board.set_ends(2, p(0., 0.), p(1., 1.)));
    assert!(!board.set_ends(9, p(0., 0.), p(1., 1.)));
    let mut history = History::new(board);
    assert!(!history.change(|b| _ = b.set_ends(1, p(5., 5.), p(-20., 30.))));
    assert!(history.change(|b| _ = b.set_ends(1, p(5., 5.), p(-20., 31.))));
}

#[test]
fn frames_are_what_is_drawn_through() {
    let board = board([
        stroke(&[(0., 0.), (100., 50.)], 10.),
        text((0., 0.), "x"),
        rect((0., 0.), (100., 100.), false),
        Shape::Card(Card::new("n.md", p(0., 0.)).unwrap()),
    ]);
    let frame = |id| board.item(id).unwrap().frame(&measure);
    assert_eq!(frame(1), Area::between(p(0., 0.), p(100., 50.)));
    assert_eq!(frame(2), Area::between(p(0., 0.), p(100., 20.)));
    assert_eq!(frame(3), Area::between(p(0., 0.), p(100., 100.)));
    assert_eq!(frame(4), Area::at(p(0., 0.), CARD_SIZE));
}

// --- Several boards ------------------------------------------------------------

#[test]
fn every_json_file_in_the_folder_is_a_board_named_by_it() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    assert!(ws.board_names().unwrap().is_empty());
    let one = board([text((0., 0.), "one")]);
    for name in ["storyboard", "Plan 10", "plan 9", "日本語"] {
        ws.save_board(name, &one, None).unwrap().unwrap();
    }
    // What is not a board file is not one.
    fs::write(dir.path().join("boards/notes.md"), "x").unwrap();
    fs::create_dir(dir.path().join("boards/old.json")).unwrap();
    assert_eq!(ws.board_names().unwrap(), ["plan 9", "Plan 10", "storyboard", "日本語"]);
    let (read, _) = ws.read_board("Plan 10").unwrap().unwrap();
    assert_eq!(read, one);
    assert!(ws.read_board("nothing").unwrap().is_none());
    // The default board is the storyboard.
    assert_eq!(ws.read_storyboard().unwrap().unwrap().0, one);

    // A name that cannot be a file's is refused, and nothing is written.
    for bad in ["", "a/b", "..", "con", "a:b", "x.", "\u{1}"] {
        assert!(board_file(bad).is_err(), "{bad:?}");
        assert!(ws.save_board(bad, &one, None).is_err(), "{bad:?}");
        assert!(ws.read_board(bad).is_err(), "{bad:?}");
    }
    assert_eq!(board_file("Plan").unwrap().as_str(), "boards/Plan.json");
    assert_eq!(board_text_file("Plan").unwrap().as_str(), "boards/Plan.md");
}

#[test]
fn a_board_is_renamed_with_its_text_and_nothing_is_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let boards = dir.path().join(BOARDS_DIR);
    let one = board([text((0., 0.), "one")]);
    ws.save_board("a", &one, None).unwrap();
    fs::write(boards.join("a.md"), "text").unwrap();
    ws.rename_board("a", "b").unwrap();
    assert_eq!(names(&boards), ["b.json", "b.md"]);
    // Without a text, the board alone.
    ws.save_board("c", &one, None).unwrap();
    ws.rename_board("c", "d").unwrap();
    assert_eq!(names(&boards), ["b.json", "b.md", "d.json"]);
    // A board not saved yet has nothing to rename.
    ws.rename_board("new", "newer").unwrap();
    // Taken by the board or by the text: nothing moves.
    assert!(matches!(ws.rename_board("b", "d"), Err(FsError::AlreadyExists(_))));
    fs::write(boards.join("e.md"), "theirs").unwrap();
    assert!(matches!(ws.rename_board("b", "e"), Err(FsError::AlreadyExists(_))));
    assert_eq!(names(&boards), ["b.json", "b.md", "d.json", "e.md"]);
    assert_eq!(fs::read_to_string(boards.join("e.md")).unwrap(), "theirs");
    // Another case of the same name.
    ws.rename_board("b", "B").unwrap();
    assert_eq!(ws.board_names().unwrap(), ["B", "d"]);
    assert!(ws.rename_board("B", "x/y").is_err());
}

#[test]
fn pasted_copies_go_on_top_moved_together_as_one_step() {
    let mut history = History::new(board([rect((0., 0.), (10., 10.), true), text((5., 5.), "x")]));
    let shapes: Vec<Shape> = history.board().items().map(|item| item.shape.clone()).collect();
    let mut pasted = Vec::new();
    assert!(history.change(|b| pasted = b.paste(&shapes, 16., 16.)));
    assert_eq!(pasted, [3, 4]);
    assert_eq!(ids(history.board()), [1, 2, 3, 4]);
    assert_eq!(history.board().item(3).unwrap().shape, rect((16., 16.), (26., 26.), true));
    assert_eq!(history.board().item(4).unwrap().shape, text((21., 21.), "x"));
    // The originals stay; one undo takes the copies away.
    assert_eq!(history.board().item(1).unwrap().shape, shapes[0]);
    assert!(history.undo());
    assert_eq!(ids(history.board()), [1, 2]);
    // Not past the edge of the board.
    let mut board = Board::default();
    let ids = board.paste(&[text((999_990., 0.), "edge")], 100., 0.);
    let Shape::Text(edge) = &board.item(ids[0]).unwrap().shape else { panic!() };
    assert_eq!(edge.at.x, MAX_COORD);
}
