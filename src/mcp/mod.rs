//! Headless Model Context Protocol server for PrismVault.
//!
//! The GUI is never initialized in this mode. Standard input/output is used
//! exclusively for newline-delimited MCP JSON-RPC messages.

mod service;
mod tools;

use async_trait::async_trait;
use rust_mcp_sdk::{
    McpServer, StdioTransport, ToMcpServerHandler, TransportOptions,
    mcp_server::{McpServerOptions, ServerHandler, server_runtime},
    schema::{
        CallToolRequestParams, CallToolResult, ElicitFormSchema, ElicitRequestFormParams,
        ElicitResult, ElicitResultAction, ElicitResultContent, ElicitResultContentPrimitive,
        Implementation, InitializeResult, ListToolsResult, PaginatedRequestParams,
        PrimitiveSchemaDefinition, ProtocolVersion, RpcError, ServerCapabilities,
        ServerCapabilitiesTools, StringSchema, TextContent, schema_utils::CallToolError,
    },
};
use serde_json::{Value, json};
use service::Service;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tools::AssetVaultTools;
use zeroize::Zeroizing;

const USAGE: &str = "Usage: assetvault mcp-stdio [--root PATH]... [--allow-mutations]\n\
\n\
Starts a headless MCP 2025-11-25 stdio server. Roots may be directories or .pvlib files.\n\
Hidden items are always excluded. Mutations and vault unlocking are disabled unless\n\
--allow-mutations is explicitly supplied. Vault passwords are requested from the\n\
MCP client using elicitation, never accepted as tool arguments.\n";

struct Config {
    roots: Vec<PathBuf>,
    allow_mutations: bool,
    help: bool,
}

fn parse_args(args: &[String]) -> Result<Config, String> {
    let mut config = Config {
        roots: Vec::new(),
        allow_mutations: false,
        help: false,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--root" => {
                index += 1;
                let root = args
                    .get(index)
                    .ok_or_else(|| "--root requires a directory or .pvlib path.".to_string())?;
                config.roots.push(PathBuf::from(root));
            }
            "--allow-mutations" => config.allow_mutations = true,
            "--help" | "-h" => config.help = true,
            argument => return Err(format!("Unknown MCP argument: {argument}\n{USAGE}")),
        }
        index += 1;
    }
    Ok(config)
}

#[cfg(windows)]
fn attach_parent_console_if_unredirected() {
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
            STD_OUTPUT_HANDLE,
        },
    };

    // SAFETY: These calls only query this process's standard handles or try
    // to attach to its parent's existing console. Never allocate a console,
    // and never replace any handles supplied by a client or shell redirection.
    unsafe {
        if [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
            .into_iter()
            .all(|stream| {
                let handle = GetStdHandle(stream);
                handle.is_null() || handle == INVALID_HANDLE_VALUE
            })
        {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

pub(crate) fn run_stdio(args: Vec<String>) -> Result<(), String> {
    #[cfg(windows)]
    attach_parent_console_if_unredirected();
    let config = parse_args(&args)?;
    if config.help {
        print!("{USAGE}");
        return Ok(());
    }
    let service = Service::new(config.roots, config.allow_mutations)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Could not start the MCP runtime: {error}"))?;
    runtime.block_on(async move {
        let server_details = InitializeResult {
            server_info: Implementation {
                name: "assetvault".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                title: Some("PrismVault MCP".into()),
                description: Some(
                    "Local, allowlisted access to PrismVault folders and encrypted vaults.".into(),
                ),
                icons: vec![],
                website_url: None,
            },
            capabilities: ServerCapabilities {
                tools: Some(ServerCapabilitiesTools { list_changed: None }),
                ..Default::default()
            },
            protocol_version: ProtocolVersion::V2025_11_25.into(),
            instructions: Some(format!(
                "Only explicitly allowlisted roots are accessible. Hidden items are excluded. Mutations enabled: {}. Vault unlocking requires client elicitation and holds the vault writer lease until lock_vault or process exit. Do not log passwords or private metadata.",
                config.allow_mutations
            )),
            meta: None,
        };
        let transport = StdioTransport::new(TransportOptions::default())
            .map_err(|error| format!("Could not open MCP stdio: {error}"))?;
        let handler = AssetVaultHandler {
            service: Arc::new(service),
        }
        .to_mcp_server_handler();
        let server = server_runtime::create_server(McpServerOptions {
            server_details,
            transport,
            handler,
            task_store: None,
            client_task_store: None,
            message_observer: None,
        });
        server.start().await.map_err(|error| error.to_string())
    })
}

struct AssetVaultHandler {
    service: Arc<Service>,
}

#[async_trait]
impl ServerHandler for AssetVaultHandler {
    async fn handle_list_tools_request(
        &self,
        _request: Option<PaginatedRequestParams>,
        _runtime: Arc<dyn McpServer>,
    ) -> Result<ListToolsResult, RpcError> {
        Ok(ListToolsResult {
            tools: AssetVaultTools::tools(),
            meta: None,
            next_cursor: None,
        })
    }

    async fn handle_call_tool_request(
        &self,
        params: CallToolRequestParams,
        runtime: Arc<dyn McpServer>,
    ) -> Result<CallToolResult, CallToolError> {
        let tool = AssetVaultTools::try_from(params).map_err(CallToolError::new)?;
        match tool {
            AssetVaultTools::ListSourcesTool(_) => {
                let service = self.service.clone();
                run_tool(move || service.list_sources()).await
            }
            AssetVaultTools::SearchAssetsTool(tool) => {
                let service = self.service.clone();
                run_tool(move || {
                    service.search_assets(
                        &tool.source_id,
                        tool.query,
                        tool.favorites_only.unwrap_or(false),
                        tool.limit.unwrap_or(50) as usize,
                    )
                })
                .await
            }
            AssetVaultTools::GetAssetMetadataTool(tool) => {
                let service = self.service.clone();
                run_tool(move || service.get_asset_metadata(&tool.source_id, &tool.asset_id)).await
            }
            AssetVaultTools::ListPeopleTool(tool) => {
                let service = self.service.clone();
                run_tool(move || service.list_people(&tool.source_id)).await
            }
            AssetVaultTools::SetFavoriteTool(tool) => {
                let service = self.service.clone();
                run_tool(move || {
                    service.set_favorite(&tool.source_id, &tool.asset_id, tool.favorite)
                })
                .await
            }
            AssetVaultTools::SetKeywordsTool(tool) => {
                let service = self.service.clone();
                run_tool(move || {
                    service.set_keywords(&tool.source_id, &tool.asset_id, &tool.keywords)
                })
                .await
            }
            AssetVaultTools::UnlockVaultTool(tool) => {
                if let Err(error) = self.service.validate_unlock(&tool.source_id) {
                    return error_result(error);
                }
                if !self.service.mutations_enabled() {
                    return error_result(
                        "Mutations are disabled. Restart with --allow-mutations to enable them."
                            .into(),
                    );
                }
                let response = match runtime
                    .request_elicitation(password_elicitation().into())
                    .await
                {
                    Ok(response) => response,
                    Err(_) => {
                        return error_result(
                            "The client could not complete secure vault password elicitation."
                                .into(),
                        );
                    }
                };
                let password = match elicited_password(response) {
                    Ok(password) => Zeroizing::new(password),
                    Err(error) => return error_result(error),
                };
                let service = self.service.clone();
                run_tool(move || service.unlock_vault(&tool.source_id, password.as_str())).await
            }
            AssetVaultTools::LockVaultTool(tool) => {
                let service = self.service.clone();
                run_tool(move || service.lock_vault(&tool.source_id)).await
            }
        }
    }
}

async fn run_tool(
    operation: impl FnOnce() -> Result<Value, String> + Send + 'static,
) -> Result<CallToolResult, CallToolError> {
    match tokio::task::spawn_blocking(operation).await {
        Ok(Ok(value)) => json_result(value),
        Ok(Err(error)) => error_result(error),
        Err(error) => Err(CallToolError::from_message(format!(
            "The PrismVault MCP worker failed: {error}"
        ))),
    }
}

fn json_result(value: Value) -> Result<CallToolResult, CallToolError> {
    let text = serde_json::to_string(&value)
        .map_err(|error| CallToolError::from_message(error.to_string()))?;
    let mut result = CallToolResult::text_content(vec![TextContent::from(text)]);
    result.structured_content = value.as_object().cloned();
    Ok(result)
}

fn error_result(message: String) -> Result<CallToolResult, CallToolError> {
    let mut result = json_result(json!({"error": message}))?;
    result.is_error = Some(true);
    Ok(result)
}

fn password_elicitation() -> ElicitRequestFormParams {
    let mut properties = BTreeMap::new();
    properties.insert(
        "password".to_string(),
        PrimitiveSchemaDefinition::StringSchema(StringSchema::new(
            None,
            Some("Sensitive vault password. Mask this input and never log it.".into()),
            None,
            Some(1024),
            Some(1),
            Some("Vault password".into()),
        )),
    );
    ElicitRequestFormParams::new(
        "Enter the vault password. This value is sensitive and must not be logged.".into(),
        ElicitFormSchema::new(properties, vec!["password".into()], None),
        None,
        None,
    )
}

fn elicited_password(response: ElicitResult) -> Result<String, String> {
    if response.action != ElicitResultAction::Accept {
        return Err("Vault unlock was cancelled.".into());
    }
    let content = response
        .content
        .ok_or_else(|| "The client did not return vault credentials.".to_string())?;
    match content.get("password") {
        Some(ElicitResultContent::Primitive(ElicitResultContentPrimitive::String(password)))
            if !password.is_empty() =>
        {
            Ok(password.clone())
        }
        _ => Err("The client did not return a valid vault password.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_require_explicit_roots_and_mutation_opt_in() {
        let config = parse_args(&[]).unwrap();
        assert!(config.roots.is_empty());
        assert!(!config.allow_mutations);
        let config = parse_args(&[
            "--root".into(),
            "/tmp/photos".into(),
            "--allow-mutations".into(),
        ])
        .unwrap();
        assert_eq!(config.roots, vec![PathBuf::from("/tmp/photos")]);
        assert!(config.allow_mutations);
        assert!(parse_args(&["--root".into()]).is_err());
        assert!(parse_args(&["--unknown".into()]).is_err());
    }
}
