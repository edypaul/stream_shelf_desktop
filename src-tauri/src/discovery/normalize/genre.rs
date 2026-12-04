//! Genre mapping (research.md R8; data-model.md `channel_genres.genre`).

use crate::models::channel::Genre;

const SYNONYMS: &[(Genre, &[&str])] = &[
    (Genre::News, &["news", "business", "weather", "legislative"]),
    (Genre::Sports, &["sports", "sport", "outdoor", "auto"]),
    (
        Genre::Movies,
        &["movies", "movie", "film", "films", "classic"],
    ),
    (
        Genre::Entertainment,
        &[
            "entertainment",
            "series",
            "comedy",
            "lifestyle",
            "cooking",
            "travel",
            "shop",
            "relax",
        ],
    ),
    (Genre::Kids, &["kids", "children", "animation", "family"]),
    (Genre::Music, &["music"]),
    (
        Genre::Documentary,
        &["documentary", "science", "education", "culture"],
    ),
    (Genre::General, &["general"]),
];

fn map_one(part: &str) -> Genre {
    let key = part.trim().to_lowercase();
    SYNONYMS
        .iter()
        .find(|(_, names)| names.contains(&key.as_str()))
        .map_or(Genre::Other, |(genre, _)| *genre)
}

/// Genres for a group title split on `;`. Always at least one (`other` when there is no
/// group); deduplicated in first-seen order. Unrecognized parts map to `other` (FR-015).
pub fn from_group(group: Option<&str>) -> Vec<Genre> {
    let mut out: Vec<Genre> = Vec::new();
    for part in group
        .unwrap_or("")
        .split(';')
        .filter(|p| !p.trim().is_empty())
    {
        let genre = map_one(part);
        if !out.contains(&genre) {
            out.push(genre);
        }
    }
    merge(out, &[])
}

/// Union of two genre lists (duplicate entries in a source), keeping first-seen order.
pub fn merge(mut a: Vec<Genre>, b: &[Genre]) -> Vec<Genre> {
    for g in b {
        if !a.contains(g) {
            a.push(*g);
        }
    }
    if a.is_empty() {
        a.push(Genre::Other);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_synonym_maps() {
        for (genre, names) in SYNONYMS {
            for name in *names {
                assert_eq!(from_group(Some(name)), vec![*genre], "{name}");
                assert_eq!(from_group(Some(&name.to_uppercase())), vec![*genre]);
            }
        }
    }

    #[test]
    fn splits_dedupes_and_falls_back_to_other() {
        assert_eq!(
            from_group(Some("News;Sports")),
            vec![Genre::News, Genre::Sports]
        );
        assert_eq!(
            from_group(Some("news; Business ;sports")),
            vec![Genre::News, Genre::Sports]
        );
        assert_eq!(from_group(Some("Undefined")), vec![Genre::Other]);
        assert_eq!(
            from_group(Some("Weird;News")),
            vec![Genre::Other, Genre::News]
        );
        assert_eq!(from_group(Some("")), vec![Genre::Other]);
        assert_eq!(from_group(None), vec![Genre::Other]);
    }

    #[test]
    fn merge_is_an_ordered_union() {
        assert_eq!(
            merge(vec![Genre::Other], &[Genre::Music]),
            vec![Genre::Other, Genre::Music]
        );
        assert_eq!(
            merge(vec![Genre::News], &[Genre::News, Genre::Kids]),
            vec![Genre::News, Genre::Kids]
        );
    }
}
