use krunt_graph_model::{DocumentError, GraphDocument};

const LEGACY_FIXTURE: &str = include_str!("fixtures/schema-v0-legacy.json");

#[test]
fn migrates_legacy_documents_and_preserves_namespaced_extensions() {
	let loaded = GraphDocument::from_json_with_migrations(LEGACY_FIXTURE).unwrap();

	assert_eq!(
		loaded.document().schema_version(),
		GraphDocument::CURRENT_SCHEMA_VERSION
	);
	assert_eq!(loaded.migrations().len(), 1);
	assert_eq!(loaded.migrations()[0].from_schema_version(), 0);
	assert_eq!(loaded.migrations()[0].to_schema_version(), 1);
	assert_eq!(loaded.document().metadata().plugins().len(), 0);
	assert_eq!(loaded.document().nodes()[0].properties().len(), 0);
	assert_eq!(loaded.document().nodes()[0].annotations().len(), 0);
	assert!(loaded
		.document()
		.extensions()
		.contains_key("com.example.legacy-layout"));

	let canonical = loaded.document().to_json().unwrap();
	assert!(canonical.contains("\"schema_version\":1"));
	assert!(!canonical.contains("\"schema_version\":0"));
	assert_eq!(canonical, loaded.document().to_json().unwrap());
}

#[test]
fn rejects_future_versions_before_deserializing_the_document() {
	let error = GraphDocument::from_json(
		r#"{
			"schema_version": 99,
			"metadata": "not a graph metadata object"
		}"#,
	)
	.unwrap_err();

	assert_eq!(
		error,
		DocumentError::UNSUPPORTED_SCHEMA_VERSION {
			found: 99,
			current: GraphDocument::CURRENT_SCHEMA_VERSION,
		}
	);
}
