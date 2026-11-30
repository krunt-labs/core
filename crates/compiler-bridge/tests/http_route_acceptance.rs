use krunt_compiler_bridge::handle_json;
use serde_json::{json, Value};

const VALID_FIXTURE: &str =
	include_str!("../../compiler-pipeline/tests/fixtures/http-route-acceptance.json");
const INVALID_FIXTURE: &str =
	include_str!("../../compiler-pipeline/tests/fixtures/http-route-acceptance-invalid.json");

fn request(document: &str, request_id: &str) -> Value {
	json!({
		"protocol_version": 1,
		"request_id": request_id,
		"operation": "COMPILE",
		"target": { "language": "TYPESCRIPT", "framework": "NESTJS" },
		"document": serde_json::from_str::<Value>(document).expect("fixture JSON should parse")
	})
}

#[test]
fn bridge_compiles_the_acceptance_fixture_with_traceable_artifacts() {
	let request = request(VALID_FIXTURE, "acceptance-valid");
	let response: Value =
		serde_json::from_str(&handle_json(&serde_json::to_string(&request).unwrap()).unwrap())
			.unwrap();

	assert_eq!(response["request_id"], "acceptance-valid");
	assert!(response["diagnostics"].as_array().unwrap().is_empty());
	let files = response["artifact"]["files"].as_array().unwrap();
	assert!(files.iter().any(|file| file["path"] == "src/generated.ts"));
	assert!(files
		.iter()
		.any(|file| file["path"] == "src/app.controller.ts"));
	assert!(!response["artifact"]["archive_base64"]
		.as_str()
		.unwrap()
		.is_empty());
}

#[test]
fn bridge_returns_diagnostics_without_an_artifact_for_invalid_graphs() {
	let request = request(INVALID_FIXTURE, "acceptance-invalid");
	let response: Value =
		serde_json::from_str(&handle_json(&serde_json::to_string(&request).unwrap()).unwrap())
			.unwrap();

	assert_eq!(response["request_id"], "acceptance-invalid");
	assert!(response["artifact"].is_null());
	assert!(response["diagnostics"]
		.as_array()
		.unwrap()
		.iter()
		.any(|diagnostic| {
			diagnostic["code"] == "BACKEND_DSL.TRY_CATCH_BRANCH_UNCONNECTED"
				&& diagnostic["primary"] == json!({ "kind": "PORT", "id": 43 })
		}));
}
