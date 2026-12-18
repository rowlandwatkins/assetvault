//! Civitai catalogue identity is the model ID, not the ID of an example image.
use super::{AiResult, Resource, Value, opt_str, preview_url, strip_html, value_id};
use std::collections::HashSet;

#[derive(Debug)]
pub(crate) struct Model {
    pub id: u64,
    pub kind: String,
    pub downloads: Option<u64>,
    pub description: Option<String>,
    pub versions: Vec<Version>,
    pub permissions: crate::model_record::Permissions,
}

#[derive(Debug)]
pub(crate) struct Version {
    pub id: u64,
    pub name: String,
    pub base: Option<String>,
    pub triggers: Vec<String>,
    pub files: Vec<ModelFile>,
    pub previews: Vec<Preview>,
}

#[derive(Debug)]
pub(crate) struct Preview {
    pub image_id: Option<u64>,
    pub thumb: String,
    pub large: String,
    pub generation: Generation,
    pub lookup_id: Option<u64>,
}

pub(super) fn preview(image: &Value) -> Option<Preview> {
    if !matches!(image["type"].as_str(), None | Some("image")) || !super::allowed_preview(image) {
        return None;
    }
    media_preview(image)
}

// The media feed has already checked its own rating selection. Model cards
// pass through the independent PG gate above.
pub(super) fn media_preview(image: &Value) -> Option<Preview> {
    let url = opt_str(image, "url")?;
    let generation = generation_fields(image);
    let lookup_id = if generation.is_empty() && image["hasMeta"] == true {
        id(image)
    } else {
        None
    };
    Some(Preview {
        image_id: id(image),
        thumb: preview_url(&url),
        large: url.replace("original=true", "width=1600"),
        generation,
        lookup_id,
    })
}

pub(crate) type Generation = Vec<(&'static str, String)>;

pub(super) fn matching_generation(
    data: &Value,
    expected: u64,
    ratings: super::Ratings,
) -> Generation {
    array(data, "items")
        .find(|item| id(item) == Some(expected) && item["type"] == "image" && ratings.allows(item))
        .map(generation_fields)
        .unwrap_or_default()
}

fn generation_fields(image: &Value) -> Generation {
    let meta = &image["meta"];
    let mut generation = Vec::new();
    for (label, keys) in [
        ("Prompt", &["prompt"][..]),
        ("Negative prompt", &["negativePrompt", "negative_prompt"]),
        ("Sampler", &["sampler"]),
        ("Steps", &["steps"]),
        ("CFG scale", &["cfgScale", "cfg_scale"]),
        ("Seed", &["seed"]),
        ("Size", &["Size", "size"]),
        ("Clip skip", &["clipSkip", "Clip skip"]),
        ("Model", &["Model", "model"]),
    ] {
        let value = [&meta["meta"], meta].into_iter().find_map(|m| {
            keys.iter().find_map(|key| match &m[*key] {
                Value::Number(n) => Some(n.to_string()),
                Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
                _ => None,
            })
        });
        if let Some(value) = value {
            generation.push((label, value));
        }
    }
    generation
}

#[derive(Debug)]
pub(crate) struct ModelFile {
    pub source: Option<crate::weights::Source>,
    pub name: String,
    pub size_kb: Option<f64>,
    pub format: Option<String>,
    pub sha256: Option<String>,
}

fn id(item: &Value) -> Option<u64> {
    value_id(item)?.parse().ok().filter(|&id| id != 0)
}
fn array<'a>(item: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> {
    item[field].as_array().into_iter().flatten()
}
fn strings(item: &Value, field: &str) -> Vec<String> {
    array(item, field)
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn version(item: &Value, site: super::Site) -> Option<Version> {
    let id = id(item)?;
    let files = array(item, "files")
        .filter_map(|f| {
            Some(ModelFile {
                source: crate::weights::Source::from_listing(f, id, site),
                name: opt_str(f, "name")?,
                size_kb: f["sizeKB"].as_f64().filter(|n| *n >= 0.),
                format: opt_str(&f["metadata"], "format"),
                sha256: opt_str(&f["hashes"], "SHA256"),
            })
        })
        .collect();
    let previews = array(item, "images").filter_map(preview).collect();
    Some(Version {
        id,
        name: opt_str(item, "name").unwrap_or_else(|| format!("Version {id}")),
        base: opt_str(item, "baseModel"),
        triggers: strings(item, "trainedWords"),
        files,
        previews,
    })
}

#[cfg(test)]
pub(crate) fn parse_models(data: &Value) -> Vec<AiResult> {
    parse_for_site(data, super::Site::default())
}
pub(super) fn parse_for_site(data: &Value, site: super::Site) -> Vec<AiResult> {
    let mut seen = HashSet::new();
    array(data, "items")
        .filter_map(|item| {
            let model_id = id(item)?;
            if item["nsfw"] == true || !seen.insert(model_id) {
                return None;
            }
            let mut version_ids = HashSet::new();
            let versions: Vec<_> = array(item, "modelVersions")
                .filter_map(|v| version(v, site))
                .filter(|v| version_ids.insert(v.id))
                .collect();
            let cover = versions
                .iter()
                .find_map(|v| v.previews.first())
                .map(|p| p.thumb.clone())
                .unwrap_or_default();
            let model = Model {
                id: model_id,
                permissions: crate::model_record::Permissions::from_listing(item),
                kind: opt_str(item, "type").unwrap_or_else(|| "Model".into()),
                downloads: item["stats"]["downloadCount"].as_u64(),
                description: opt_str(item, "description")
                    .map(|s| strip_html(&s))
                    .filter(|s| !s.is_empty()),
                versions,
            };
            Some(AiResult {
                resource: Resource::Model(model.into()),
                key: format!("model:{model_id}"),
                label: opt_str(item, "name").unwrap_or_else(|| format!("Model {model_id}")),
                thumb_url: cover,
                id: model_id.to_string(),
                image_url: format!("https://{}/models/{model_id}", site.host()),
                username: opt_str(&item["creator"], "username").unwrap_or_default(),
                model_name: None,
                tags: strings(item, "tags"),
                prompt: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn multiple_previews_keep_one_card_and_all_versions() {
        let rows = parse_models(&json!({"items":[{"id":77,"name":"Mountain","type":"LORA",
            "creator":{"username":"artist"},"description":"<p>A landscape</p>","stats":{"downloadCount":8},
            "modelVersions":[{"id":"201","name":"new","baseModel":"SDXL","trainedWords":["sky"],
            "files":[{"name":"mountain.safetensors","sizeKB":512.5,"hashes":{"SHA256":"abc"}}],
            "images":[{"type":"video","url":"clip"},{"id":5,"url":"one"},{"id":6,"url":"two"}]},
            {"id":200,"name":"old"},{"id":201}]},{"id":"77"}],"metadata":{"nextPage":"next"}}));
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.key, "model:77");
        assert_eq!(r.thumb_url, "one");
        assert_eq!(r.username, "artist");
        let Resource::Model(model) = &r.resource else {
            panic!()
        };
        assert_eq!(model.description.as_deref(), Some("A landscape"));
        assert_eq!(model.versions.len(), 2);
        let v = &model.versions[0];
        assert_eq!(v.id, 201);
        assert_eq!(
            v.previews
                .iter()
                .map(|p| p.thumb.as_str())
                .collect::<Vec<_>>(),
            ["one", "two"]
        );
        assert_eq!(v.files[0].sha256.as_deref(), Some("abc"));
        assert_eq!(v.triggers, ["sky"]);
    }
    #[test]
    fn missing_generation_requires_a_valid_advertised_image_id() {
        let mut item = json!({"id":44,"url":"cover","hasMeta":true});
        assert_eq!(preview(&item).unwrap().lookup_id, Some(44));
        item["hasMeta"] = json!(false);
        assert_eq!(preview(&item).unwrap().lookup_id, None);
        item["hasMeta"] = json!(true);
        item["meta"] = json!({"prompt":"inline"});
        assert_eq!(preview(&item).unwrap().lookup_id, None);
    }
    #[test]
    fn lookup_requires_matching_id_type_and_rating() {
        let data = json!({"items":[{"id":5,"type":"video","meta":{"seed":3}}, {"id":6,"type":"image","browsingLevel":4,"meta":{"seed":4}}, {"id":7,"type":"image","browsingLevel":1,"meta":{"id":7,"meta":{"seed":0,"prompt":"test"}}}]});
        for id in [4, 5, 6] {
            assert!(matching_generation(&data, id, Default::default()).is_empty());
        }
        assert_eq!(
            matching_generation(&data, 7, Default::default()),
            [("Prompt", "test".into()), ("Seed", "0".into())]
        );
    }
    #[test]
    fn generation_belongs_to_the_individual_still() {
        let v=version(&json!({"id":4,"images":[{"url":"a/original=true/b","meta":{"meta":{"prompt":"  first\nline","seed":0},"cfgScale":5.5,"steps":20}}, {"url":"second","meta":{"negativePrompt":"noise"}},{"url":"third"}]}),Default::default()).unwrap();
        assert_eq!(v.previews[0].large, "a/width=1600/b");
        assert_eq!(
            v.previews[0].generation,
            [
                ("Prompt", "  first\nline".into()),
                ("Steps", "20".into()),
                ("CFG scale", "5.5".into()),
                ("Seed", "0".into())
            ]
        );
        assert_eq!(
            v.previews[1].generation,
            [("Negative prompt", "noise".into())]
        );
        assert!(v.previews[2].generation.is_empty());
    }
    #[test]
    fn flagged_models_and_previews_are_skipped() {
        let rows = parse_models(
            &json!({"items":[{"id":1,"nsfw":true},{"id":2,"nsfwLevel":31,"modelVersions":[{"id":3,"images":[{"url":"skip","nsfwLevel":"Soft"},{"url":"ok","browsingLevel":1}]}]}]}),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].thumb_url, "ok");
    }
    #[test]
    fn missing_covers_do_not_hide_models_or_create_invalid_targets() {
        let rows = parse_models(&json!({"items":[{}, {"id":0}, {"id":"bad"}, {"id":8},
            {"id":9,"modelVersions":[{"id":10,"images":[{"type":"video","url":"clip"}]}]}]}));
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.thumb_url.is_empty()));
        assert_eq!(rows[1].key, "model:9");
    }
}
