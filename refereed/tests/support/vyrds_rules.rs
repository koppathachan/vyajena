//! Vyrds data files for tests, written to a temp folder and read the way the
//! daemon reads them: a 7×7 board with no bonus cell, forty tiles that are all
//! `A` and racks of three, so every rack is `AAA` whatever the seed; `AA` and
//! `AAA` are the only words.
#![allow(dead_code, reason = "shared by several test programs")]

use std::path::Path;

use refereed::vyrds::Rules;
use vyrds_lexicon::WordList;
use vyrds_proto::{Message as _, v1};

const RULESET: &str = r#"{
  "format": 1,
  "name": "all-a",
  "rack_size": 3,
  "all_tiles_bonus": 0,
  "board": {
    "legend": { ".": { "letter": 1, "word": 1 } },
    "rows": [".......", ".......", ".......", ".......", ".......", ".......", "......."]
  },
  "tiles": { "blanks": 0, "letters": [{ "letter": "A", "count": 40, "points": 1 }] }
}"#;

/// The centre cell of the test board.
pub const CENTRE: u32 = 3;

/// Writes the test ruleset and word list into `dir` and loads them.
pub fn all_a(dir: &Path) -> Rules {
    let ruleset = dir.join("all-a.json");
    let words = dir.join("all-a.vwl");
    std::fs::write(&ruleset, RULESET).expect("write the ruleset");
    let list = WordList::from_words(1, ["AA", "AAA"]).expect("a word list");
    std::fs::write(&words, list.to_bytes()).expect("write the word list");
    Rules::load(&ruleset, &[words]).expect("the test rules load")
}

fn encoded(kind: v1::r#move::Kind) -> Vec<u8> {
    v1::Move { kind: Some(kind) }.encode_to_vec()
}

/// A placement of one `A` on each of `cells` (row, column).
pub fn place(cells: &[(u32, u32)]) -> Vec<u8> {
    encoded(v1::r#move::Kind::Place(v1::PlaceMove {
        placements: cells
            .iter()
            .map(|&(row, col)| v1::Placement {
                row,
                col,
                letter: "A".to_owned(),
                blank: false,
            })
            .collect(),
    }))
}

/// An exchange of `count` tiles.
pub fn exchange(count: usize) -> Vec<u8> {
    encoded(v1::r#move::Kind::Exchange(v1::ExchangeMove {
        tiles: vec![
            v1::Tile {
                letter: "A".to_owned(),
                blank: false,
            };
            count
        ],
    }))
}

/// A pass.
pub fn pass() -> Vec<u8> {
    encoded(v1::r#move::Kind::Pass(v1::PassMove {}))
}

/// A resignation.
pub fn resign() -> Vec<u8> {
    encoded(v1::r#move::Kind::Resign(v1::ResignMove {}))
}

/// The view `bytes` encode.
pub fn view(bytes: &[u8]) -> v1::GameView {
    v1::GameView::decode(bytes).expect("a view")
}

/// The refusal `bytes` encode.
pub fn refusal(bytes: &[u8]) -> v1::MoveRefusal {
    v1::MoveRefusal::decode(bytes).expect("a refusal")
}
