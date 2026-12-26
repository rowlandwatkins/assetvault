#!/usr/bin/env node
/** Real Pi MCP client acceptance against synthetic AssetVault roots.
 *
 * The Python wrapper supplies an isolated Pi configuration and module paths.
 * This file deliberately uses Pi's client, not AssetVault's Rust MCP SDK.
 * Passwords are used only by the elicitation handler and are redacted from evidence.
 */

import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const work = process.env.ASSETVAULT_PI_WORK;
const configPath = process.env.ASSETVAULT_PI_CONFIG;
const mode = process.env.ASSETVAULT_PI_MODE;
const mutations = process.env.ASSETVAULT_PI_MUTATIONS === "1";
if (!work || !configPath || !["extension", "low-level"].includes(mode)) {
	throw new Error("ASSETVAULT_PI_WORK, ASSETVAULT_PI_CONFIG, and a valid ASSETVAULT_PI_MODE are required");
}

const codingAgentModule = process.env.PI_CODING_AGENT_MODULE;
const runnerModule = process.env.PI_CODING_AGENT_RUNNER;
const piMcpModule = process.env.PI_MCP_MODULE;
if (!codingAgentModule || !runnerModule || !piMcpModule) {
	throw new Error("Pi module paths are required");
}

const {
	createAgentSession,
	createMcpExtension,
	DefaultResourceLoader,
	SessionManager,
	SettingsManager,
} = await import(pathToFileURL(codingAgentModule).href);
const { emitSessionShutdownEvent } = await import(pathToFileURL(runnerModule).href);
const { McpClient, StdioTransport } = await import(pathToFileURL(piMcpModule).href);
const config = JSON.parse(await readFile(configPath, "utf8")).mcpServers.assetvault;
const expectedTools = [
	"list_sources",
	"search_assets",
	"get_asset_metadata",
	"list_people",
	"set_favorite",
	"set_keywords",
	"unlock_vault",
	"lock_vault",
];
const readOnly = new Set(["list_sources", "search_assets", "get_asset_metadata", "list_people"]);
const VAULT_PASSWORD = "guide";
const WRONG_PASSWORD = "wrong-7f3a9c2e";
const checks = [];
const operations = [];
const clientErrors = [];
const expectedClientErrors = [];
let assertions = 0;

function containsPassword(value) {
	return value.includes(VAULT_PASSWORD) || value.includes(WRONG_PASSWORD);
}

function redact(value) {
	if (typeof value === "string") {
		return value.split(VAULT_PASSWORD).join("<redacted>").split(WRONG_PASSWORD).join("<redacted>");
	}
	if (Array.isArray(value)) return value.map(redact);
	if (value && typeof value === "object") {
		return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, redact(item)]));
	}
	return value;
}

function check(condition, message) {
	assertions += 1;
	if (!condition) throw new Error(`Assertion failed: ${message}`);
	checks.push(message);
}

function validateCall(result, label) {
	check(result && typeof result === "object", `${label}: tool result is an object`);
	check(Array.isArray(result.content), `${label}: content is preserved`);
	check(result.structuredContent && typeof result.structuredContent === "object", `${label}: structured content is preserved`);
	const text = result.content.filter((item) => item.type === "text").map((item) => item.text).join("\n");
	let parsed;
	try {
		parsed = JSON.parse(text);
	} catch {
		throw new Error(`${label}: text result is not JSON`);
	}
	check(JSON.stringify(parsed) === JSON.stringify(result.structuredContent), `${label}: text and structured JSON agree`);
	operations.push({ tool: label, isError: result.isError === true });
	return result;
}

function ok(result, label) {
	validateCall(result, label);
	check(result.isError !== true, `${label}: succeeds`);
	return result.structuredContent;
}

function error(result, label, contains) {
	validateCall(result, label);
	check(result.isError === true, `${label}: reports an error`);
	const message = result.structuredContent.error;
	check(typeof message === "string" && message.length > 0, `${label}: error is readable`);
	if (contains) check(message.toLowerCase().includes(contains.toLowerCase()), `${label}: error mentions ${contains}`);
	return message;
}

function source(sources, kind) {
	return sources.sources.find((item) => item.kind === kind);
}

function asset(items, name) {
	return items.items.find((item) => item.name === name);
}

function checkSources(sources, label) {
	check(sources.mutations_enabled === mutations, `${label}: mutation opt-in is accurate`);
	check(sources.hidden_items_included === false, `${label}: hidden inclusion is false`);
	check(sources.sources.length === 2, `${label}: both synthetic roots are listed`);
	check(sources.sources.every((item) => !("root" in item)), `${label}: root fields are omitted`);
	check(!JSON.stringify(sources).includes(work), `${label}: no absolute work path is disclosed`);
	check(sources.sources.every((item) => /^[a-z]+-[a-f0-9]{32}$/.test(item.id)), `${label}: source IDs are opaque`);
}

async function runExtension() {
	const settingsManager = SettingsManager.inMemory({}, { projectTrusted: false });
	const resourceLoader = new DefaultResourceLoader({
		cwd: work,
		agentDir: join(work, "agent"),
		settingsManager,
		extensionFactories: [createMcpExtension({ logPath: join(work, "agent", "mcp-sdk.log") })],
		noSkills: true,
		noPromptTemplates: true,
		noThemes: true,
		noContextFiles: true,
	});
	await resourceLoader.reload();
	check(resourceLoader.getExtensions().errors.length === 0, "extension: Pi loads the MCP extension without diagnostics");
	const { session } = await createAgentSession({
		resourceLoader,
		settingsManager,
		sessionManager: SessionManager.inMemory(work),
	});
	try {
		await session.bindExtensions({
			onError: (error) => clientErrors.push(String(error)),
		});
		const deadline = Date.now() + 15000;
		while (!session.getToolDefinition("mcp__assetvault__list_sources") && Date.now() < deadline) {
			await new Promise((resolve) => setTimeout(resolve, 50));
		}
		const infos = session.getAllTools().filter((tool) => tool.name.startsWith("mcp__assetvault__"));
		check(infos.length === 8, "extension: all eight tools are registered");
		check(infos.map((tool) => tool.name.slice("mcp__assetvault__".length)).sort().join(",") === [...expectedTools].sort().join(","), "extension: exact tool names are registered");
		for (const info of infos) {
			const name = info.name.slice("mcp__assetvault__".length);
			check(info.annotations?.readOnlyHint === readOnly.has(name), `extension: ${name} read-only annotation survives`);
			check(info.annotations?.openWorldHint === false, `extension: ${name} open-world annotation survives`);
		}

		async function call(name, args) {
			const definition = session.getToolDefinition(`mcp__assetvault__${name}`);
			check(Boolean(definition), `extension: ${name} has a callable definition`);
			const converted = await definition.execute(crypto.randomUUID(), args, undefined, undefined, {});
			return converted.structuredContent ?? { content: converted.content, isError: converted.isError };
		}

		const sources = ok(await call("list_sources", {}), "extension list_sources");
		checkSources(sources, "extension");
		const folder = source(sources, "folder");
		const vault = source(sources, "vault");
		check(vault.status === "locked", "extension: vault starts locked");
		const all = ok(await call("search_assets", { source_id: folder.id, limit: 100 }), "extension search_assets");
		check(all.total === 2 && all.count === 2, "extension: two visible folder items");
		check(all.items.every((item) => ![".hidden.jpg", "link.jpg"].includes(item.name)), "extension: dotfiles and symlinks are excluded");
		const limited = ok(await call("search_assets", { source_id: folder.id, limit: 1 }), "extension search limit");
		check(limited.total === 2 && limited.count === 1 && limited.truncated === true, "extension: search limit preserves total and truncation");
		const ada = asset(all, "ada.jpg");
		const metadata = ok(await call("get_asset_metadata", { source_id: folder.id, asset_id: ada.id }), "extension get_asset_metadata");
		check(metadata.metadata.camera === "Sample Camera X1", "extension: real EXIF camera survives Pi conversion");
		check(metadata.asset.caption === "Keep this caption", "extension: folder caption survives Pi conversion");
		const people = ok(await call("list_people", { source_id: folder.id }), "extension list_people");
		check(people.people.length === 0, "extension: empty folder People index is truthful");
		const [concurrentSources, concurrentSearch] = await Promise.all([
			call("list_sources", {}),
			call("search_assets", { source_id: folder.id, limit: 1 }),
		]);
		checkSources(ok(concurrentSources, "extension concurrent list_sources"), "extension concurrent");
		check(ok(concurrentSearch, "extension concurrent search_assets").count === 1, "extension: concurrent calls complete");

		if (mutations) {
			ok(await call("set_favorite", { source_id: folder.id, asset_id: ada.id, favorite: true }), "extension set_favorite on");
			check(ok(await call("search_assets", { source_id: folder.id, favorites_only: true }), "extension favorites on").total === 1, "extension: favorite persists in search");
			ok(await call("set_favorite", { source_id: folder.id, asset_id: ada.id, favorite: false }), "extension set_favorite off");
			check(ok(await call("search_assets", { source_id: folder.id, favorites_only: true }), "extension favorites off").total === 0, "extension: unfavorite persists");
			ok(await call("set_keywords", { source_id: folder.id, asset_id: ada.id, keywords: ["pi", "client"] }), "extension set_keywords");
			const changed = ok(await call("get_asset_metadata", { source_id: folder.id, asset_id: ada.id }), "extension changed metadata");
			check(JSON.stringify(changed.asset.keywords) === JSON.stringify(["client", "pi"]), "extension: keywords persist in sorted order");
			check(changed.asset.caption === "Keep this caption", "extension: keyword edit preserves caption");
			check(ok(await call("search_assets", { source_id: folder.id, query: "PI" }), "extension keyword search").total === 1, "extension: keyword search is case-insensitive");
			error(await call("set_keywords", { source_id: folder.id, asset_id: ada.id, keywords: ["assetvault:hidden"] }), "extension reserved keyword", "reserved");
			const unlockError = error(await call("unlock_vault", { source_id: vault.id }), "extension unlock without elicitation UI", "secure vault password elicitation");
			check(!containsPassword(unlockError), "extension: elicitation failure redacts passwords");
			check(source(ok(await call("list_sources", {}), "extension locked sources"), "vault").status === "locked", "extension: unsupported elicitation leaves vault locked");
			check(ok(await call("lock_vault", { source_id: vault.id }), "extension lock_vault").status === "locked", "extension: lock remains available");
			check(ok(await call("lock_vault", { source_id: vault.id }), "extension lock_vault idempotent").status === "locked", "extension: lock is idempotent");
			ok(await call("set_keywords", { source_id: folder.id, asset_id: ada.id, keywords: [] }), "extension clear keywords");
		} else {
			error(await call("set_favorite", { source_id: folder.id, asset_id: ada.id, favorite: true }), "extension read-only favorite", "mutation");
			error(await call("set_keywords", { source_id: folder.id, asset_id: ada.id, keywords: ["tag"] }), "extension read-only keywords", "mutation");
			error(await call("unlock_vault", { source_id: vault.id }), "extension read-only unlock", "mutation");
			error(await call("search_assets", { source_id: vault.id }), "extension locked vault search", "locked");
			check(ok(await call("lock_vault", { source_id: vault.id }), "extension read-only lock").status === "locked", "extension: lock is allowed in read-only mode");
		}
		check(clientErrors.length === 0, "extension: no unexpected Pi client errors");
	} finally {
		await emitSessionShutdownEvent(session._extensionRunner, { type: "session_shutdown", reason: "quit" });
		session.dispose();
	}
}

async function runLowLevel() {
	let active;
	async function open(action = "accept", password = VAULT_PASSWORD) {
		const state = { action, password, elicitations: [] };
		const transport = new StdioTransport({
			command: config.command,
			args: config.args,
			cwd: config.cwd ?? work,
			env: config.env ?? {},
			inheritEnv: true,
			stderr: "pipe",
		});
		const client = new McpClient({
			name: "assetvault-pi-low-level-acceptance",
			version: "1.0",
			protocolVersion: "2025-11-25",
			capabilities: { elicitation: { form: {} } },
			requestTimeoutMs: 15000,
			connectTimeoutMs: 15000,
		});
		client.onError((error) => clientErrors.push(String(error)));
		client.setRequestHandler("elicitation/create", async (params, { signal }) => {
			const schema = params.requestedSchema;
			check(schema.type === "object", "low-level: elicitation uses a form object");
			check(schema.properties.password.type === "string", "low-level: password is a string field");
			check(schema.required.includes("password"), "low-level: password is required");
			check("description" in schema.properties.password, "low-level: sensitive-field description is present");
			state.elicitations.push(redact(params));
			if (state.action === "hold") {
				await new Promise((resolve, reject) => {
					if (signal.aborted) reject(new Error("elicitation aborted"));
					else signal.addEventListener("abort", () => reject(new Error("elicitation aborted")), { once: true });
				});
			}
			if (state.action === "cancel") return { action: "cancel" };
			return { action: "accept", content: { password: state.password } };
		});
		active = { client, transport, state };
		const initialized = await client.connect(transport);
		check(initialized.protocolVersion === "2025-11-25", "low-level: MCP 2025-11-25 negotiated");
		check(initialized.serverInfo.name === "assetvault", "low-level: AssetVault server identified");
		const tools = await client.listTools();
		check(tools.map((tool) => tool.name).sort().join(",") === [...expectedTools].sort().join(","), "low-level: exact eight tools listed");
		for (const tool of tools) {
			check(tool.annotations.readOnlyHint === readOnly.has(tool.name), `low-level: ${tool.name} read-only annotation`);
			check(tool.annotations.openWorldHint === false, `low-level: ${tool.name} is local-only`);
		}
		return active;
	}
	async function close(current, label) {
		await current.client.close();
		check(current.client.connectionState === "closed", `${label}: client closes cleanly`);
		check(!containsPassword(current.transport.stderr), `${label}: stderr redacts passwords`);
		if (active === current) active = undefined;
	}
	async function call(current, name, args) {
		return current.client.callTool(name, args, { timeoutMs: 15000 });
	}

	let current = await open("accept", WRONG_PASSWORD);
	try {
		let sources = ok(await call(current, "list_sources", {}), "low-level list_sources");
		checkSources(sources, "low-level");
		const folder = source(sources, "folder");
		const vault = source(sources, "vault");
		error(await call(current, "unlock_vault", { source_id: vault.id }), "low-level wrong password", "password");
		check(current.state.elicitations.length === 1, "low-level: wrong password uses elicitation");
		check(source(ok(await call(current, "list_sources", {}), "low-level wrong-password sources"), "vault").status === "locked", "low-level: wrong password leaves vault locked");
		current.state.action = "cancel";
		error(await call(current, "unlock_vault", { source_id: vault.id }), "low-level cancelled elicitation", "cancel");
		check(current.state.elicitations.length === 2, "low-level: cancellation uses elicitation");
		current.state.action = "accept";
		current.state.password = VAULT_PASSWORD;
		check(ok(await call(current, "unlock_vault", { source_id: vault.id }), "low-level unlock").status === "unlocked", "low-level: correct elicited password unlocks");
		check(current.state.elicitations.length === 3, "low-level: successful unlock uses elicitation");
		const items = ok(await call(current, "search_assets", { source_id: vault.id }), "low-level vault search");
		check(items.total === 1 && items.items[0].name === "ada.jpg", "low-level: hidden vault item is excluded");
		const vaultAda = items.items[0];
		let metadata = ok(await call(current, "get_asset_metadata", { source_id: vault.id, asset_id: vaultAda.id }), "low-level vault metadata");
		check(metadata.metadata.camera === "Sample Camera X1" && metadata.asset.caption === "Existing", "low-level: decrypted EXIF and caption returned");
		const people = ok(await call(current, "list_people", { source_id: vault.id }), "low-level vault people");
		check(people.people[0].name === "Ada" && people.people[0].face_count === 1, "low-level: encrypted People index excludes hidden faces");
		ok(await call(current, "set_favorite", { source_id: vault.id, asset_id: vaultAda.id, favorite: true }), "low-level vault favorite");
		ok(await call(current, "set_keywords", { source_id: vault.id, asset_id: vaultAda.id, keywords: ["vault", "pi"] }), "low-level vault keywords");
		metadata = ok(await call(current, "get_asset_metadata", { source_id: vault.id, asset_id: vaultAda.id }), "low-level changed vault metadata");
		check(metadata.asset.favorite === true, "low-level: vault favorite updated");
		check(JSON.stringify(metadata.asset.keywords) === JSON.stringify(["pi", "vault"]), "low-level: vault keywords updated");
		check(metadata.asset.caption === "Existing", "low-level: vault caption preserved");
		check(ok(await call(current, "lock_vault", { source_id: vault.id }), "low-level lock").status === "locked", "low-level: lock clears session");
		error(await call(current, "search_assets", { source_id: vault.id }), "low-level locked search", "locked");
		ok(await call(current, "unlock_vault", { source_id: vault.id }), "low-level reopen");
		metadata = ok(await call(current, "get_asset_metadata", { source_id: vault.id, asset_id: vaultAda.id }), "low-level reopened metadata");
		check(metadata.asset.favorite === true && JSON.stringify(metadata.asset.keywords) === JSON.stringify(["pi", "vault"]) && metadata.asset.caption === "Existing", "low-level: mutations survive lock and reopen");
		ok(await call(current, "lock_vault", { source_id: vault.id }), "low-level final lock");
		const [concurrentSources, concurrentSearch] = await Promise.all([
			call(current, "list_sources", {}),
			call(current, "search_assets", { source_id: folder.id, limit: 1 }),
		]);
		checkSources(ok(concurrentSources, "low-level concurrent sources"), "low-level concurrent");
		check(ok(concurrentSearch, "low-level concurrent search").count === 1, "low-level: concurrent calls complete");
		await clientPing(current);
		check(clientErrors.length === 0, "low-level: no unexpected client errors before disconnect tests");
	} finally {
		if (active === current) await close(current, "low-level main");
	}

	// Closing a process while unlocked must release the normal writer lease.
	current = await open();
	const reopenedSources = ok(await call(current, "list_sources", {}), "low-level process-reopen sources");
	const reopenedVault = source(reopenedSources, "vault");
	check(reopenedVault.status === "locked", "low-level: new process starts locked");
	ok(await call(current, "unlock_vault", { source_id: reopenedVault.id }), "low-level process-reopen unlock");
	await close(current, "low-level unlocked process exit");

	current = await open();
	const afterExitSources = ok(await call(current, "list_sources", {}), "low-level after-exit sources");
	const afterExitVault = source(afterExitSources, "vault");
	ok(await call(current, "unlock_vault", { source_id: afterExitVault.id }), "low-level after-exit unlock");
	check(true, "low-level: process exit releases the writer lease");
	ok(await call(current, "lock_vault", { source_id: afterExitVault.id }), "low-level after-exit lock");
	await close(current, "low-level after exit");

	// Disconnect while the server is waiting for a password. No lease may survive.
	const disconnectErrorStart = clientErrors.length;
	current = await open("hold");
	const heldSources = ok(await call(current, "list_sources", {}), "low-level held sources");
	const heldVault = source(heldSources, "vault");
	const pending = call(current, "unlock_vault", { source_id: heldVault.id });
	const deadline = Date.now() + 5000;
	while (current.state.elicitations.length === 0 && Date.now() < deadline) {
		await new Promise((resolve) => setTimeout(resolve, 20));
	}
	check(current.state.elicitations.length === 1, "low-level: disconnect test reaches elicitation");
	const disconnected = pending.then(() => null, (error) => error);
	await current.client.close();
	const disconnectResult = await disconnected;
	check(disconnectResult instanceof Error, "low-level: disconnect rejects the pending unlock");
	check(!containsPassword(current.transport.stderr), "low-level: disconnect stderr redacts passwords");
	const disconnectErrors = clientErrors.splice(disconnectErrorStart);
	check(disconnectErrors.length > 0 && disconnectErrors.every((error) => error.includes("MCP connection closed")), "low-level: only the expected connection closure is reported");
	expectedClientErrors.push(...disconnectErrors);
	active = undefined;

	current = await open();
	const finalSources = ok(await call(current, "list_sources", {}), "low-level final sources");
	const finalVault = source(finalSources, "vault");
	ok(await call(current, "unlock_vault", { source_id: finalVault.id }), "low-level final unlock");
	check(true, "low-level: disconnect during elicitation leaves no writer lease");
	ok(await call(current, "lock_vault", { source_id: finalVault.id }), "low-level final lock");
	await close(current, "low-level final");
	check(clientErrors.length === 0, "low-level: no unexpected client errors after disconnect cleanup");
	return { elicitations: "wrong password, cancellation, success, reopen, process exit, and disconnect covered" };
}

async function clientPing(current) {
	await current.client.ping({ timeoutMs: 15000 });
	check(true, "low-level: ping succeeds");
}

let result;
try {
	if (mode === "extension") {
		await runExtension();
		result = { mode, mutations };
	} else {
		check(mutations, "low-level: wrapper enables mutations for vault acceptance");
		result = { mode, mutations, ...(await runLowLevel()) };
	}
	console.log(JSON.stringify({ ok: true, ...result, assertions, checks, operations, clientErrors: redact(clientErrors), expectedClientErrors: redact(expectedClientErrors) }));
} catch (error) {
	console.error(JSON.stringify({ ok: false, ...redact(result ?? { mode, mutations }), assertions, checks, operations, clientErrors: redact(clientErrors), expectedClientErrors: redact(expectedClientErrors), error: redact(String(error?.stack ?? error)) }));
	if (active) {
		try {
			await active.client.close();
		} catch {}
	}
	process.exitCode = 1;
}
