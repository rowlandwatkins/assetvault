//! Public Civitai catalogue requests. Rebuild every page from the original
//! filter scope; a response supplies an opaque cursor, never a destination.
mod model;
mod ratings;
pub(crate) use model::Generation;
#[cfg(test)]
pub(crate) use model::parse_models;
pub(crate) use ratings::Ratings;
use reqwest::{Url, blocking::Client};
use serde_json::Value;
use std::{io::Read, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BrowseTab {
    Models,
    Images,
    Videos,
}
impl BrowseTab {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Models => "Models",
            Self::Images => "Images",
            Self::Videos => "Videos",
        }
    }
    pub(super) fn fields(self) -> &'static [SearchType] {
        use SearchType::*;
        match self {
            Self::Models => &[Model, Tag, User],
            _ => &[User],
        }
    }
    pub(super) fn sorts(self) -> &'static [&'static str] {
        match self {
            Self::Models => &[
                "Most Downloaded",
                "Highest Rated",
                "Most Liked",
                "Newest",
                "Oldest",
            ],
            _ => &[
                "Newest",
                "Most Reactions",
                "Most Comments",
                "Most Collected",
                "Oldest",
            ],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchType {
    Model,
    Tag,
    User,
}
impl SearchType {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Model => "Model",
            Self::Tag => "Tag",
            Self::User => "Creator",
        }
    }
    fn parameter(self) -> &'static str {
        match self {
            Self::Model => "query",
            Self::Tag => "tag",
            Self::User => "username",
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Site {
    #[default]
    #[serde(rename = "civitai.red")]
    Red,
    #[serde(rename = "civitai.com")]
    Com,
}
#[cfg(debug_assertions)]
fn parse_mock_base(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && matches!(
            url.host_str(),
            Some("127.0.0.1" | "localhost" | "::1" | "[::1]")
        )
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

#[cfg(debug_assertions)]
fn mock_base() -> Option<Url> {
    parse_mock_base(&std::env::var("ASSETVAULT_CIVITAI_MOCK").ok()?)
}

#[cfg(debug_assertions)]
fn mock_media_matches(url: &Url, base: &Url) -> bool {
    url.scheme() == base.scheme()
        && url.host_str() == base.host_str()
        && url.port() == base.port()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/media/")
}

impl Site {
    pub(crate) fn host(self) -> &'static str {
        match self {
            Self::Red => "civitai.red",
            Self::Com => "civitai.com",
        }
    }
    fn endpoint(self, path: &str) -> Url {
        let prefix = if path.starts_with("trpc/") {
            "api"
        } else {
            "api/v1"
        };
        #[cfg(debug_assertions)]
        if let Some(base) = mock_base() {
            return base.join(&format!("{prefix}/{path}")).unwrap();
        }
        Url::parse(&format!("https://{}/{prefix}/{path}", self.host())).unwrap()
    }
}

#[derive(Clone, Debug)]
pub(super) enum Resource {
    Model(std::sync::Arc<model::Model>),
    Image(std::sync::Arc<model::Preview>),
    Video,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MediaTag {
    pub id: u64,
    pub name: String,
}

impl Resource {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Model(_) => "Model",
            Self::Image(_) => "Image",
            Self::Video => "Video",
        }
    }
}
#[derive(Clone, Debug)]
pub(super) struct AiResult {
    pub resource: Resource,
    pub key: String,
    pub id: String,
    pub label: String,
    pub image_url: String,
    pub thumb_url: String,
    pub username: String,
    pub model_name: Option<String>,
    pub tags: Vec<String>,
    pub prompt: Option<String>,
}
pub(super) struct SearchResponse {
    pub results: Vec<AiResult>,
    pub next: Option<String>,
}
#[derive(Debug)]
pub(super) struct FetchError {
    pub message: String,
    pub retry_after: Option<u64>,
}
impl FetchError {
    fn other(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry_after: None,
        }
    }
}
fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    let seconds = if let Ok(n) = raw.parse::<f64>() {
        n
    } else {
        let date = chrono::DateTime::parse_from_rfc2822(raw).ok()?;
        (date.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_milliseconds() as f64 / 1000.
    };
    seconds
        .is_finite()
        .then(|| seconds.ceil().clamp(1., 300.) as u64)
}
fn client() -> Option<&'static Client> {
    if crate::edition::is_store() {
        return None;
    }
    static CLIENT: std::sync::OnceLock<Option<Client>> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(25))
                .user_agent(concat!("AssetVault/", env!("CARGO_PKG_VERSION")))
                .build()
                .ok()
        })
        .as_ref()
}
fn limited(response: reqwest::blocking::Response, max: u64) -> Option<Vec<u8>> {
    if response.content_length().is_some_and(|n| n > max) {
        return None;
    }
    let mut buf = Vec::new();
    response.take(max + 1).read_to_end(&mut buf).ok()?;
    (!buf.is_empty() && buf.len() as u64 <= max).then_some(buf)
}
#[derive(Clone)]
pub(super) struct Discovery {
    pub filters: filters::Filters,
    pub site: Site,
    pub ratings: Ratings,
    pub tab: BrowseTab,
    pub field: SearchType,
    pub query: String,
    pub sort: &'static str,
    /// When set, restrict media results to these numeric tag IDs (`tags=`).
    pub tag_ids: Option<Vec<u64>>,
}
impl Discovery {
    fn url(&self, cursor: Option<&str>) -> Url {
        let mut url = self.site.endpoint("models");
        if self.tab == BrowseTab::Models {
            url.query_pairs_mut()
                .append_pair("limit", "20")
                .append_pair("nsfw", "false");
        } else {
            url.set_path("/api/v1/images");
            url.query_pairs_mut()
                .append_pair("limit", "24")
                .append_pair("browsingLevel", &self.ratings.parameter())
                .append_pair("withMeta", "true")
                .append_pair(
                    "type",
                    if self.tab == BrowseTab::Videos {
                        "video"
                    } else {
                        "image"
                    },
                );
        }
        if self.tab != BrowseTab::Models
            && let Some(tags) = &self.tag_ids
            && !tags.is_empty()
        {
            url.query_pairs_mut().append_pair(
                "tags",
                &tags
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        self.filters.append(&mut url, self.tab);
        url.query_pairs_mut().append_pair("sort", self.sort);
        if !self.query.trim().is_empty() {
            url.query_pairs_mut()
                .append_pair(self.field.parameter(), self.query.trim());
        }
        if let Some(c) = cursor {
            url.query_pairs_mut().append_pair("cursor", c);
        }
        url
    }
    pub(super) fn fetch(&self, cursor: Option<&str>) -> Result<SearchResponse, FetchError> {
        if self.tab != BrowseTab::Models
            && self.field == SearchType::User
            && !self
                .query
                .trim()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(FetchError::other(CREATOR_HINT));
        }
        let url = self.url(cursor);
        let data = fetch_items(&url)?;
        let results = if self.tab == BrowseTab::Models {
            model::parse_for_site(&data, self.site)
        } else {
            parse_media(&data, self.tab, self.ratings)
        };
        let next = next_cursor(&data["metadata"], &url).filter(|s| Some(s.as_str()) != cursor);
        Ok(SearchResponse { results, next })
    }
}

const CREATOR_HINT: &str = "Creator needs a username (letters, numbers and underscores). Choose ratings in Settings → AI Browser.";
fn invalid_request(data: &Value) -> &'static str {
    // Only expose known field names, not provider responses containing search text.
    let issues = data["error"]["message"]
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .unwrap_or(Value::Null);
    match issues[0]["path"][0].as_str() {
        Some("username") => CREATOR_HINT,
        Some("baseModels") => {
            "Use an exact base model such as SDXL 1.0. Choose ratings in Settings → AI Browser."
        }
        Some("browsingLevel" | "nsfw") => {
            "Civitai rejected the selected ratings. Check Settings → AI Browser."
        }
        _ => "Civitai rejected this request (HTTP 400). Check the search field and filters.",
    }
}
pub(crate) mod filters;
fn fetch_items(url: &Url) -> Result<Value, FetchError> {
    let data = fetch_json(url)?;
    if !data["items"].is_array() {
        return Err(FetchError::other("Missing catalogue items"));
    }
    Ok(data)
}
fn fetch_json(url: &Url) -> Result<Value, FetchError> {
    let response = client()
        .ok_or_else(|| FetchError::other("Could not create HTTP client"))?
        .get(url.clone())
        .header("Accept", "application/json")
        .send()
        .map_err(|e| FetchError::other(e.without_url().to_string()))?;
    let status = response.status();
    if status.as_u16() == 400 {
        let data = limited(response, 64 * 1024)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Value::Null);
        return Err(FetchError::other(invalid_request(&data)));
    }
    if status.as_u16() == 429 {
        return Err(FetchError {
            message: "Civitai rate limit reached".into(),
            retry_after: Some(parse_retry_after(response.headers()).unwrap_or(10)),
        });
    }
    if status.as_u16() == 451 {
        return Err(FetchError::other(
            "Civitai is unavailable in this region (HTTP 451).",
        ));
    }
    if !status.is_success() {
        return Err(FetchError::other(format!("Civitai returned HTTP {status}")));
    }
    let bytes = limited(response, 16 * 1024 * 1024)
        .ok_or_else(|| FetchError::other("Incomplete or oversized catalogue page"))?;
    let data: Value = serde_json::from_slice(&bytes)
        .map_err(|_| FetchError::other("Invalid Civitai response"))?;
    Ok(data)
}

pub(super) fn fetch_generation(
    site: Site,
    id: u64,
    ratings: Ratings,
) -> Result<Generation, FetchError> {
    let mut url = site.endpoint("images?limit=1&type=image&withMeta=true");
    url.query_pairs_mut()
        .append_pair("browsingLevel", &ratings.parameter());
    url.query_pairs_mut()
        .append_pair("imageId", &id.to_string());
    let data = fetch_items(&url)?;
    Ok(model::matching_generation(&data, id, ratings))
}

/// Image/video tags are not part of the public `/api/v1/images` response.
/// Civitai's image page obtains names from this internal tRPC procedure; keep
/// the dependency isolated here and treat any failure as simply no tags.
pub(super) fn fetch_image_tags(
    site: Site,
    id: u64,
    ratings: Ratings,
) -> Result<Vec<MediaTag>, FetchError> {
    let host = site.host();
    let mut url = site.endpoint("trpc/tag.getVotableTags");
    let input = serde_json::json!({"json": {"id": id, "type": "image"}}).to_string();
    url.query_pairs_mut().append_pair("input", &input);
    let response = client()
        .ok_or_else(|| FetchError::other("Could not create HTTP client"))?
        .get(url)
        .header("Accept", "application/json")
        .header("Origin", format!("https://{host}"))
        .header("Referer", format!("https://{host}/"))
        .header("x-trpc-source", "nextjs-react")
        .send()
        .map_err(|e| FetchError::other(e.without_url().to_string()))?;
    let status = response.status();
    if status.as_u16() == 429 {
        return Err(FetchError {
            message: "Civitai rate limit reached".into(),
            retry_after: Some(parse_retry_after(response.headers()).unwrap_or(10)),
        });
    }
    if !status.is_success() {
        return Err(FetchError::other(format!(
            "Civitai image tags unavailable (HTTP {status})"
        )));
    }
    let bytes = limited(response, 1024 * 1024)
        .ok_or_else(|| FetchError::other("Incomplete or oversized image tags response"))?;
    let data: Value = serde_json::from_slice(&bytes)
        .map_err(|_| FetchError::other("Invalid image tags response"))?;
    parse_image_tags(&data, ratings)
}

fn parse_image_tags(data: &Value, ratings: Ratings) -> Result<Vec<MediaTag>, FetchError> {
    let tags = data["result"]["data"]["json"]
        .as_array()
        .ok_or_else(|| FetchError::other("Missing image tags"))?;
    let mut seen = std::collections::HashSet::new();
    Ok(tags
        .iter()
        .filter_map(|tag| {
            let id = tag["id"].as_u64()?;
            let name = opt_str(tag, "name")?;
            if let Some(level) = tag["nsfwLevel"].as_u64()
                && level > 0
                && !ratings.contains(level as u8)
            {
                return None;
            }
            seen.insert(name.clone()).then_some(MediaTag { id, name })
        })
        .collect())
}

fn next_cursor(meta: &Value, request: &Url) -> Option<String> {
    match &meta["nextCursor"] {
        Value::String(s) if !s.is_empty() => return Some(s.clone()),
        Value::Number(n) => return Some(n.to_string()),
        _ => {}
    }
    let page = Url::parse(meta["nextPage"].as_str()?).ok()?;
    if page.origin() != request.origin() || page.path() != request.path() {
        return None;
    }
    page.query_pairs()
        .find(|(k, v)| k == "cursor" && !v.is_empty())
        .map(|(_, v)| v.into_owned())
}
fn opt_str(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn value_id(value: &Value) -> Option<String> {
    match &value["id"] {
        Value::Number(n) => Some(n.to_string()),
        _ => opt_str(value, "id"),
    }
}
fn strip_html(input: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in input.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn preview_url(url: &str) -> String {
    url.replace("original=true", "width=360")
}
fn allowed_preview(item: &Value) -> bool {
    !matches!(&item["nsfw"], Value::Bool(true))
        && item["browsingLevel"].as_u64().is_none_or(|v| v == 1)
        && item["nsfwLevel"]
            .as_str()
            .is_none_or(|v| matches!(v, "None" | "PG"))
        && item["nsfwLevel"].as_u64().is_none_or(|v| v <= 1)
}
fn parse_media(data: &Value, tab: BrowseTab, ratings: Ratings) -> Vec<AiResult> {
    let mut seen = std::collections::HashSet::new();
    data["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let video = tab == BrowseTab::Videos;
            let kind = if video { "video" } else { "image" };
            if item["type"].as_str().unwrap_or("image") != kind || !ratings.allows(item) {
                return None;
            }
            let id = value_id(item)?;
            let url = opt_str(item, "url")?;
            if !seen.insert(id.clone()) {
                return None;
            }
            let username = opt_str(item, "username").unwrap_or_default();
            let label = format!(
                "{}{}#{id}",
                if username.is_empty() {
                    String::new()
                } else {
                    format!("{username} · ")
                },
                if video { "▶ " } else { "" }
            );
            let thumb_url = if video {
                opt_str(item, "thumbnail")
                    .or_else(|| opt_str(&item["thumbnail"], "url"))
                    .unwrap_or_default()
            } else {
                preview_url(&url)
            };
            let prompt = opt_str(&item["meta"]["meta"], "prompt")
                .or_else(|| opt_str(&item["meta"], "prompt"));
            Some(AiResult {
                resource: if video {
                    Resource::Video
                } else {
                    Resource::Image(model::media_preview(item)?.into())
                },
                key: format!("{kind}:{id}"),
                id,
                label,
                image_url: url,
                thumb_url,
                username,
                model_name: opt_str(item, "baseModel"),
                tags: vec![],
                prompt,
            })
        })
        .collect()
}
fn preview_destination(raw: &str, redirect: bool) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    #[cfg(debug_assertions)]
    if let Some(base) = mock_base()
        && mock_media_matches(&url, &base)
    {
        return Some(url);
    }
    let trusted = if redirect {
        url.host_str() == Some("blobs-b2.civitai.com")
            && url.path().starts_with("/file/blobs-managed-public/")
    } else {
        matches!(
            url.host_str(),
            Some("image.civitai.com" | "civitai.com" | "image.civitai.red")
        )
    };
    (trusted
        && url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(super) fn fetch_thumbnail_bytes(raw: &str) -> Option<Vec<u8>> {
    let url = preview_destination(raw, false)?;
    let mut response = client()?.get(url).send().ok()?;
    // Civitai's image service redirects to its public object store. Keep the
    // shared client redirect-free; only this one checked hop is permitted.
    if response.status().is_redirection() {
        let target = preview_destination(response.headers().get("location")?.to_str().ok()?, true)?;
        response = client()?.get(target).send().ok()?;
    }
    if !response.status().is_success() {
        return None;
    }
    limited(response, 8 * 1024 * 1024)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg_attr(feature = "app-store", ignore = "checks the ordinary edition")]
    fn store_edition_has_no_catalogue_client() {
        assert!(crate::edition::as_store(client).is_none());
        assert!(client().is_some());
    }
    use reqwest::header::{HeaderMap, HeaderValue};
    use serde_json::json;
    fn header(raw: &'static str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("retry-after", HeaderValue::from_static(raw));
        h
    }
    #[test]
    fn preview_redirect_is_limited_to_the_public_object_store() {
        let public = "https://blobs-b2.civitai.com/file/blobs-managed-public/example.jpg";
        assert!(preview_destination(public, true).is_some());
        assert!(preview_destination(public, false).is_none());
        for bad in [
            "http://blobs-b2.civitai.com",
            "https://blobs-b2.civitai.com.invalid",
            "https://blobs-b2.civitai.com:8888",
            "https://user@blobs-b2.civitai.com",
            "https://civitai.com",
        ] {
            assert!(
                preview_destination(
                    &format!("{bad}/file/blobs-managed-public/example.jpg"),
                    true
                )
                .is_none()
            );
        }
        assert!(
            preview_destination(
                "https://blobs-b2.civitai.com/file/private/example.jpg",
                true
            )
            .is_none()
        );
    }
    #[test]
    fn parses_numeric_retry_after() {
        for (raw, n) in [("15", 15), ("0", 1), ("900", 300)] {
            assert_eq!(parse_retry_after(&header(raw)), Some(n));
        }
    }
    #[test]
    fn parses_http_date_retry_after() {
        assert_eq!(
            parse_retry_after(&header("Wed, 21 Oct 2099 07:28:00 GMT")),
            Some(300)
        );
    }
    #[test]
    fn missing_or_invalid_retry_after_is_none() {
        assert_eq!(parse_retry_after(&HeaderMap::new()), None);
        assert_eq!(parse_retry_after(&header("soon")), None);
    }
    #[test]
    fn paging_uses_the_endpoint_not_query_text() {
        let u = Url::parse("https://civitai.com/api/v1/models").unwrap();
        for url in [
            "https://example.org/api/v1/models?cursor=x",
            "http://civitai.com/api/v1/models?cursor=x",
            "https://civitai.com/api/v1/images?cursor=x",
        ] {
            assert!(next_cursor(&json!({"nextPage":url}), &u).is_none());
        }
        assert_eq!(
            next_cursor(
                &json!({"nextPage":"https://civitai.com/api/v1/models?nsfw=true&cursor=a%2Bb"}),
                &u
            )
            .as_deref(),
            Some("a+b")
        );
    }
    #[test]
    fn cursor_is_opaque_and_preferred_over_page_link() {
        let request = Url::parse("https://civitai.com/api/v1/images").unwrap();
        let meta = json!({"nextCursor":"feed:1|abc+", "nextPage":"https://civitai.com/api/v1/images?page=2"});
        assert_eq!(next_cursor(&meta, &request).as_deref(), Some("feed:1|abc+"));
        assert!(
            next_cursor(
                &json!({"nextPage":"https://civitai.com/api/v1/images?page=2"}),
                &request
            )
            .is_none()
        );
    }
    #[test]
    fn site_controls_api_paging_and_model_links() {
        assert_eq!(Site::default(), Site::Red);
        for site in [Site::Com, Site::Red] {
            let scope = Discovery {
                filters: Default::default(),
                ratings: Ratings::PG,
                site,
                tab: BrowseTab::Models,
                field: SearchType::Model,
                query: "test".into(),
                sort: "Newest",
                tag_ids: None,
            };
            assert_eq!(scope.url(Some("token")).host_str(), Some(site.host()));
            assert_eq!(
                model::parse_for_site(&json!({"items":[{"id":4}]}), site)[0].image_url,
                format!("https://{}/models/4", site.host())
            );
        }
    }
    #[test]
    fn opaque_cursor_keeps_scope() {
        for tab in [BrowseTab::Models, BrowseTab::Images, BrowseTab::Videos] {
            for &field in tab.fields() {
                let scope = Discovery {
                    filters: Default::default(),
                    ratings: Ratings::PG,
                    site: Site::default(),
                    tab,
                    field,
                    query: "A & B+".into(),
                    sort: tab.sorts()[0],
                    tag_ids: None,
                };
                let url = scope.url(Some("feed:+|&="));
                let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
                assert_eq!(params[field.parameter()], "A & B+");
                assert_eq!(params["cursor"], "feed:+|&=");
                assert_eq!(params["sort"], scope.sort);
                if tab == BrowseTab::Models {
                    assert_eq!(params["nsfw"], "false");
                } else {
                    assert_eq!(params["browsingLevel"], "1");
                }
            }
        }
    }
    #[test]
    fn image_tags_parse_names_and_filter_ratings() {
        let data = serde_json::json!({
            "result": {"data": {"json": [
                {"id": 531, "name": "standing", "nsfwLevel": 1},
                {"id": 2641, "name": "skull", "nsfwLevel": 1},
                {"id": 531, "name": "standing", "nsfwLevel": 1},
                {"id": 999, "name": "explicit", "nsfwLevel": 16},
                {"id": 1000, "name": "no-level"}
            ]}}
        });
        let pg = parse_image_tags(&data, Ratings::PG).unwrap();
        assert_eq!(
            pg,
            vec![
                MediaTag {
                    id: 531,
                    name: "standing".into()
                },
                MediaTag {
                    id: 2641,
                    name: "skull".into()
                },
                MediaTag {
                    id: 1000,
                    name: "no-level".into()
                },
            ]
        );
        let all = parse_image_tags(&data, Ratings::from(1 | 16)).unwrap();
        assert!(all.iter().any(|t| t.name == "explicit" && t.id == 999));
        assert!(parse_image_tags(&serde_json::json!({"result": {}}), Ratings::PG).is_err());
    }
    #[test]
    fn tag_viewer_scopes_media_by_numeric_tag_ids() {
        let scope = Discovery {
            filters: Default::default(),
            site: Site::Red,
            tab: BrowseTab::Images,
            field: SearchType::User,
            ratings: Ratings::PG,
            query: String::new(),
            sort: "Newest",
            tag_ids: Some(vec![531]),
        };
        let url = scope.url(None);
        assert!(url.query_pairs().any(|(k, v)| k == "tags" && v == "531"));
        assert_eq!(url.path(), "/api/v1/images");
        let videos = Discovery {
            tab: BrowseTab::Videos,
            ..scope.clone()
        }
        .url(None);
        assert!(
            videos
                .query_pairs()
                .any(|(k, v)| k == "type" && v == "video")
        );
    }
    #[test]
    fn ratings_apply_on_both_sites_and_each_page() {
        for site in [Site::Red, Site::Com] {
            for tab in [BrowseTab::Images, BrowseTab::Videos] {
                let scope = Discovery {
                    filters: Default::default(),
                    site,
                    tab,
                    field: SearchType::User,
                    ratings: Ratings::NSFW,
                    query: String::new(),
                    sort: "Newest",
                    tag_ids: None,
                };
                for cursor in [None, Some("opaque")] {
                    assert!(
                        scope
                            .url(cursor)
                            .query_pairs()
                            .any(|(k, v)| k == "browsingLevel" && v == "28")
                    );
                }
            }
        }
        let data = json!({"items":[{"id":1,"url":"a","type":"image","browsingLevel":4,"nsfw":true},{"id":2,"url":"b","browsingLevel":1}]});
        let results = parse_media(&data, BrowseTab::Images, Ratings::NSFW);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "1");
    }
    #[test]
    fn validation_messages_are_specific_without_echoing_input() {
        let data =
            json!({"error":{"message":r#"[{"path":["baseModels",0],"message":"private"}]"#}});
        assert!(invalid_request(&data).contains("SDXL"));
        assert!(!invalid_request(&data).contains("private"));
        assert!(invalid_request(&Value::Null).contains("400"));
    }
    #[test]
    fn media_filters_type_rating_and_duplicates() {
        let data = json!({"items":[{"type":"video","id":1,"url":"clip"},{"id":2,"url":"image"},{"id":2,"url":"duplicate"},{"id":3,"url":"hidden","browsingLevel":2},{"id":4,"url":"hidden","nsfw":true}]});
        assert_eq!(parse_media(&data, BrowseTab::Images, Ratings::PG).len(), 1);
        let videos = parse_media(&data, BrowseTab::Videos, Ratings::PG);
        assert_eq!(videos.len(), 1);
        assert!(videos[0].thumb_url.is_empty());
    }

    #[test]
    fn production_endpoints_keep_existing_routes() {
        assert_eq!(
            Site::Red.endpoint("models").as_str(),
            "https://civitai.red/api/v1/models"
        );
        assert_eq!(
            Site::Com.endpoint("trpc/tag.getVotableTags").as_str(),
            "https://civitai.com/api/trpc/tag.getVotableTags"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn mock_base_is_loopback_only() {
        assert!(parse_mock_base("http://127.0.0.1:8765").is_some());
        assert!(parse_mock_base("http://localhost:8765/").is_some());
        assert!(parse_mock_base("http://[::1]:8765").is_some());
        for raw in [
            "https://civitai.com",
            "http://192.168.1.2:8765",
            "http://127.0.0.1:8765/api",
            "http://user@127.0.0.1:8765",
            "http://127.0.0.1:8765/?x=1",
            "ftp://127.0.0.1:8765",
        ] {
            assert!(parse_mock_base(raw).is_none(), "accepted {raw}");
        }
        let base = parse_mock_base("http://127.0.0.1:8765").unwrap();
        assert!(mock_media_matches(
            &Url::parse("http://127.0.0.1:8765/media/person-1.png").unwrap(),
            &base
        ));
        for raw in [
            "https://127.0.0.1:8765/media/person-1.png",
            "http://192.168.1.2:8765/media/person-1.png",
            "http://user@127.0.0.1:8765/media/person-1.png",
            "http://127.0.0.1:8765/media/person-1.png?x=1",
            "http://127.0.0.1:8765/media/person-1.png#fragment",
            "http://127.0.0.1:8765/api/v1/models",
        ] {
            assert!(
                !mock_media_matches(&Url::parse(raw).unwrap(), &base),
                "accepted {raw}"
            );
        }
    }
}
