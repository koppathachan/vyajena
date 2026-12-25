//! vyrds-games: The referee is the judge of a Vyrds game. What the judge
//! plays by: the ruleset a new game is pinned to and the word lists it checks
//! words in, read once from the files `[vyrds]` in `refereed.toml` names.

use std::path::{Path, PathBuf};

use vyrds_lexicon::{Library, ListId, WordList};

/// Why the Vyrds data files cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum RulesError {
    /// The ruleset file cannot be read or is no ruleset.
    #[error("vyrds.ruleset: {0}")]
    Ruleset(String),
    /// A word list file cannot be read or is no word list.
    #[error("vyrds.word_lists: {path}: {reason}")]
    WordList {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// No word list is named.
    #[error("vyrds.word_lists names no word list")]
    NoWordList,
}

/// The ruleset and the word lists the referee judges Vyrds games with.
pub struct Rules {
    library: Library,
    ruleset: Vec<u8>,
    word_list: ListId,
}

impl std::fmt::Debug for Rules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rules")
            .field("word_lists", &self.library.len())
            .field("word_list_version", &self.word_list.version)
            .field("ruleset_bytes", &self.ruleset.len())
            .finish()
    }
}

impl Rules {
    /// Reads the ruleset file and every word list file. A new game is pinned
    /// to the ruleset and to the newest list; a game started under an older
    /// list goes on while that list is still named.
    pub fn load(ruleset: &Path, word_lists: &[PathBuf]) -> Result<Self, RulesError> {
        let rules =
            vyrds_ruleset_file::load(ruleset).map_err(|e| RulesError::Ruleset(e.to_string()))?;
        let ruleset = vyrds_referee::ruleset_message(&rules)
            .map_err(|e| RulesError::Ruleset(e.to_string()))?;
        let mut library = Library::new();
        for path in word_lists {
            let failed = |reason: String| RulesError::WordList {
                path: path.clone(),
                reason,
            };
            let bytes = std::fs::read(path).map_err(|e| failed(e.to_string()))?;
            let list = WordList::from_bytes(&bytes).map_err(|e| failed(e.to_string()))?;
            library.add(list).map_err(|e| failed(e.to_string()))?;
        }
        let word_list = library.newest().ok_or(RulesError::NoWordList)?.id();
        Ok(Self {
            library,
            ruleset,
            word_list,
        })
    }

    /// The word lists.
    pub(super) fn library(&self) -> &Library {
        &self.library
    }

    /// The `vyrds.v1` ruleset a new game is pinned to.
    pub(super) fn ruleset(&self) -> &[u8] {
        &self.ruleset
    }

    /// The word list a new game is pinned to.
    pub(super) fn word_list(&self) -> ListId {
        self.word_list
    }
}
