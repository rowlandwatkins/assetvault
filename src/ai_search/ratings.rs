//! Civitai image browsing levels are a set, not a maximum rating.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "u8", into = "u8")]
pub(crate) struct Ratings(u8);

impl Ratings {
    pub const PG: Self = Self(1);
    pub const NSFW: Self = Self(4 | 8 | 16);
    pub const LEVELS: [(u8, &'static str); 5] =
        [(1, "PG"), (2, "PG-13"), (4, "R"), (8, "X"), (16, "XXX")];
    pub fn contains(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
    pub fn toggle(self, bit: u8) -> Self {
        let next = self.0 ^ bit;
        if next == 0 { self } else { Self::from(next) }
    }
    pub(super) fn parameter(self) -> String {
        self.0.to_string()
    }
    pub(super) fn allows(self, item: &Value) -> bool {
        // Prefer the provider's precise rating; its legacy X collapses X and XXX.
        let bit = match &item["browsingLevel"] {
            Value::Null => match &item["nsfwLevel"] {
                Value::Null if item["nsfw"] != true => 1,
                Value::String(s) => match s.as_str() {
                    "None" | "PG" => 1,
                    "Soft" | "PG-13" => 2,
                    "Mature" | "R" => 4,
                    "X" => return self.0 & 24 == 24,
                    "XXX" => 16,
                    _ => return false,
                },
                level => level.as_u64().unwrap_or(0),
            },
            level => level.as_u64().unwrap_or(0),
        };
        matches!(bit, 1 | 2 | 4 | 8 | 16)
            && !(bit == 1 && item["nsfw"] == true)
            && self.contains(bit as u8)
    }
}
impl Default for Ratings {
    fn default() -> Self {
        Self::PG
    }
}
impl From<u8> for Ratings {
    fn from(mask: u8) -> Self {
        if (1..=31).contains(&mask) {
            Self(mask)
        } else {
            Self::PG
        }
    }
}
impl From<Ratings> for u8 {
    fn from(value: Ratings) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn invalid_or_empty_preferences_never_enable_more_content() {
        for n in [0, 32, 255] {
            assert_eq!(Ratings::from(n), Ratings::PG);
        }
        assert_eq!(Ratings::PG.toggle(1), Ratings::PG);
        assert_eq!(Ratings::NSFW.parameter(), "28");
        assert_eq!(Ratings::PG.toggle(2).parameter(), "3");
    }
    #[test]
    fn explicit_levels_and_legacy_ratings_respect_the_selection() {
        for (bit, _) in Ratings::LEVELS {
            let row = json!({"browsingLevel":bit,"nsfw":bit>1});
            assert!(Ratings::from(bit).allows(&row));
            assert_eq!(Ratings::NSFW.allows(&row), bit >= 4);
            assert_eq!(Ratings::PG.allows(&row), bit == 1);
        }
        assert!(!Ratings::PG.allows(&json!({"nsfw":true})));
        assert!(!Ratings::PG.allows(&json!({"browsingLevel":32})));
        assert!(Ratings::NSFW.allows(&json!({"nsfwLevel":"Mature"})));
        assert!(!Ratings::from(8).allows(&json!({"nsfwLevel":"X"})));
        assert!(!Ratings::NSFW.allows(&json!({})));
    }
}
