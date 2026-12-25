//! Typed MCP tool inputs and protocol annotations.

#![allow(
    clippy::enum_variant_names,
    reason = "tool_box generates one variant per typed MCP tool"
)]

use rust_mcp_sdk::{macros, tool_box};

#[macros::mcp_tool(
    name = "list_sources",
    description = "List explicitly allowlisted AssetVault folder and vault roots. Hidden items are never included.",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct ListSourcesTool {}

#[macros::mcp_tool(
    name = "search_assets",
    description = "Search names, relative paths, captions, and keywords in one allowlisted source. Hidden items are excluded.",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct SearchAssetsTool {
    /// Opaque source ID returned by list_sources.
    pub(crate) source_id: String,
    /// Optional case-insensitive substring. Empty matches every visible asset.
    pub(crate) query: Option<String>,
    /// Return only favorites when true.
    pub(crate) favorites_only: Option<bool>,
    /// Maximum results, from 1 to 100. Defaults to 50.
    pub(crate) limit: Option<u32>,
}

#[macros::mcp_tool(
    name = "get_asset_metadata",
    description = "Get basic asset fields, caption/keywords, favorite state, and available EXIF metadata. Vault items must be unlocked first.",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct GetAssetMetadataTool {
    /// Opaque source ID returned by list_sources.
    pub(crate) source_id: String,
    /// Opaque asset ID returned by search_assets.
    pub(crate) asset_id: String,
}

#[macros::mcp_tool(
    name = "list_people",
    description = "List people with faces in visible items in the selected source. Hidden items are excluded.",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct ListPeopleTool {
    /// Opaque source ID returned by list_sources.
    pub(crate) source_id: String,
}

#[macros::mcp_tool(
    name = "set_favorite",
    description = "Set or clear one visible asset's favorite state. Requires --allow-mutations; vault items must be unlocked first.",
    read_only_hint = false,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct SetFavoriteTool {
    /// Opaque source ID returned by list_sources.
    pub(crate) source_id: String,
    /// Opaque asset ID returned by search_assets.
    pub(crate) asset_id: String,
    /// True to favorite, false to unfavorite.
    pub(crate) favorite: bool,
}

#[macros::mcp_tool(
    name = "set_keywords",
    description = "Replace an asset's user keywords while preserving its caption and internal vault concepts. Requires --allow-mutations.",
    read_only_hint = false,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct SetKeywordsTool {
    /// Opaque source ID returned by list_sources.
    pub(crate) source_id: String,
    /// Opaque asset ID returned by search_assets.
    pub(crate) asset_id: String,
    /// Complete replacement keyword set. At most 32 unique keywords, 64 UTF-8 bytes each.
    pub(crate) keywords: Vec<String>,
}

#[macros::mcp_tool(
    name = "unlock_vault",
    description = "Unlock a vault for this MCP process using a password requested from the client by secure MCP elicitation. Requires --allow-mutations.",
    read_only_hint = false,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct UnlockVaultTool {
    /// Opaque vault source ID returned by list_sources.
    pub(crate) source_id: String,
}

#[macros::mcp_tool(
    name = "lock_vault",
    description = "Lock a vault in this MCP process, clear its in-memory session, and release the vault writer lease.",
    read_only_hint = false,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[derive(Debug, ::serde::Deserialize, ::serde::Serialize, macros::JsonSchema)]
pub(crate) struct LockVaultTool {
    /// Opaque vault source ID returned by list_sources.
    pub(crate) source_id: String,
}

tool_box!(
    AssetVaultTools,
    [
        ListSourcesTool,
        SearchAssetsTool,
        GetAssetMetadataTool,
        ListPeopleTool,
        SetFavoriteTool,
        SetKeywordsTool,
        UnlockVaultTool,
        LockVaultTool,
    ]
);
