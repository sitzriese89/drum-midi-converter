//! The map catalog (`drum_map::catalog`): the built-ins plus the user maps
//! passed with each call.
//!
//! Each binding is a thin wasm wrapper around a plain-Rust `*_inner`
//! function; the inner functions are what the unit tests exercise (they run
//! natively under `cargo test`).

use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::{maps_with, to_js};

/// One map of the catalog: a built-in or a user map.
#[derive(Serialize, Debug)]
pub struct MapInfo {
    /// Stable lowercase kebab-case id: `ggd-invasion`, `gm`.
    pub id: String,
    /// Display name, e.g. `GetGood Drums Invasion`.
    pub name: String,
}

/// One note of a map's vocabulary: MIDI note number and display name.
#[derive(Serialize, Debug)]
pub struct NoteName {
    /// MIDI note number (0-127).
    pub note: u8,
    /// Display name, e.g. `Kick In`.
    pub name: String,
}

/// All built-in maps in catalog (declaration) order, then the maps in
/// `user_maps` (TOML texts) in the given order. Throws when a user map is
/// broken or its id is taken.
#[wasm_bindgen]
pub fn list_maps(user_maps: Option<Vec<String>>) -> Result<JsValue, JsError> {
    to_js(&list_maps_inner(user_maps).map_err(|e| JsError::new(&e))?)
}

/// The full note vocabulary of one map (SPEC §4.2: reassign to any target
/// note), sorted ascending by note number. The map is a built-in or one of
/// `user_maps` (TOML texts). Throws for an unknown map id.
#[wasm_bindgen]
pub fn map_notes(map_id: &str, user_maps: Option<Vec<String>>) -> Result<JsValue, JsError> {
    to_js(&map_notes_inner(map_id, user_maps).map_err(|e| JsError::new(&e))?)
}

fn list_maps_inner(user_maps: Option<Vec<String>>) -> Result<Vec<MapInfo>, String> {
    Ok(maps_with(user_maps)?
        .into_iter()
        .map(|map| MapInfo {
            id: map.id,
            name: map.name,
        })
        .collect())
}

fn map_notes_inner(map_id: &str, user_maps: Option<Vec<String>>) -> Result<Vec<NoteName>, String> {
    let map = maps_with(user_maps)?
        .into_iter()
        .find(|m| m.id == map_id)
        .ok_or_else(|| format!("unknown map id \"{map_id}\""))?;
    // BTreeMap: iteration is already sorted ascending by note number.
    Ok(map
        .notes
        .into_iter()
        .map(|(note, entry)| NoteName {
            note,
            name: entry.name,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::user_maps;

    #[test]
    fn list_maps_shape() {
        let maps = list_maps_inner(None).unwrap();
        assert_eq!(maps.len(), 7);
        assert_eq!(maps[0].id, "gm");
        assert_eq!(maps[0].name, "General MIDI");
        assert!(maps.iter().all(|m| !m.id.is_empty() && !m.name.is_empty()));
        assert!(maps.iter().any(|m| m.id == "ggd-invasion"));
    }

    #[test]
    fn map_notes_full_vocabulary() {
        let notes = map_notes_inner("gm", None).unwrap();
        assert_eq!(notes.len(), 47);
        // Sorted ascending, note -> display name.
        assert!(notes.windows(2).all(|w| w[0].note < w[1].note));
        let kick = notes.iter().find(|n| n.note == 36).unwrap();
        assert_eq!(kick.name, "Bass Drum 1");
    }

    #[test]
    fn user_maps_are_listed_last_with_their_notes() {
        let maps = list_maps_inner(user_maps()).unwrap();
        assert_eq!(maps.len(), 8);
        assert_eq!(maps[7].id, "my-kit");
        assert_eq!(maps[7].name, "My Kit");
        let notes = map_notes_inner("my-kit", user_maps()).unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].note, 60);
        assert_eq!(notes[0].name, "My Kick");
    }

    #[test]
    fn map_notes_unknown_id_is_an_error() {
        let err = map_notes_inner("no-such-map", user_maps()).unwrap_err();
        assert!(err.contains("unknown map id \"no-such-map\""), "{err}");
    }
}
