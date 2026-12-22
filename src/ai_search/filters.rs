//! Civitai accepts different list encodings for the two endpoints.
use super::{BrowseTab, Site, Url, Value, fetch_json};
use std::collections::BTreeSet;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Filters {
    pub bases: BTreeSet<String>,
    pub period: Option<&'static str>,
    pub models: ModelFilters,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelFilters {
    pub kinds: BTreeSet<String>,
    pub generation: bool,
    pub platform: bool,
    pub early: bool,
}
impl Filters {
    pub fn count(&self, tab: BrowseTab) -> usize {
        let m = &self.models;
        self.bases.len()
            + usize::from(self.period.is_some())
            + if tab == BrowseTab::Models {
                m.kinds.len()
                    + usize::from(m.generation)
                    + usize::from(m.platform)
                    + usize::from(m.early)
            } else {
                0
            }
    }
    pub fn clear(&mut self, tab: BrowseTab) {
        self.bases.clear();
        self.period = None;
        if tab == BrowseTab::Models {
            self.models = ModelFilters::default();
        }
    }
    pub(super) fn append(&self, url: &mut Url, tab: BrowseTab) {
        let mut pairs = url.query_pairs_mut();
        if let Some(period) = self.period {
            pairs.append_pair("period", period);
        }
        if tab == BrowseTab::Models {
            for base in &self.bases {
                pairs.append_pair("baseModels", base);
            }
            let m = &self.models;
            for kind in &m.kinds {
                pairs.append_pair("types", kind);
            }
            for (name, enabled) in [
                ("supportsGeneration", m.generation),
                ("fromPlatform", m.platform),
                ("earlyAccess", m.early),
            ] {
                if enabled {
                    pairs.append_pair(name, "true");
                }
            }
        } else if !self.bases.is_empty() {
            pairs.append_pair(
                "baseModels",
                &self
                    .bases
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
    }
}

pub(crate) struct Options {
    pub bases: BTreeSet<String>,
    pub kinds: BTreeSet<String>,
}
impl Options {
    pub fn load(site: Site) -> Result<Self, String> {
        let json = fetch_json(&site.endpoint("enums")).map_err(|e| e.message)?;
        Self::parse(&json).ok_or_else(|| "No filter choices returned by Civitai".into())
    }
    fn parse(json: &Value) -> Option<Self> {
        let names = |key: &str| -> BTreeSet<String> {
            json[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|v| {
                    !v.trim().is_empty()
                        && v.len() <= 80
                        && !v.contains(',')
                        && !v.chars().any(char::is_control)
                })
                .take(512)
                .map(str::to_owned)
                .collect()
        };
        let bases = names("BaseModel");
        let kinds = names("ModelType");
        if bases.is_empty() || kinds.is_empty() {
            return None;
        }
        Some(Self { bases, kinds })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_search::{Discovery, Ratings, SearchType};
    #[test]
    fn scopes_are_combined_across_pages() {
        let mut f = Filters {
            period: Some("Week"),
            ..Filters::default()
        };
        f.bases.extend(["Krea 2".into(), "SDXL 1.0".into()]);
        f.models.kinds.extend(["LORA".into(), "Checkpoint".into()]);
        f.models.platform = true;
        for tab in [BrowseTab::Models, BrowseTab::Images, BrowseTab::Videos] {
            let scope = Discovery {
                site: Site::Red,
                tab,
                filters: f.clone(),
                ratings: Ratings::PG,
                field: SearchType::User,
                query: "creator".into(),
                sort: "Newest",
                tag_ids: None,
            };
            for cursor in [None, Some("page+2")] {
                let url = scope.url(cursor);
                let values = |name: &str| {
                    url.query_pairs()
                        .filter(|(key, _)| key == name)
                        .map(|(_, v)| v.into_owned())
                        .collect::<Vec<_>>()
                };
                assert_eq!(values("period"), ["Week"]);
                assert_eq!(values("username"), ["creator"]);
                assert_eq!(values("cursor"), cursor.into_iter().collect::<Vec<_>>());
                if tab == BrowseTab::Models {
                    assert_eq!(values("types"), ["Checkpoint", "LORA"]);
                    assert_eq!(values("baseModels"), ["Krea 2", "SDXL 1.0"]);
                    assert_eq!(values("fromPlatform"), ["true"]);
                } else {
                    assert_eq!(values("baseModels"), ["Krea 2,SDXL 1.0"]);
                    assert!(values("types").is_empty());
                    assert!(values("fromPlatform").is_empty());
                    assert_eq!(values("browsingLevel"), ["1"]);
                }
            }
        }
    }
    #[test]
    fn media_clear_preserves_model_only_choices() {
        let mut f = Filters {
            period: Some("Month"),
            ..Filters::default()
        };
        f.models.generation = true;
        f.bases.insert("Krea 2".into());
        assert_eq!(f.count(BrowseTab::Models), 3);
        assert_eq!(f.count(BrowseTab::Videos), 2);
        f.clear(BrowseTab::Images);
        assert_eq!(f.count(BrowseTab::Models), 1);
        f.clear(BrowseTab::Models);
        assert_eq!(f, Filters::default());
    }
    #[test]
    fn provider_choices_are_bounded_and_unambiguous() {
        let opts = Options::parse(
            &serde_json::json!({"BaseModel":["Krea 2","a,b",null,"Krea 2"],"ModelType":["LORA"]}),
        )
        .unwrap();
        assert_eq!(opts.bases.len(), 1);
        assert!(opts.bases.contains("Krea 2"));
        assert!(Options::parse(&Value::Null).is_none());
    }
}
