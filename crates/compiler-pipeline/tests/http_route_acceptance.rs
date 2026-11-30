use krunt_compiler_pipeline::{CompilationTarget, CompilerPipeline};
use krunt_graph_model::GraphDocument;

const VALID_FIXTURE: &str = include_str!("fixtures/http-route-acceptance.json");
const INVALID_FIXTURE: &str = include_str!("fixtures/http-route-acceptance-invalid.json");

fn document(fixture: &str) -> GraphDocument {
	GraphDocument::from_json(fixture).expect("acceptance fixture should be a valid graph document")
}

#[test]
fn compiles_the_representative_http_route_vertical_slice() {
	let pipeline = CompilerPipeline::new();
	let graph = document(VALID_FIXTURE);

	let first = pipeline
		.compile(&graph, CompilationTarget::TYPESCRIPT_NESTJS)
		.expect("the valid acceptance graph should compile");
	let second = pipeline
		.compile(&graph, CompilationTarget::TYPESCRIPT_NESTJS)
		.expect("the valid acceptance graph should compile repeatedly");

	assert_eq!(first, second);
	assert_eq!(first.zip_archive().unwrap(), second.zip_archive().unwrap());

	let project = first.project();
	let generated = project
		.file("src/generated.ts")
		.expect("the TypeScript IR should be rendered");
	let controller = project
		.file("src/app.controller.ts")
		.expect("the NestJS route should be rendered");
	let entity = project
		.file("src/models/User.model.ts")
		.expect("the request entity should be rendered");
	let repository = project
		.file("src/repositories/UserRepositoryRepository.repository.ts")
		.expect("the repository should be rendered");

	assert!(generated.contains("backend.query"));
	assert!(generated.contains("backend.transform"));
	assert!(generated.contains("krunt:source=node:1"));
	assert!(generated.contains("krunt:source=node:5"));
	assert!(generated.contains("krunt:source=node:6"));
	assert!(controller.contains("@Post('/users')"));
	assert!(controller.contains("validateUser"));
	assert!(controller.contains("BadRequestException"));
	assert!(controller.contains("krunt:source=node:1"));
	assert!(entity.contains("export interface User"));
	assert!(entity.contains("profile"));
	assert!(repository.contains("UserRepository"));
}

#[test]
fn invalid_acceptance_graph_blocks_project_generation() {
	let pipeline = CompilerPipeline::new();
	let error = pipeline
		.compile(
			&document(INVALID_FIXTURE),
			CompilationTarget::TYPESCRIPT_NESTJS,
		)
		.expect_err("an invalid error path must block generation");

	let diagnostics = error.diagnostics().expect("expected graph diagnostics");
	assert!(diagnostics.has_errors());
	assert!(diagnostics.as_slice().iter().any(|diagnostic| {
		diagnostic.code().as_str() == "BACKEND_DSL.TRY_CATCH_BRANCH_UNCONNECTED"
	}));
}
