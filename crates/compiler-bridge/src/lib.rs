//! Versioned JSON boundary for compiler adapters.
//!
//! This crate owns wire translation only. The compiler pipeline remains the
//! semantic authority, while WASM, service, and CLI hosts can reuse this same
//! request/response mapping.

use krunt_compiler_pipeline::{CompilationError, CompilationTarget, CompilerPipeline};
use krunt_diagnostics::{
	CompilerStage, Diagnostic, DiagnosticCode, Diagnostics, GraphElementId, Severity,
};
use krunt_framework_backend::{GeneratedSourceRegion, SourceElementKind, SourceElementReference};
use krunt_graph_model::{DocumentError, GraphDocument, GraphId, GraphMigration};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::error::Error;
use std::fmt;

pub const PROTOCOL_VERSION: u32 = 1;

#[allow(non_camel_case_types)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BridgeError {
	INVALID_JSON(String),
	INVALID_REQUEST(String),
	UNSUPPORTED_PROTOCOL(u32),
	SERIALIZATION(String),
}

impl fmt::Display for BridgeError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(formatter, "{self:?}")
	}
}

impl Error for BridgeError {}

#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Deserialize)]
enum WireOperation {
	CATALOG,
	VALIDATE,
	COMPILE,
}

#[derive(Clone, Debug, Deserialize)]
struct WireRequest {
	protocol_version: u32,
	request_id: String,
	operation: WireOperation,
	target: Option<WireTarget>,
	document: Option<Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct WireTarget {
	language: String,
	framework: String,
}

#[derive(Serialize)]
struct WireResponse {
	protocol_version: u32,
	request_id: String,
	migrations: Vec<WireMigration>,
	diagnostics: Vec<WireDiagnostic>,
	artifact: Option<WireArtifact>,
}

#[derive(Serialize)]
struct WireCatalogResponse {
	protocol_version: u32,
	request_id: String,
	catalog: WireCatalog,
}

#[derive(Serialize)]
struct WireCatalog {
	protocol_version: u32,
	plugins: Vec<krunt_plugin_api::PluginCatalogEntry>,
}

#[derive(Serialize)]
struct WireElement {
	kind: &'static str,
	id: u64,
}

#[derive(Serialize)]
struct WireRelatedElement {
	element: WireElement,
	role: Option<String>,
}

#[derive(Serialize)]
struct WireFix {
	action: String,
	arguments: Vec<(String, String)>,
}

#[derive(Serialize)]
struct WireHelp {
	summary: String,
	fix: Option<WireFix>,
}

#[derive(Serialize)]
struct WireDiagnostic {
	code: String,
	severity: Severity,
	stage: CompilerStage,
	message: String,
	primary: WireElement,
	related: Vec<WireRelatedElement>,
	help: Option<WireHelp>,
}

#[derive(Serialize)]
struct WireMigration {
	from_schema_version: u32,
	to_schema_version: u32,
}

#[derive(Serialize)]
struct WireArtifact {
	target: WireTarget,
	files: Vec<WireFile>,
	traceability: Vec<WireTraceRegion>,
	archive_base64: String,
}

#[derive(Serialize)]
struct WireFile {
	path: String,
	content: String,
}

#[derive(Serialize)]
struct WireTraceRegion {
	path: String,
	start_line: u32,
	start_column: u32,
	end_line: u32,
	end_column: u32,
	source: WireSourceElement,
	related: Vec<WireSourceElement>,
}

#[derive(Serialize)]
struct WireSourceElement {
	kind: &'static str,
	id: u64,
}

/// Handle one versioned JSON request and return one versioned JSON response.
///
/// Invalid graph documents with a recognizable request identity are returned
/// as structured diagnostics. Invalid envelopes return `BridgeError` because
/// there is no reliable request identity to correlate with a client call.
pub fn handle_json(input: &str) -> Result<String, BridgeError> {
	let request: WireRequest = serde_json::from_str(input)
		.map_err(|error| BridgeError::INVALID_JSON(error.to_string()))?;
	if request.protocol_version != PROTOCOL_VERSION {
		return Err(BridgeError::UNSUPPORTED_PROTOCOL(request.protocol_version));
	}
	if request.request_id.trim().is_empty() {
		return Err(BridgeError::INVALID_REQUEST(
			"request_id must be a non-empty string".to_string(),
		));
	}
	if matches!(request.operation, WireOperation::CATALOG) {
		return catalog_response_json(request.request_id);
	}

	let document_value = request.document.ok_or_else(|| {
		BridgeError::INVALID_REQUEST("document is required for compiler operations".to_string())
	})?;
	let target = request.target.ok_or_else(|| {
		BridgeError::INVALID_REQUEST("target is required for compiler operations".to_string())
	})?;
	let graph_id = graph_id_from_value(&document_value);
	let document_json = serde_json::to_string(&document_value)
		.map_err(|error| BridgeError::SERIALIZATION(error.to_string()))?;
	let loaded_document = match GraphDocument::from_json_with_migrations(&document_json) {
		Ok(document) => document,
		Err(error) => {
			return response_json(WireResponse {
				protocol_version: PROTOCOL_VERSION,
				request_id: request.request_id,
				migrations: Vec::new(),
				diagnostics: vec![bridge_diagnostic(
					graph_document_error_code(&error),
					Severity::ERROR,
					CompilerStage::STRUCTURAL_VALIDATION,
					format!("graph document is invalid: {error}"),
					graph_id,
				)],
				artifact: None,
			});
		}
	};
	let migrations = loaded_document
		.migrations()
		.iter()
		.map(wire_migration)
		.collect();
	let document = loaded_document.document();

	let Some(target) = target_from_wire(&target) else {
		return response_json(WireResponse {
			protocol_version: PROTOCOL_VERSION,
			request_id: request.request_id,
			migrations,
			diagnostics: vec![bridge_diagnostic(
				"TARGET.UNSUPPORTED",
				Severity::ERROR,
				CompilerStage::PARSE,
				format!(
					"unsupported compilation target: {}/{}",
					target.language, target.framework
				),
				graph_id,
			)],
			artifact: None,
		});
	};

	let pipeline = CompilerPipeline::new();
	let response = match request.operation {
		WireOperation::CATALOG => unreachable!("catalog requests return before graph parsing"),
		WireOperation::VALIDATE => WireResponse {
			protocol_version: PROTOCOL_VERSION,
			request_id: request.request_id,
			migrations,
			diagnostics: wire_diagnostics(pipeline.validate(&document)),
			artifact: None,
		},
		WireOperation::COMPILE => compile_response(
			&pipeline,
			&document,
			target,
			request.request_id,
			graph_id,
			migrations,
		),
	};
	response_json(response)
}

fn catalog_response_json(request_id: String) -> Result<String, BridgeError> {
	let pipeline = CompilerPipeline::new();
	response_json_catalog(WireCatalogResponse {
		protocol_version: PROTOCOL_VERSION,
		request_id,
		catalog: WireCatalog {
			protocol_version: PROTOCOL_VERSION,
			plugins: pipeline.catalog(),
		},
	})
}

fn target_from_wire(target: &WireTarget) -> Option<CompilationTarget> {
	if target.language == "TYPESCRIPT" && target.framework == "NESTJS" {
		Some(CompilationTarget::TYPESCRIPT_NESTJS)
	} else {
		None
	}
}

fn compile_response(
	pipeline: &CompilerPipeline,
	document: &GraphDocument,
	target: CompilationTarget,
	request_id: String,
	graph_id: u64,
	migrations: Vec<WireMigration>,
) -> WireResponse {
	match pipeline.compile(document, target) {
		Ok(artifact) => {
			let archive = match artifact.zip_archive() {
				Ok(archive) => archive,
				Err(error) => {
					return WireResponse {
						protocol_version: PROTOCOL_VERSION,
						request_id,
						migrations,
						diagnostics: vec![bridge_diagnostic(
							"COMPILER.ARCHIVE_EXPORT_FAILED",
							Severity::ERROR,
							CompilerStage::CODE_GENERATION,
							format!("generated project archive could not be created: {error}"),
							graph_id,
						)],
						artifact: None,
					};
				}
			};
			WireResponse {
				protocol_version: PROTOCOL_VERSION,
				request_id,
				migrations,
				diagnostics: Vec::new(),
				artifact: Some(WireArtifact {
					target: WireTarget {
						language: "TYPESCRIPT".to_string(),
						framework: "NESTJS".to_string(),
					},
					files: artifact
						.project()
						.files()
						.iter()
						.map(|(path, content)| WireFile {
							path: path.clone(),
							content: content.clone(),
						})
						.collect(),
					traceability: artifact
						.project()
						.traceability()
						.iter()
						.map(wire_trace_region)
						.collect(),
					archive_base64: base64_encode(&archive),
				}),
			}
		}
		Err(CompilationError::DIAGNOSTICS(diagnostics)) => WireResponse {
			protocol_version: PROTOCOL_VERSION,
			request_id,
			migrations,
			diagnostics: wire_diagnostics(diagnostics),
			artifact: None,
		},
		Err(CompilationError::TYPESCRIPT_LOWERING(error)) => WireResponse {
			protocol_version: PROTOCOL_VERSION,
			request_id,
			migrations,
			diagnostics: vec![bridge_diagnostic(
				"LOWERING.TARGET_FAILURE",
				Severity::ERROR,
				CompilerStage::LOWERING,
				format!("TypeScript lowering failed: {error}"),
				graph_id,
			)],
			artifact: None,
		},
		Err(CompilationError::NESTJS_GENERATION(error)) => WireResponse {
			protocol_version: PROTOCOL_VERSION,
			request_id,
			migrations,
			diagnostics: vec![bridge_diagnostic(
				"CODE_GENERATION.TARGET_FAILURE",
				Severity::ERROR,
				CompilerStage::CODE_GENERATION,
				format!("NestJS generation failed: {error}"),
				graph_id,
			)],
			artifact: None,
		},
		Err(CompilationError::UNSUPPORTED_TARGET(_)) => WireResponse {
			protocol_version: PROTOCOL_VERSION,
			request_id,
			migrations,
			diagnostics: vec![bridge_diagnostic(
				"TARGET.UNSUPPORTED",
				Severity::ERROR,
				CompilerStage::PARSE,
				"requested compiler target is not registered".to_string(),
				graph_id,
			)],
			artifact: None,
		},
	}
}

fn wire_migration(migration: &GraphMigration) -> WireMigration {
	WireMigration {
		from_schema_version: migration.from_schema_version(),
		to_schema_version: migration.to_schema_version(),
	}
}

fn graph_document_error_code(error: &DocumentError) -> &'static str {
	match error {
		DocumentError::UNSUPPORTED_SCHEMA_VERSION { .. } => "GRAPH.UNSUPPORTED_SCHEMA_VERSION",
		DocumentError::MISSING_SCHEMA_VERSION => "GRAPH.MISSING_SCHEMA_VERSION",
		_ => "GRAPH.INVALID_DOCUMENT",
	}
}

fn wire_trace_region(region: &GeneratedSourceRegion) -> WireTraceRegion {
	WireTraceRegion {
		path: region.path.clone(),
		start_line: region.start_line,
		start_column: region.start_column,
		end_line: region.end_line,
		end_column: region.end_column,
		source: wire_source_element(&region.source),
		related: region.related.iter().map(wire_source_element).collect(),
	}
}

fn wire_source_element(element: &SourceElementReference) -> WireSourceElement {
	let kind = match element.kind {
		SourceElementKind::GRAPH => "GRAPH",
		SourceElementKind::NODE => "NODE",
		SourceElementKind::PORT => "PORT",
		SourceElementKind::EDGE => "EDGE",
		SourceElementKind::GROUP => "GROUP",
		SourceElementKind::SUBGRAPH => "SUBGRAPH",
	};
	WireSourceElement {
		kind,
		id: element.id,
	}
}

fn base64_encode(bytes: &[u8]) -> String {
	const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let first = chunk[0] as usize;
		let second = chunk.get(1).copied().unwrap_or(0) as usize;
		let third = chunk.get(2).copied().unwrap_or(0) as usize;
		encoded.push(ALPHABET[first >> 2] as char);
		encoded.push(ALPHABET[((first & 0x03) << 4) | (second >> 4)] as char);
		encoded.push(if chunk.len() > 1 {
			ALPHABET[((second & 0x0f) << 2) | (third >> 6)] as char
		} else {
			'='
		});
		encoded.push(if chunk.len() > 2 {
			ALPHABET[third & 0x3f] as char
		} else {
			'='
		});
	}
	encoded
}

fn response_json(response: WireResponse) -> Result<String, BridgeError> {
	serde_json::to_string(&response).map_err(|error| BridgeError::SERIALIZATION(error.to_string()))
}

fn response_json_catalog(response: WireCatalogResponse) -> Result<String, BridgeError> {
	serde_json::to_string(&response).map_err(|error| BridgeError::SERIALIZATION(error.to_string()))
}

fn graph_id_from_value(document: &Value) -> u64 {
	document
		.get("metadata")
		.and_then(|metadata| metadata.get("graph_id"))
		.and_then(Value::as_u64)
		.filter(|id| *id > 0)
		.unwrap_or(1)
}

fn wire_diagnostics(mut diagnostics: Diagnostics) -> Vec<WireDiagnostic> {
	diagnostics.sort_canonical();
	diagnostics.as_slice().iter().map(wire_diagnostic).collect()
}

fn wire_diagnostic(diagnostic: &Diagnostic) -> WireDiagnostic {
	WireDiagnostic {
		code: diagnostic.code().as_str().to_string(),
		severity: diagnostic.severity(),
		stage: diagnostic.stage(),
		message: diagnostic.message().to_string(),
		primary: wire_element(diagnostic.primary()),
		related: diagnostic
			.related()
			.iter()
			.map(|related| WireRelatedElement {
				element: wire_element(related.element()),
				role: related.role().map(str::to_string),
			})
			.collect(),
		help: diagnostic.help().map(|help| WireHelp {
			summary: help.summary().to_string(),
			fix: help.fix().map(|fix| WireFix {
				action: fix.action().to_string(),
				arguments: fix.arguments().to_vec(),
			}),
		}),
	}
}

fn wire_element(element: GraphElementId) -> WireElement {
	match element {
		GraphElementId::GRAPH(id) => WireElement {
			kind: "GRAPH",
			id: id.as_u64(),
		},
		GraphElementId::NODE(id) => WireElement {
			kind: "NODE",
			id: id.as_u64(),
		},
		GraphElementId::PORT(id) => WireElement {
			kind: "PORT",
			id: id.as_u64(),
		},
		GraphElementId::EDGE(id) => WireElement {
			kind: "EDGE",
			id: id.as_u64(),
		},
		GraphElementId::GROUP(id) => WireElement {
			kind: "GROUP",
			id: id.as_u64(),
		},
		GraphElementId::SUBGRAPH(id) => WireElement {
			kind: "SUBGRAPH",
			id: id.as_u64(),
		},
	}
}

fn bridge_diagnostic(
	code: &'static str,
	severity: Severity,
	stage: CompilerStage,
	message: String,
	graph_id: u64,
) -> WireDiagnostic {
	let diagnostic = Diagnostic::new(
		DiagnosticCode::new(code).expect("bridge diagnostic codes are non-empty"),
		severity,
		stage,
		message,
		GraphElementId::GRAPH(GraphId::new(graph_id.max(1)).expect("graph ID is positive")),
	)
	.expect("bridge diagnostic messages are non-empty");
	wire_diagnostic(&diagnostic)
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn document(with_response: bool) -> Value {
		let mut nodes = vec![json!({
			"id": 1,
			"type_id": "backend.http_route",
			"ports": [
				{"id": 11, "direction": "OUTPUT", "kind": "EXECUTION", "type_reference": null},
				{"id": 12, "direction": "OUTPUT", "kind": "DATA", "type_reference": "HttpRequest"}
			],
			"properties": {"method": "GET", "path": "/users"},
			"annotations": []
		})];
		let mut edges = Vec::new();
		if with_response {
			nodes.push(json!({
				"id": 2,
				"type_id": "backend.success_response",
				"ports": [
					{"id": 21, "direction": "INPUT", "kind": "EXECUTION", "type_reference": null},
					{"id": 22, "direction": "INPUT", "kind": "DATA", "type_reference": "ANY"}
				],
				"properties": {"status_code": 200},
				"annotations": []
			}));
			edges = vec![
				json!({"id": 31, "from": 11, "to": 21, "kind": "EXECUTION"}),
				json!({"id": 32, "from": 12, "to": 22, "kind": "DATA"}),
			];
		}
		json!({
			"schema_version": 1,
			"metadata": {
				"graph_id": 1,
				"semantic_version": "backend-v1",
				"compiler_version": "krunt-test",
				"plugins": [{"id": "krunt.backend", "version": "0.1.0"}]
			},
			"nodes": nodes,
			"edges": edges,
			"groups": [],
			"subgraphs": [],
			"extensions": {}
		})
	}

	fn request(operation: &str, document: Value) -> String {
		serde_json::to_string(&json!({
			"protocol_version": 1,
			"request_id": "bridge-test-0001",
			"operation": operation,
			"target": {"language": "TYPESCRIPT", "framework": "NESTJS"},
			"document": document
		}))
		.unwrap()
	}

	#[test]
	fn returns_a_deterministic_artifact_for_valid_compile_requests() {
		let input = request("COMPILE", document(true));
		let first = handle_json(&input).unwrap();
		let second = handle_json(&input).unwrap();
		assert_eq!(first, second);
		let response: Value = serde_json::from_str(&first).unwrap();
		assert_eq!(response["request_id"], "bridge-test-0001");
		assert!(response["artifact"]["files"]
			.as_array()
			.unwrap()
			.iter()
			.any(|file| { file["path"] == "src/app.controller.ts" }));
		assert!(response["artifact"]["traceability"]
			.as_array()
			.unwrap()
			.iter()
			.any(|region| {
				region["path"] == "src/app.controller.ts"
					&& region["source"]["kind"] == "NODE"
					&& region["source"]["id"] == 1
			}));
		assert!(!response["artifact"]["archive_base64"]
			.as_str()
			.unwrap()
			.is_empty());
	}

	#[test]
	fn base64_encoding_is_stable_for_archive_bytes() {
		assert_eq!(base64_encode(b"Krunt"), "S3J1bnQ=");
	}

	#[test]
	fn returns_structured_diagnostics_and_no_artifact_for_invalid_graphs() {
		let response: Value =
			serde_json::from_str(&handle_json(&request("VALIDATE", document(false))).unwrap())
				.unwrap();
		assert_eq!(response["artifact"], Value::Null);
		assert_eq!(response["diagnostics"][0]["severity"], "ERROR");
		assert_eq!(response["diagnostics"][0]["primary"]["kind"], "NODE");
		assert_eq!(response["diagnostics"][0]["primary"]["id"], 1);
	}

	#[test]
	fn returns_parse_diagnostics_for_invalid_graph_documents() {
		let mut invalid = document(true);
		invalid["schema_version"] = json!(99);
		let response: Value =
			serde_json::from_str(&handle_json(&request("VALIDATE", invalid)).unwrap()).unwrap();
		assert_eq!(
			response["diagnostics"][0]["code"],
			"GRAPH.UNSUPPORTED_SCHEMA_VERSION"
		);
		assert_eq!(response["diagnostics"][0]["stage"], "STRUCTURAL_VALIDATION");
		assert_eq!(response["artifact"], Value::Null);
	}

	#[test]
	fn migrates_legacy_graph_documents_and_reports_the_migration() {
		let mut legacy = document(true);
		legacy["schema_version"] = json!(0);
		legacy["metadata"]
			.as_object_mut()
			.unwrap()
			.remove("plugins");
		legacy["nodes"]
			.as_array_mut()
			.unwrap()
			.iter_mut()
			.for_each(|node| {
				node.as_object_mut().unwrap().remove("properties");
				node.as_object_mut().unwrap().remove("annotations");
			});

		let response: Value =
			serde_json::from_str(&handle_json(&request("VALIDATE", legacy)).unwrap()).unwrap();
		assert_eq!(response["migrations"][0]["from_schema_version"], 0);
		assert_eq!(response["migrations"][0]["to_schema_version"], 1);
		assert!(response["diagnostics"]
			.as_array()
			.unwrap()
			.iter()
			.all(|diagnostic| diagnostic["code"] != "GRAPH.INVALID_DOCUMENT"));
	}

	#[test]
	fn returns_a_structured_diagnostic_for_future_graph_versions() {
		let mut future = document(true);
		future["schema_version"] = json!(99);

		let response: Value =
			serde_json::from_str(&handle_json(&request("VALIDATE", future)).unwrap()).unwrap();
		assert_eq!(
			response["diagnostics"][0]["code"],
			"GRAPH.UNSUPPORTED_SCHEMA_VERSION"
		);
		assert_eq!(response["artifact"], Value::Null);
	}

	#[test]
	fn returns_the_deterministic_backend_catalog_without_a_graph_document() {
		let input = serde_json::to_string(&json!({
			"protocol_version": 1,
			"request_id": "catalog-test-0001",
			"operation": "CATALOG"
		}))
		.unwrap();
		let first = handle_json(&input).unwrap();
		let second = handle_json(&input).unwrap();
		assert_eq!(first, second);
		let response: Value = serde_json::from_str(&first).unwrap();
		assert_eq!(response["request_id"], "catalog-test-0001");
		assert_eq!(response["catalog"]["protocol_version"], 1);
		assert_eq!(response["catalog"]["plugins"][0]["id"], "krunt.backend-dsl");
		assert_eq!(response["catalog"]["plugins"][0]["version"], "0.5.0");
		let node_types = response["catalog"]["plugins"][0]["node_types"]
			.as_array()
			.unwrap();
		assert_eq!(node_types.len(), 18);
		assert!(node_types
			.iter()
			.any(|node| node["type_id"] == "backend.http_route"));
		let http_request = node_types
			.iter()
			.find(|node| node["type_id"] == "backend.http_request")
			.expect("HTTP Request descriptor should be present");
		assert_eq!(http_request["effects"], json!(["http.request"]));
	}
}
