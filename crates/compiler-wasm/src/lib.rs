//! Browser-facing adapter for the shared Krunt compiler JSON bridge.

use krunt_compiler_bridge::handle_json;
use wasm_bindgen::prelude::*;

/// Load the catalog, compile, or validate one versioned JSON request.
///
/// Successful calls return the versioned compiler response JSON. Envelope
/// failures return a small JSON error object so JavaScript callers can surface
/// a transport failure without mistaking it for compiler diagnostics.
#[wasm_bindgen]
pub fn compile_json(request_json: String) -> String {
	match handle_json(&request_json) {
		Ok(response) => response,
		Err(error) => serde_json::json!({
			"error": error.to_string(),
		})
		.to_string(),
	}
}

#[cfg(test)]
mod tests {
	use krunt_compiler_bridge::handle_json;
	use serde_json::json;

	use super::compile_json;

	#[test]
	fn returns_a_json_error_for_an_invalid_envelope() {
		let response = compile_json("not-json".to_string());
		assert!(response.contains("error"));
	}

	#[test]
	fn wasm_adapter_matches_the_shared_json_bridge() {
		let document: serde_json::Value = serde_json::from_str(include_str!(
			"../../compiler-pipeline/tests/fixtures/http-route-acceptance.json"
		))
		.expect("the shared acceptance fixture should be valid JSON");
		let request = serde_json::to_string(&json!({
			"protocol_version": 1,
			"request_id": "wasm-equivalence-0001",
			"operation": "VALIDATE",
			"target": {"language": "TYPESCRIPT", "framework": "NESTJS"},
			"document": document,
		}))
		.expect("the bridge request should serialize");

		assert_eq!(
			compile_json(request.clone()),
			handle_json(&request).expect("the shared bridge should accept the request")
		);
	}
}
