use krunt_backend_dsl::{
	BackendDslPlugin, HTTP_REQUEST_NODE_TYPE, HTTP_ROUTE_NODE_TYPE, MERGE_NODE_TYPE,
	SUBGRAPH_ID_PROPERTY, SUBGRAPH_INPUT_BINDINGS_PROPERTY, SUBGRAPH_NODE_TYPE,
	SUBGRAPH_OUTPUT_BINDINGS_PROPERTY, SUCCESS_RESPONSE_NODE_TYPE, TRY_CATCH_NODE_TYPE,
};
use krunt_compiler::compile;
use krunt_graph_model::{
	Edge, EdgeId, EdgeKind, GraphBuilder, GraphId, GraphMetadata, Node, NodeId, NodeTypeId, Port,
	PortDirection, PortId, PortKind, Subgraph, SubgraphId, SubgraphPort, TypeReference,
};
use krunt_ir::{GraphElementId, IROp};
use krunt_plugin_api::PluginRegistry;
use serde_json::json;

fn node(
	id: u64,
	type_id: &str,
	properties: &[(&str, serde_json::Value)],
	ports: &[(u64, PortDirection, PortKind, Option<&str>)],
) -> Node {
	let mut node = Node::new(NodeId::new(id).unwrap(), NodeTypeId::new(type_id).unwrap());
	for (key, value) in properties {
		node = node.with_property(*key, value.clone()).unwrap();
	}
	for (id, direction, kind, type_reference) in ports {
		let port = Port::new(PortId::new(*id).unwrap(), *direction, *kind);
		let port = match type_reference {
			Some(reference) => port.with_type_reference(TypeReference::new(*reference).unwrap()),
			None => port,
		};
		node.add_port(port).unwrap();
	}
	node
}

fn execution_subgraph_document() -> krunt_graph_model::GraphDocument {
	let metadata = GraphMetadata::new(GraphId::new(70).unwrap(), "backend-v1", "krunt-test")
		.unwrap()
		.with_plugin(krunt_graph_model::PluginReference::new("krunt.backend-dsl", "0.5.0").unwrap())
		.unwrap();
	let route = node(
		1,
		HTTP_ROUTE_NODE_TYPE,
		&[("method", json!("GET")), ("path", json!("/subgraph"))],
		&[
			(11, PortDirection::OUTPUT, PortKind::EXECUTION, None),
			(
				12,
				PortDirection::OUTPUT,
				PortKind::DATA,
				Some("HttpRequest"),
			),
		],
	);
	let invocation = node(
		2,
		SUBGRAPH_NODE_TYPE,
		&[(SUBGRAPH_ID_PROPERTY, json!(40))],
		[
			(21, PortDirection::INPUT, PortKind::EXECUTION, None),
			(22, PortDirection::OUTPUT, PortKind::EXECUTION, None),
		]
		.as_slice(),
	);
	let try_catch = node(
		3,
		TRY_CATCH_NODE_TYPE,
		&[],
		&[
			(31, PortDirection::INPUT, PortKind::EXECUTION, None),
			(32, PortDirection::OUTPUT, PortKind::EXECUTION, None),
			(33, PortDirection::OUTPUT, PortKind::EXECUTION, None),
		],
	);
	let merge = node(
		5,
		MERGE_NODE_TYPE,
		&[],
		&[
			(51, PortDirection::INPUT, PortKind::EXECUTION, None),
			(52, PortDirection::INPUT, PortKind::EXECUTION, None),
			(53, PortDirection::OUTPUT, PortKind::EXECUTION, None),
		],
	);
	let response = node(
		4,
		SUCCESS_RESPONSE_NODE_TYPE,
		&[("status_code", json!(200))],
		&[
			(41, PortDirection::INPUT, PortKind::EXECUTION, None),
			(42, PortDirection::INPUT, PortKind::DATA, Some("ANY")),
		],
	);

	let mut builder = GraphBuilder::new(metadata);
	for node in [route, invocation, try_catch, response, merge] {
		builder.add_node(node).unwrap();
	}
	for edge in [
		Edge::new(
			EdgeId::new(101).unwrap(),
			PortId::new(11).unwrap(),
			PortId::new(21).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(102).unwrap(),
			PortId::new(22).unwrap(),
			PortId::new(41).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(103).unwrap(),
			PortId::new(12).unwrap(),
			PortId::new(42).unwrap(),
			EdgeKind::DATA,
		),
		Edge::new(
			EdgeId::new(104).unwrap(),
			PortId::new(401).unwrap(),
			PortId::new(31).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(105).unwrap(),
			PortId::new(32).unwrap(),
			PortId::new(51).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(106).unwrap(),
			PortId::new(33).unwrap(),
			PortId::new(52).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(107).unwrap(),
			PortId::new(53).unwrap(),
			PortId::new(402).unwrap(),
			EdgeKind::EXECUTION,
		),
	] {
		builder.add_edge(edge).unwrap();
	}
	builder
		.add_subgraph(
			Subgraph::new(
				SubgraphId::new(40).unwrap(),
				[NodeId::new(3).unwrap(), NodeId::new(5).unwrap()],
				[
					SubgraphPort::new(
						PortId::new(401).unwrap(),
						PortDirection::OUTPUT,
						PortKind::EXECUTION,
					),
					SubgraphPort::new(
						PortId::new(402).unwrap(),
						PortDirection::INPUT,
						PortKind::EXECUTION,
					),
				],
			)
			.unwrap(),
		)
		.unwrap();
	builder.build().unwrap()
}

#[test]
fn compiles_execution_subgraph_and_preserves_invocation_traceability() {
	let mut registry = PluginRegistry::new();
	BackendDslPlugin::register(&mut registry).unwrap();

	let result = compile(&execution_subgraph_document(), &registry);
	assert!(!result.has_errors(), "{:#?}", result.diagnostics());

	let graph = result.ir().expect("valid subgraph should lower to IR");
	assert_eq!(graph.subgraphs().len(), 1);
	assert_eq!(graph.subgraphs()[0].id().0, 40);
	assert_eq!(graph.subgraphs()[0].nodes().len(), 2);
	assert_eq!(graph.subgraphs()[0].inputs().len(), 1);
	assert_eq!(graph.subgraphs()[0].outputs().len(), 1);

	let invocation = graph
		.nodes()
		.iter()
		.find(|node| matches!(node.op, IROp::SUBGRAPH { .. }))
		.expect("invocation should remain in the canonical IR");
	assert_eq!(
		invocation.source.primary,
		GraphElementId::NODE(krunt_ir::GraphNodeId(2))
	);
	assert!(matches!(invocation.op, IROp::SUBGRAPH { id } if id.0 == 40));
}

fn typed_data_subgraph_document(boundary_type: &str) -> krunt_graph_model::GraphDocument {
	let metadata = GraphMetadata::new(GraphId::new(71).unwrap(), "backend-v1", "krunt-test")
		.unwrap()
		.with_plugin(krunt_graph_model::PluginReference::new("krunt.backend-dsl", "0.5.0").unwrap())
		.unwrap();
	let route = node(
		1,
		HTTP_ROUTE_NODE_TYPE,
		&[("method", json!("GET")), ("path", json!("/typed-subgraph"))],
		&[
			(11, PortDirection::OUTPUT, PortKind::EXECUTION, None),
			(
				12,
				PortDirection::OUTPUT,
				PortKind::DATA,
				Some("HttpRequest"),
			),
		],
	);
	let invocation = node(
		2,
		SUBGRAPH_NODE_TYPE,
		&[
			(SUBGRAPH_ID_PROPERTY, json!(40)),
			(SUBGRAPH_INPUT_BINDINGS_PROPERTY, json!({"23": 403})),
			(SUBGRAPH_OUTPUT_BINDINGS_PROPERTY, json!({"24": 404})),
		],
		&[
			(21, PortDirection::INPUT, PortKind::EXECUTION, None),
			(22, PortDirection::OUTPUT, PortKind::EXECUTION, None),
			(
				23,
				PortDirection::INPUT,
				PortKind::DATA,
				Some("HttpRequest"),
			),
			(
				24,
				PortDirection::OUTPUT,
				PortKind::DATA,
				Some("HttpRequest"),
			),
		],
	);
	let body = node(
		3,
		HTTP_REQUEST_NODE_TYPE,
		&[
			("method", json!("GET")),
			("url", json!("https://example.test")),
		],
		&[
			(31, PortDirection::INPUT, PortKind::EXECUTION, None),
			(
				32,
				PortDirection::INPUT,
				PortKind::DATA,
				Some("HttpRequest"),
			),
			(33, PortDirection::OUTPUT, PortKind::EXECUTION, None),
			(34, PortDirection::OUTPUT, PortKind::DATA, Some("ANY")),
		],
	);
	let response = node(
		4,
		SUCCESS_RESPONSE_NODE_TYPE,
		&[("status_code", json!(200))],
		&[
			(41, PortDirection::INPUT, PortKind::EXECUTION, None),
			(42, PortDirection::INPUT, PortKind::DATA, Some("ANY")),
		],
	);
	let mut builder = GraphBuilder::new(metadata);
	for node in [route, invocation, body, response] {
		builder.add_node(node).unwrap();
	}
	for edge in [
		Edge::new(
			EdgeId::new(101).unwrap(),
			PortId::new(11).unwrap(),
			PortId::new(21).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(102).unwrap(),
			PortId::new(22).unwrap(),
			PortId::new(41).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(103).unwrap(),
			PortId::new(12).unwrap(),
			PortId::new(23).unwrap(),
			EdgeKind::DATA,
		),
		Edge::new(
			EdgeId::new(108).unwrap(),
			PortId::new(24).unwrap(),
			PortId::new(42).unwrap(),
			EdgeKind::DATA,
		),
		Edge::new(
			EdgeId::new(104).unwrap(),
			PortId::new(401).unwrap(),
			PortId::new(31).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(105).unwrap(),
			PortId::new(33).unwrap(),
			PortId::new(402).unwrap(),
			EdgeKind::EXECUTION,
		),
		Edge::new(
			EdgeId::new(106).unwrap(),
			PortId::new(403).unwrap(),
			PortId::new(32).unwrap(),
			EdgeKind::DATA,
		),
		Edge::new(
			EdgeId::new(107).unwrap(),
			PortId::new(34).unwrap(),
			PortId::new(404).unwrap(),
			EdgeKind::DATA,
		),
	] {
		builder.add_edge(edge).unwrap();
	}
	builder
		.add_subgraph(
			Subgraph::new(
				SubgraphId::new(40).unwrap(),
				[NodeId::new(3).unwrap()],
				[
					SubgraphPort::new(
						PortId::new(401).unwrap(),
						PortDirection::OUTPUT,
						PortKind::EXECUTION,
					),
					SubgraphPort::new(
						PortId::new(402).unwrap(),
						PortDirection::INPUT,
						PortKind::EXECUTION,
					),
					SubgraphPort::new(
						PortId::new(403).unwrap(),
						PortDirection::OUTPUT,
						PortKind::DATA,
					)
					.with_type_reference(TypeReference::new(boundary_type).unwrap()),
					SubgraphPort::new(
						PortId::new(404).unwrap(),
						PortDirection::INPUT,
						PortKind::DATA,
					)
					.with_type_reference(TypeReference::new(boundary_type).unwrap()),
				],
			)
			.unwrap(),
		)
		.unwrap();

	builder.build().unwrap()
}

#[test]
fn compiles_typed_subgraph_boundaries_into_traceable_ir_mappings() {
	let mut registry = PluginRegistry::new();
	BackendDslPlugin::register(&mut registry).unwrap();
	let result = compile(&typed_data_subgraph_document("HttpRequest"), &registry);
	assert!(!result.has_errors(), "{:#?}", result.diagnostics());

	let subgraph = &result.ir().unwrap().subgraphs()[0];
	assert_eq!(subgraph.inputs().len(), 2);
	assert_eq!(subgraph.outputs().len(), 2);
	let data_input = subgraph
		.inputs()
		.iter()
		.find(|boundary| boundary.port.0 == 403)
		.expect("typed input boundary should be lowered");
	assert_eq!(data_input.kind, krunt_ir::SubgraphBoundaryKind::DATA);
	assert_eq!(data_input.type_id.as_ref().unwrap().as_str(), "HttpRequest");
	let data_output = subgraph
		.outputs()
		.iter()
		.find(|boundary| boundary.port.0 == 404)
		.expect("typed output boundary should be lowered");
	assert_eq!(data_output.kind, krunt_ir::SubgraphBoundaryKind::DATA);
	assert_eq!(
		data_output.type_id.as_ref().unwrap().as_str(),
		"HttpRequest"
	);
	let invocation = &result.ir().unwrap().subgraph_invocations()[0];
	assert_eq!(invocation.target.0, 40);
	assert_eq!(invocation.inputs.len(), 1);
	assert_eq!(invocation.outputs.len(), 1);
	assert_eq!(invocation.inputs[0].port.0, 23);
	assert_eq!(invocation.inputs[0].boundary.0, 403);
	assert_eq!(invocation.outputs[0].port.0, 24);
	assert_eq!(invocation.outputs[0].boundary.0, 404);
}

#[test]
fn rejects_mismatched_typed_subgraph_boundary_data() {
	let mut registry = PluginRegistry::new();
	BackendDslPlugin::register(&mut registry).unwrap();

	let result = compile(&typed_data_subgraph_document("String"), &registry);
	assert!(result.has_errors());
	assert!(result
		.diagnostics()
		.as_slice()
		.iter()
		.any(|diagnostic| diagnostic.code().as_str() == "TYPE.SUBGRAPH_BINDING_MISMATCH"));
}
