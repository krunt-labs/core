//! Canonical, validated, deterministic IR for Krunt.
//!
//! This crate deliberately knows nothing about HTTP, NestJS, TypeScript, or
//! any other target. It represents the result of semantic lowering in a form
//! that multiple generators can consume.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Attribute written by the compiler when a semantic contract explicitly
/// guarantees that an operation is pure.
pub const IR_PURITY_ATTRIBUTE: &str = "krunt.ir.purity";
pub const IR_PURE_VALUE: &str = "PURE";

/// Attribute written by a semantic plugin when an operation has a proven,
/// target-neutral constant-folding rule.
pub const IR_CONSTANT_FOLD_ATTRIBUTE: &str = "krunt.ir.constant_fold";
pub const IR_IDENTITY_FOLD_VALUE: &str = "IDENTITY";

/// Stable identifier of a graph node in the user's source document.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct GraphNodeId(pub u64);

/// Stable identifier of a graph port in the user's source document.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct GraphPortId(pub u64);

/// Stable identifier of a graph edge in the user's source document.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct GraphEdgeId(pub u64);

/// Stable identifier of a source subgraph.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct GraphSubgraphId(pub u64);

/// Stable identifier of an IR node.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct IrNodeId(pub u32);

/// A source element that can explain an IR construct or diagnostic.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id")]
pub enum GraphElementId {
	NODE(GraphNodeId),
	PORT(GraphPortId),
	EDGE(GraphEdgeId),
}

/// A resolved type identity supplied by the type system.
///
/// The IR does not infer or interpret types. It only refuses an empty type
/// identity, because an executable IR must not contain an unresolved type.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct TypeId(String);

impl TypeId {
	pub fn new(value: impl Into<String>) -> Result<Self, BuildError> {
		let value = value.into();
		if value.trim().is_empty() {
			return Err(BuildError::EmptyTypeId);
		}
		Ok(Self(value))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// A stable semantic operation name supplied by a plugin during lowering.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct OperationId(String);

impl OperationId {
	pub fn new(value: impl Into<String>) -> Result<Self, BuildError> {
		let value = value.into();
		if value.trim().is_empty() {
			return Err(BuildError::EmptyOperationId);
		}
		Ok(Self(value))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Mapping from one IR node back to source graph elements.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SourceMap {
	pub primary: GraphElementId,
	pub related: Vec<GraphElementId>,
}

impl SourceMap {
	pub fn node(node_id: GraphNodeId) -> Self {
		Self {
			primary: GraphElementId::NODE(node_id),
			related: Vec::new(),
		}
	}

	pub fn with_related(mut self, related: impl IntoIterator<Item = GraphElementId>) -> Self {
		self.related.extend(related);
		self.related.sort();
		self.related.dedup();
		self.related.retain(|id| *id != self.primary);
		self
	}
}

/// Whether an operation is synchronous or produces an asynchronous value.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum AsyncKind {
	SYNC,
	ASYNC,
}

/// A target-neutral compile-time value.
#[allow(non_camel_case_types)]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum ConstantValue {
	BOOLEAN(bool),
	INTEGER(i64),
	STRING(String),
	NULL,
}

impl ConstantValue {
	pub fn type_reference(&self) -> &'static str {
		match self {
			Self::BOOLEAN(_) => "Boolean",
			Self::INTEGER(_) => "Integer",
			Self::STRING(_) => "String",
			Self::NULL => "Null",
		}
	}

	pub fn as_boolean(&self) -> Option<bool> {
		match self {
			Self::BOOLEAN(value) => Some(*value),
			_ => None,
		}
	}
}

/// A resolved observable effect of an operation.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct EffectId(String);

impl EffectId {
	pub fn new(value: impl Into<String>) -> Result<Self, BuildError> {
		let value = value.into();
		if value.trim().is_empty() {
			return Err(BuildError::EmptyEffectId);
		}
		Ok(Self(value))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Domain-neutral operation kinds for the initial canonical IR.
#[allow(non_camel_case_types)]
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum IROp {
	CONSTANT { value: ConstantValue },
	DECLARATION { name: OperationId },
	ENTRY { name: OperationId },
	OPERATION { name: OperationId },
	BRANCH,
	TRY_CATCH,
	MERGE,
	LOOP,
	SUBGRAPH { id: GraphSubgraphId },
	RETURN,
}

/// A reference to one input or output slot on an IR node.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct PortRef {
	pub node: IrNodeId,
	pub index: u16,
}

/// An immutable operation in the canonical IR graph.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IRNode {
	pub id: IrNodeId,
	pub op: IROp,
	pub input_types: Vec<TypeId>,
	pub output_types: Vec<TypeId>,
	pub async_kind: AsyncKind,
	pub effects: Vec<EffectId>,
	pub attributes: BTreeMap<String, String>,
	pub returns: bool,
	pub source: SourceMap,
}

/// A control-flow relationship between two IR operations.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ControlEdge {
	pub from: PortRef,
	pub to: PortRef,
}

/// A typed value relationship between an output and an input slot.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct DataEdge {
	pub from: PortRef,
	pub to: PortRef,
}

/// The semantic kind of a reusable subgraph boundary.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum SubgraphBoundaryKind {
	EXECUTION,
	DATA,
}

/// A source subgraph boundary connected to an operation inside its body.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct IRSubgraphBoundary {
	pub port: GraphPortId,
	pub target: PortRef,
	pub kind: SubgraphBoundaryKind,
	pub type_id: Option<TypeId>,
}

/// A typed argument binding between a subgraph invocation and its formal boundary.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct IRSubgraphBinding {
	pub port: GraphPortId,
	pub invocation_port: PortRef,
	pub boundary: GraphPortId,
	pub type_id: TypeId,
}

/// Typed call-site argument bindings for one reusable subgraph invocation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IRSubgraphInvocation {
	pub node: GraphNodeId,
	pub ir_node: IrNodeId,
	pub target: GraphSubgraphId,
	pub inputs: Vec<IRSubgraphBinding>,
	pub outputs: Vec<IRSubgraphBinding>,
}

/// A reusable, non-recursive executable subgraph definition.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IRSubgraph {
	pub id: GraphSubgraphId,
	pub nodes: Vec<IrNodeId>,
	pub inputs: Vec<IRSubgraphBoundary>,
	pub outputs: Vec<IRSubgraphBoundary>,
}

impl IRSubgraph {
	pub fn id(&self) -> GraphSubgraphId {
		self.id
	}

	pub fn nodes(&self) -> &[IrNodeId] {
		&self.nodes
	}

	pub fn inputs(&self) -> &[IRSubgraphBoundary] {
		&self.inputs
	}

	pub fn outputs(&self) -> &[IRSubgraphBoundary] {
		&self.outputs
	}
}

/// The validated immutable IR consumed by compiler passes and generators.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IRGraph {
	version: u32,
	nodes: Vec<IRNode>,
	control_edges: Vec<ControlEdge>,
	data_edges: Vec<DataEdge>,
	subgraphs: Vec<IRSubgraph>,
	subgraph_invocations: Vec<IRSubgraphInvocation>,
}

impl IRGraph {
	pub const CURRENT_VERSION: u32 = 4;
	pub const MIN_SUPPORTED_VERSION: u32 = 3;

	pub fn node(&self, id: IrNodeId) -> Option<&IRNode> {
		self.nodes
			.binary_search_by_key(&id, |node| node.id)
			.ok()
			.map(|i| &self.nodes[i])
	}

	pub fn version(&self) -> u32 {
		self.version
	}

	pub fn nodes(&self) -> &[IRNode] {
		&self.nodes
	}

	pub fn control_edges(&self) -> &[ControlEdge] {
		&self.control_edges
	}

	pub fn data_edges(&self) -> &[DataEdge] {
		&self.data_edges
	}

	pub fn subgraphs(&self) -> &[IRSubgraph] {
		&self.subgraphs
	}

	pub fn subgraph_invocations(&self) -> &[IRSubgraphInvocation] {
		&self.subgraph_invocations
	}

	/// Parse and validate a serialized IR graph, applying supported migrations.
	pub fn from_json(input: &str) -> Result<Self, IRLoadError> {
		Ok(Self::from_json_with_migrations(input)?.graph)
	}

	/// Parse a serialized IR graph and report every compatibility migration.
	pub fn from_json_with_migrations(input: &str) -> Result<LoadedIRGraph, IRLoadError> {
		let mut value: serde_json::Value = serde_json::from_str(input)
			.map_err(|error| IRLoadError::INVALID_JSON(error.to_string()))?;
		let object = value.as_object_mut().ok_or(IRLoadError::MISSING_VERSION)?;
		let version = object
			.get("version")
			.and_then(serde_json::Value::as_u64)
			.and_then(|value| u32::try_from(value).ok())
			.ok_or(IRLoadError::MISSING_VERSION)?;
		if !(Self::MIN_SUPPORTED_VERSION..=Self::CURRENT_VERSION).contains(&version) {
			return Err(IRLoadError::UNSUPPORTED_VERSION {
				found: version,
				current: Self::CURRENT_VERSION,
			});
		}

		let mut migrations = Vec::new();
		if version < Self::CURRENT_VERSION {
			if version == 3 {
				object.insert(
					"subgraph_invocations".to_string(),
					serde_json::Value::Array(Vec::new()),
				);
			}
			object.insert(
				"version".to_string(),
				serde_json::Value::from(Self::CURRENT_VERSION),
			);
			migrations.push(IRMigration {
				from_version: version,
				to_version: Self::CURRENT_VERSION,
			});
		}

		let graph: Self = serde_json::from_value(value)
			.map_err(|error| IRLoadError::INVALID_JSON(error.to_string()))?;
		let graph = IRBuilder::from_graph(graph).map_err(IRLoadError::INVALID_GRAPH)?;
		Ok(LoadedIRGraph { graph, migrations })
	}
}

/// One deterministic compatibility migration applied while loading IR.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IRMigration {
	from_version: u32,
	to_version: u32,
}

impl IRMigration {
	pub fn from_version(&self) -> u32 {
		self.from_version
	}

	pub fn to_version(&self) -> u32 {
		self.to_version
	}
}

/// A validated IR graph and the migrations used to load it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoadedIRGraph {
	graph: IRGraph,
	migrations: Vec<IRMigration>,
}

impl LoadedIRGraph {
	pub fn graph(&self) -> &IRGraph {
		&self.graph
	}

	pub fn into_graph(self) -> IRGraph {
		self.graph
	}

	pub fn migrations(&self) -> &[IRMigration] {
		&self.migrations
	}
}

/// Errors raised while loading or migrating serialized IR.
#[allow(non_camel_case_types)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IRLoadError {
	INVALID_JSON(String),
	MISSING_VERSION,
	UNSUPPORTED_VERSION { found: u32, current: u32 },
	INVALID_GRAPH(BuildError),
}

impl fmt::Display for IRLoadError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(formatter, "{self:?}")
	}
}

impl std::error::Error for IRLoadError {}

/// Errors raised while constructing an IR graph.
#[allow(non_camel_case_types)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BuildError {
	INVALID_CONSTANT_NODE(IrNodeId),
	SUBGRAPH_INLINING_NODE_ID_EXHAUSTED,
	DuplicateNode(IrNodeId),
	DuplicateSubgraph(GraphSubgraphId),
	MissingNode(IrNodeId),
	MissingSubgraphNode {
		subgraph: GraphSubgraphId,
		node: IrNodeId,
	},
	DuplicateControlEdge(ControlEdge),
	DuplicateDataEdge(DataEdge),
	InvalidOutputPort(PortRef),
	InvalidInputPort(PortRef),
	MissingSubgraphBoundaryType(GraphPortId),
	MISSING_SUBGRAPH_TARGET(GraphSubgraphId),
	DUPLICATE_SUBGRAPH_INVOCATION(IrNodeId),
	INVALID_SUBGRAPH_BINDING {
		invocation: IrNodeId,
		port: GraphPortId,
	},
	MISSING_SUBGRAPH_INVOCATION_BINDING {
		invocation: IrNodeId,
		boundary: GraphPortId,
	},
	TypeMismatch {
		from: TypeId,
		to: TypeId,
		edge: DataEdge,
	},
	EmptyTypeId,
	EmptyOperationId,
	EmptyEffectId,
	MissingSourceMap(IrNodeId),
}

impl fmt::Display for BuildError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{self:?}")
	}
}

impl std::error::Error for BuildError {}

/// Mutable validation boundary. `build` consumes it and returns an immutable
/// `IRGraph`, so later compiler passes cannot mutate a graph behind one
/// another's back.
#[derive(Default)]
pub struct IRBuilder {
	nodes: BTreeMap<IrNodeId, IRNode>,
	control_edges: Vec<ControlEdge>,
	data_edges: Vec<DataEdge>,
	subgraphs: BTreeMap<GraphSubgraphId, IRSubgraph>,
	subgraph_invocations: Vec<IRSubgraphInvocation>,
}

impl IRBuilder {
	pub fn new() -> Self {
		Self::default()
	}

	fn from_graph(graph: IRGraph) -> Result<IRGraph, BuildError> {
		let mut builder = Self::new();
		for node in graph.nodes {
			builder.add_node(node)?;
		}
		for edge in graph.control_edges {
			builder.add_control_edge(edge)?;
		}
		for edge in graph.data_edges {
			builder.add_data_edge(edge)?;
		}
		for subgraph in graph.subgraphs {
			builder.add_subgraph(subgraph)?;
		}
		for invocation in graph.subgraph_invocations {
			builder.add_subgraph_invocation(invocation)?;
		}
		builder.build()
	}

	pub fn add_node(&mut self, node: IRNode) -> Result<(), BuildError> {
		if self.nodes.contains_key(&node.id) {
			return Err(BuildError::DuplicateNode(node.id));
		}
		self.nodes.insert(node.id, node);
		Ok(())
	}

	pub fn add_subgraph(&mut self, mut subgraph: IRSubgraph) -> Result<(), BuildError> {
		if self.subgraphs.contains_key(&subgraph.id) {
			return Err(BuildError::DuplicateSubgraph(subgraph.id));
		}
		subgraph.nodes.sort();
		subgraph.inputs.sort_by_key(|boundary| boundary.port);
		subgraph.outputs.sort_by_key(|boundary| boundary.port);
		self.subgraphs.insert(subgraph.id, subgraph);
		Ok(())
	}

	pub fn add_subgraph_invocation(
		&mut self,
		mut invocation: IRSubgraphInvocation,
	) -> Result<(), BuildError> {
		invocation.inputs.sort_by_key(|binding| binding.port);
		invocation.outputs.sort_by_key(|binding| binding.port);
		self.subgraph_invocations.push(invocation);
		Ok(())
	}

	pub fn add_control_edge(&mut self, edge: ControlEdge) -> Result<(), BuildError> {
		if self.control_edges.contains(&edge) {
			return Err(BuildError::DuplicateControlEdge(edge));
		}
		self.control_edges.push(edge);
		Ok(())
	}

	pub fn add_data_edge(&mut self, edge: DataEdge) -> Result<(), BuildError> {
		if self.data_edges.contains(&edge) {
			return Err(BuildError::DuplicateDataEdge(edge));
		}
		self.data_edges.push(edge);
		Ok(())
	}

	pub fn build(mut self) -> Result<IRGraph, BuildError> {
		for node in self.nodes.values() {
			if let IROp::CONSTANT { value } = &node.op {
				let valid_shape = node.input_types.is_empty()
					&& node.output_types.len() == 1
					&& node.output_types[0].as_str() == value.type_reference()
					&& node.async_kind == AsyncKind::SYNC
					&& node.effects.is_empty()
					&& !node.returns;
				if !valid_shape {
					return Err(BuildError::INVALID_CONSTANT_NODE(node.id));
				}
			}
		}
		for subgraph in self.subgraphs.values() {
			for node in &subgraph.nodes {
				if !self.nodes.contains_key(node) {
					return Err(BuildError::MissingSubgraphNode {
						subgraph: subgraph.id,
						node: *node,
					});
				}
			}
			for boundary in &subgraph.inputs {
				self.validate_subgraph_boundary(boundary)?;
			}
			for boundary in &subgraph.outputs {
				self.validate_subgraph_boundary(boundary)?;
			}
		}
		for node in self.nodes.values() {
			if let IROp::SUBGRAPH { id } = &node.op {
				if !self.subgraphs.contains_key(id) {
					return Err(BuildError::MISSING_SUBGRAPH_TARGET(*id));
				}
			}
		}
		let mut invocation_nodes = BTreeMap::new();
		for invocation in &self.subgraph_invocations {
			if invocation_nodes.insert(invocation.ir_node, ()).is_some() {
				return Err(BuildError::DUPLICATE_SUBGRAPH_INVOCATION(
					invocation.ir_node,
				));
			}
			self.validate_subgraph_invocation(invocation)?;
		}
		for edge in &self.control_edges {
			self.require_node(edge.from.node)?;
			self.require_node(edge.to.node)?;
		}

		for edge in &self.data_edges {
			let from = self.require_node(edge.from.node)?;
			let to = self.require_node(edge.to.node)?;
			let from_type = from
				.output_types
				.get(usize::from(edge.from.index))
				.ok_or(BuildError::InvalidOutputPort(edge.from))?;
			let to_type = to
				.input_types
				.get(usize::from(edge.to.index))
				.ok_or(BuildError::InvalidInputPort(edge.to))?;
			if to_type.as_str() != "ANY" && from_type != to_type {
				return Err(BuildError::TypeMismatch {
					from: from_type.clone(),
					to: to_type.clone(),
					edge: *edge,
				});
			}
		}

		self.control_edges.sort();
		self.data_edges.sort();
		self.subgraph_invocations
			.sort_by_key(|invocation| (invocation.ir_node, invocation.node, invocation.target));

		Ok(IRGraph {
			version: IRGraph::CURRENT_VERSION,
			nodes: self.nodes.into_values().collect(),
			control_edges: self.control_edges,
			data_edges: self.data_edges,
			subgraphs: self.subgraphs.into_values().collect(),
			subgraph_invocations: self.subgraph_invocations,
		})
	}

	fn require_node(&self, id: IrNodeId) -> Result<&IRNode, BuildError> {
		self.nodes.get(&id).ok_or(BuildError::MissingNode(id))
	}

	fn validate_subgraph_boundary(&self, boundary: &IRSubgraphBoundary) -> Result<(), BuildError> {
		self.require_node(boundary.target.node)?;
		if boundary.kind == SubgraphBoundaryKind::DATA && boundary.type_id.is_none() {
			return Err(BuildError::MissingSubgraphBoundaryType(boundary.port));
		}
		Ok(())
	}

	fn validate_subgraph_invocation(
		&self,
		invocation: &IRSubgraphInvocation,
	) -> Result<(), BuildError> {
		let node = self.require_node(invocation.ir_node)?;
		let target = self
			.subgraphs
			.get(&invocation.target)
			.ok_or(BuildError::MISSING_SUBGRAPH_TARGET(invocation.target))?;
		if !matches!(node.op, IROp::SUBGRAPH { id } if id == invocation.target) {
			return Err(BuildError::INVALID_SUBGRAPH_BINDING {
				invocation: invocation.ir_node,
				port: GraphPortId(0),
			});
		}
		let mut seen_ports = BTreeMap::new();
		let mut seen_boundaries = BTreeMap::new();
		for (bindings, boundaries, types, is_input) in [
			(&invocation.inputs, &target.inputs, &node.input_types, true),
			(
				&invocation.outputs,
				&target.outputs,
				&node.output_types,
				false,
			),
		] {
			for binding in bindings {
				if binding.invocation_port.node != invocation.ir_node {
					return Err(BuildError::INVALID_SUBGRAPH_BINDING {
						invocation: invocation.ir_node,
						port: binding.port,
					});
				}
				if types
					.get(usize::from(binding.invocation_port.index))
					.is_none_or(|type_id| type_id.as_str() != "ANY" && type_id != &binding.type_id)
				{
					return Err(BuildError::INVALID_SUBGRAPH_BINDING {
						invocation: invocation.ir_node,
						port: binding.port,
					});
				}
				let Some(boundary) = boundaries.iter().find(|boundary| {
					boundary.port == binding.boundary && boundary.kind == SubgraphBoundaryKind::DATA
				}) else {
					return Err(BuildError::INVALID_SUBGRAPH_BINDING {
						invocation: invocation.ir_node,
						port: binding.port,
					});
				};
				if boundary.type_id.as_ref() != Some(&binding.type_id)
					|| !seen_ports.insert(binding.port, ()).is_none()
					|| !seen_boundaries.insert(binding.boundary, ()).is_none()
				{
					return Err(BuildError::INVALID_SUBGRAPH_BINDING {
						invocation: invocation.ir_node,
						port: binding.port,
					});
				}
				let _ = is_input;
			}
			for boundary in boundaries {
				if boundary.kind == SubgraphBoundaryKind::DATA
					&& !bindings
						.iter()
						.any(|binding| binding.boundary == boundary.port)
				{
					return Err(BuildError::MISSING_SUBGRAPH_INVOCATION_BINDING {
						invocation: invocation.ir_node,
						boundary: boundary.port,
					});
				}
			}
		}
		Ok(())
	}
}

/// Report from deterministic IR reachability elimination.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OptimizationReport {
	removed_nodes: Vec<IrNodeId>,
}

/// Report from deterministic pure-dependency pruning.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct DependencyPruningReport {
	removed_nodes: Vec<IrNodeId>,
}

/// Report from deterministic, conservative subgraph inlining.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SubgraphInliningReport {
	inlined_invocations: Vec<IrNodeId>,
}

impl SubgraphInliningReport {
	pub fn inlined_invocations(&self) -> &[IrNodeId] {
		&self.inlined_invocations
	}
}

/// Report from deterministic constant-control-flow folding.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ConstantFoldReport {
	folded_nodes: Vec<IrNodeId>,
}

impl ConstantFoldReport {
	pub fn folded_nodes(&self) -> &[IrNodeId] {
		&self.folded_nodes
	}
}

/// Fold proven constant control flow and pure identity operations.
///
/// Control flow is folded only from explicit `CONSTANT(Boolean)` data
/// producers. Operations are folded only when a semantic plugin has declared
/// both the universal `PURE` guarantee and a supported constant-fold rule. The
/// first operation rule is `IDENTITY`: a constant data input can bypass the
/// operation while control and data edges are rewired. Subgraph members and
/// boundary targets remain protected. The returned graph remains validated and
/// deterministic; callers may run `eliminate_unreachable_nodes` afterward to
/// remove unused constants and dead branches.
pub fn fold_constant_control_flow(
	mut graph: IRGraph,
) -> Result<(IRGraph, ConstantFoldReport), BuildError> {
	let mut folded_nodes = Vec::new();

	loop {
		if let Some((operation_node, constant_edge)) = find_foldable_identity_operation(&graph) {
			fold_constant_identity_operation(&mut graph, operation_node, constant_edge)?;
			folded_nodes.push(operation_node);
			continue;
		}
		let Some((control_node, constant_node, condition)) = find_foldable_control_node(&graph)
		else {
			break;
		};
		let selected_index = if condition { 0 } else { 1 };
		let selected_targets: Vec<_> = graph
			.control_edges
			.iter()
			.filter(|edge| edge.from.node == control_node && edge.from.index == selected_index)
			.map(|edge| edge.to)
			.collect();
		if selected_targets
			.iter()
			.any(|target| target.node == control_node)
		{
			break;
		}

		let incoming_edges: Vec<_> = graph
			.control_edges
			.iter()
			.filter(|edge| edge.to.node == control_node)
			.map(|edge| edge.from)
			.collect();
		let folded_source = graph
			.node(control_node)
			.expect("foldable control node exists")
			.source
			.primary;
		let constant_source = graph
			.node(constant_node)
			.expect("foldable constant node exists")
			.source
			.primary;

		let mut builder = IRBuilder::new();
		for node in &graph.nodes {
			if node.id == control_node {
				continue;
			}
			let mut node = node.clone();
			if selected_targets.iter().any(|target| target.node == node.id) {
				node.source = node
					.source
					.clone()
					.with_related([folded_source, constant_source]);
			}
			builder.add_node(node)?;
		}

		for edge in &graph.control_edges {
			if edge.from.node == control_node || edge.to.node == control_node {
				continue;
			}
			builder.add_control_edge(*edge)?;
		}
		for incoming in incoming_edges {
			for target in &selected_targets {
				builder.add_control_edge(ControlEdge {
					from: incoming,
					to: *target,
				})?;
			}
		}
		for edge in &graph.data_edges {
			if edge.from.node != control_node && edge.to.node != control_node {
				builder.add_data_edge(*edge)?;
			}
		}
		for subgraph in &graph.subgraphs {
			builder.add_subgraph(subgraph.clone())?;
		}
		for invocation in &graph.subgraph_invocations {
			builder.add_subgraph_invocation(invocation.clone())?;
		}

		graph = builder.build()?;
		folded_nodes.push(control_node);
	}

	Ok((graph, ConstantFoldReport { folded_nodes }))
}

fn find_foldable_identity_operation(graph: &IRGraph) -> Option<(IrNodeId, DataEdge)> {
	let subgraph_nodes: BTreeSet<_> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| subgraph.nodes.iter().copied())
		.collect();
	let boundary_targets: BTreeSet<_> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| {
			subgraph
				.inputs
				.iter()
				.chain(subgraph.outputs.iter())
				.map(|boundary| boundary.target.node)
		})
		.collect();

	for node in &graph.nodes {
		if subgraph_nodes.contains(&node.id)
			|| !matches!(node.op, IROp::OPERATION { .. })
			|| node.input_types.len() != 1
			|| node.output_types.len() != 1
			|| node.input_types[0] != node.output_types[0]
			|| node.async_kind != AsyncKind::SYNC
			|| !node.effects.is_empty()
			|| node.returns
			|| boundary_targets.contains(&node.id)
			|| node
				.attributes
				.get(IR_PURITY_ATTRIBUTE)
				.is_none_or(|value| value != IR_PURE_VALUE)
			|| node
				.attributes
				.get(IR_CONSTANT_FOLD_ATTRIBUTE)
				.is_none_or(|value| value != IR_IDENTITY_FOLD_VALUE)
		{
			continue;
		}
		let input_edges: Vec<_> = graph
			.data_edges
			.iter()
			.filter(|edge| edge.to.node == node.id)
			.copied()
			.collect();
		if input_edges.len() != 1 || input_edges[0].to.index != 0 {
			continue;
		}
		let constant_edge = input_edges[0];
		if !matches!(
			graph.node(constant_edge.from.node).map(|node| &node.op),
			Some(IROp::CONSTANT { .. })
		) || !graph
			.data_edges
			.iter()
			.any(|edge| edge.from.node == node.id)
			|| graph
				.data_edges
				.iter()
				.any(|edge| edge.from.node == node.id && edge.to.node == node.id)
			|| graph
				.control_edges
				.iter()
				.any(|edge| edge.from.node == node.id && edge.to.node == node.id)
		{
			continue;
		}
		return Some((node.id, constant_edge));
	}
	None
}

fn fold_constant_identity_operation(
	graph: &mut IRGraph,
	operation_node: IrNodeId,
	constant_edge: DataEdge,
) -> Result<(), BuildError> {
	let incoming_control: Vec<_> = graph
		.control_edges
		.iter()
		.filter(|edge| edge.to.node == operation_node)
		.copied()
		.collect();
	let outgoing_control: Vec<_> = graph
		.control_edges
		.iter()
		.filter(|edge| edge.from.node == operation_node)
		.copied()
		.collect();
	let outgoing_data: Vec<_> = graph
		.data_edges
		.iter()
		.filter(|edge| edge.from.node == operation_node)
		.copied()
		.collect();
	let folded_source = graph
		.node(operation_node)
		.expect("foldable identity operation exists")
		.source
		.primary;
	let constant_source = graph
		.node(constant_edge.from.node)
		.expect("identity input constant exists")
		.source
		.primary;
	let related_targets: BTreeSet<_> = outgoing_control
		.iter()
		.map(|edge| edge.to.node)
		.chain(outgoing_data.iter().map(|edge| edge.to.node))
		.collect();

	let mut builder = IRBuilder::new();
	for node in &graph.nodes {
		if node.id == operation_node {
			continue;
		}
		let mut node = node.clone();
		if related_targets.contains(&node.id) {
			node.source = node
				.source
				.clone()
				.with_related([folded_source, constant_source]);
		}
		builder.add_node(node)?;
	}
	for edge in &graph.control_edges {
		if edge.from.node == operation_node || edge.to.node == operation_node {
			continue;
		}
		builder.add_control_edge(*edge)?;
	}
	for incoming in &incoming_control {
		for outgoing in &outgoing_control {
			builder.add_control_edge(ControlEdge {
				from: incoming.from,
				to: outgoing.to,
			})?;
		}
	}
	for edge in &graph.data_edges {
		if edge.to.node == operation_node {
			continue;
		}
		if edge.from.node == operation_node {
			builder.add_data_edge(DataEdge {
				from: constant_edge.from,
				to: edge.to,
			})?;
		} else {
			builder.add_data_edge(*edge)?;
		}
	}
	for subgraph in &graph.subgraphs {
		builder.add_subgraph(subgraph.clone())?;
	}
	for invocation in &graph.subgraph_invocations {
		builder.add_subgraph_invocation(invocation.clone())?;
	}
	*graph = builder.build()?;
	Ok(())
}

fn find_foldable_control_node(graph: &IRGraph) -> Option<(IrNodeId, IrNodeId, bool)> {
	let subgraph_nodes: BTreeMap<_, _> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| subgraph.nodes.iter().copied().map(|node| (node, ())))
		.collect();
	for node in &graph.nodes {
		if subgraph_nodes.contains_key(&node.id) || !matches!(node.op, IROp::BRANCH | IROp::LOOP) {
			continue;
		}
		let Some(edge) = graph
			.data_edges
			.iter()
			.find(|edge| edge.to.node == node.id && edge.to.index == 0)
		else {
			continue;
		};
		let Some(constant) = graph.node(edge.from.node) else {
			continue;
		};
		let IROp::CONSTANT { value } = &constant.op else {
			continue;
		};
		let Some(condition) = value.as_boolean() else {
			continue;
		};
		return Some((node.id, constant.id, condition));
	}
	None
}

impl OptimizationReport {
	pub fn removed_nodes(&self) -> &[IrNodeId] {
		&self.removed_nodes
	}
}

impl DependencyPruningReport {
	pub fn removed_nodes(&self) -> &[IrNodeId] {
		&self.removed_nodes
	}
}

/// Inline safe leaf subgraph calls while retaining source and boundary
/// traceability.
///
/// The first inlining slice is deliberately conservative. It only considers a
/// top-level call to a non-recursive leaf subgraph with one execution input and
/// one execution output. Typed data boundaries are supported through the
/// invocation's explicit bindings. Calls with nested subgraph calls, multiple
/// execution boundaries, ambiguous data edges, or recursion are left intact.
/// Every successful rewrite is rebuilt through `IRBuilder`, so the result is
/// validated and deterministic.
pub fn inline_non_recursive_subgraphs(
	mut graph: IRGraph,
) -> Result<(IRGraph, SubgraphInliningReport), BuildError> {
	let mut inlined_invocations = Vec::new();
	while let Some(candidate) = find_inline_candidate(&graph) {
		inline_subgraph_invocation(&mut graph, &candidate)?;
		inlined_invocations.push(candidate.invocation.ir_node);
	}

	Ok((
		graph,
		SubgraphInliningReport {
			inlined_invocations,
		},
	))
}

#[derive(Clone)]
struct SubgraphInliningCandidate {
	invocation: IRSubgraphInvocation,
	subgraph: IRSubgraph,
}

fn find_inline_candidate(graph: &IRGraph) -> Option<SubgraphInliningCandidate> {
	let subgraph_members: BTreeMap<_, _> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| {
			subgraph
				.nodes
				.iter()
				.copied()
				.map(move |node| (node, subgraph.id))
		})
		.collect();
	let invocations: BTreeMap<_, _> = graph
		.subgraph_invocations
		.iter()
		.map(|invocation| (invocation.ir_node, invocation))
		.collect();

	for node in &graph.nodes {
		let IROp::SUBGRAPH { id: target } = node.op else {
			continue;
		};
		if subgraph_members.contains_key(&node.id) {
			continue;
		}
		let Some(subgraph) = graph
			.subgraphs
			.iter()
			.find(|subgraph| subgraph.id == target)
		else {
			continue;
		};
		let invocation = invocations
			.get(&node.id)
			.map(|invocation| (*invocation).clone())
			.unwrap_or(IRSubgraphInvocation {
				node: match node.source.primary {
					GraphElementId::NODE(node) => node,
					_ => GraphNodeId(0),
				},
				ir_node: node.id,
				target,
				inputs: Vec::new(),
				outputs: Vec::new(),
			});
		if invocation.target != target
			|| !has_single_execution_boundary(subgraph)
			|| subgraph
				.nodes
				.iter()
				.filter_map(|id| graph.node(*id))
				.any(|body_node| matches!(body_node.op, IROp::SUBGRAPH { .. }))
			|| subgraph_is_recursive(graph, target)
			|| subgraph.nodes.iter().any(|id| {
				graph
					.subgraphs
					.iter()
					.filter(|other| other.id != target)
					.any(|other| other.nodes.contains(id))
			}) {
			continue;
		}
		if !has_only_internal_body_edges(graph, subgraph)
			|| !has_supported_data_bindings(graph, node.id, subgraph, &invocation)
		{
			continue;
		}

		return Some(SubgraphInliningCandidate {
			invocation,
			subgraph: subgraph.clone(),
		});
	}

	None
}

fn has_single_execution_boundary(subgraph: &IRSubgraph) -> bool {
	subgraph
		.inputs
		.iter()
		.filter(|boundary| boundary.kind == SubgraphBoundaryKind::EXECUTION)
		.count()
		== 1 && subgraph
		.outputs
		.iter()
		.filter(|boundary| boundary.kind == SubgraphBoundaryKind::EXECUTION)
		.count()
		== 1
}

fn subgraph_is_recursive(graph: &IRGraph, root: GraphSubgraphId) -> bool {
	fn visit(
		graph: &IRGraph,
		current: GraphSubgraphId,
		visiting: &mut BTreeSet<GraphSubgraphId>,
		visited: &mut BTreeSet<GraphSubgraphId>,
	) -> bool {
		if !visiting.insert(current) {
			return true;
		}
		let Some(subgraph) = graph
			.subgraphs
			.iter()
			.find(|subgraph| subgraph.id == current)
		else {
			visiting.remove(&current);
			return false;
		};
		for child in subgraph
			.nodes
			.iter()
			.filter_map(|id| graph.node(*id))
			.filter_map(|node| match node.op {
				IROp::SUBGRAPH { id } => Some(id),
				_ => None,
			}) {
			if visiting.contains(&child)
				|| (!visited.contains(&child) && visit(graph, child, visiting, visited))
			{
				return true;
			}
		}
		visiting.remove(&current);
		visited.insert(current);
		false
	}

	visit(graph, root, &mut BTreeSet::new(), &mut BTreeSet::new())
}

fn has_only_internal_body_edges(graph: &IRGraph, subgraph: &IRSubgraph) -> bool {
	let body: BTreeSet<_> = subgraph.nodes.iter().copied().collect();
	graph.control_edges.iter().all(|edge| {
		(!body.contains(&edge.from.node) && !body.contains(&edge.to.node))
			|| (body.contains(&edge.from.node) && body.contains(&edge.to.node))
	}) && graph.data_edges.iter().all(|edge| {
		(!body.contains(&edge.from.node) && !body.contains(&edge.to.node))
			|| (body.contains(&edge.from.node) && body.contains(&edge.to.node))
	})
}

fn has_supported_data_bindings(
	graph: &IRGraph,
	invocation_node: IrNodeId,
	subgraph: &IRSubgraph,
	invocation: &IRSubgraphInvocation,
) -> bool {
	let input_ports: BTreeSet<_> = invocation
		.inputs
		.iter()
		.map(|binding| binding.invocation_port)
		.collect();
	let output_ports: BTreeSet<_> = invocation
		.outputs
		.iter()
		.map(|binding| binding.invocation_port)
		.collect();
	let input_boundaries: BTreeMap<_, _> = subgraph
		.inputs
		.iter()
		.filter(|boundary| boundary.kind == SubgraphBoundaryKind::DATA)
		.map(|boundary| (boundary.port, boundary))
		.collect();
	let output_boundaries: BTreeMap<_, _> = subgraph
		.outputs
		.iter()
		.filter(|boundary| boundary.kind == SubgraphBoundaryKind::DATA)
		.map(|boundary| (boundary.port, boundary))
		.collect();
	if invocation
		.inputs
		.iter()
		.any(|binding| !input_boundaries.contains_key(&binding.boundary))
		|| invocation
			.outputs
			.iter()
			.any(|binding| !output_boundaries.contains_key(&binding.boundary))
		|| input_boundaries.keys().any(|port| {
			!invocation
				.inputs
				.iter()
				.any(|binding| binding.boundary == *port)
		}) || output_boundaries.keys().any(|port| {
		!invocation
			.outputs
			.iter()
			.any(|binding| binding.boundary == *port)
	}) {
		return false;
	}

	graph.data_edges.iter().all(|edge| {
		if edge.to.node == invocation_node {
			input_ports.contains(&edge.to)
		} else if edge.from.node == invocation_node {
			output_ports.contains(&edge.from)
		} else {
			true
		}
	}) && !graph
		.data_edges
		.iter()
		.any(|edge| edge.from.node == invocation_node && edge.to.node == invocation_node)
		&& !graph
			.control_edges
			.iter()
			.any(|edge| edge.from.node == invocation_node && edge.to.node == invocation_node)
}

fn inline_subgraph_invocation(
	graph: &mut IRGraph,
	candidate: &SubgraphInliningCandidate,
) -> Result<(), BuildError> {
	let call_id = candidate.invocation.ir_node;
	let body_ids: BTreeSet<_> = candidate.subgraph.nodes.iter().copied().collect();
	let mut next_id = graph
		.nodes
		.iter()
		.map(|node| node.id)
		.max()
		.unwrap_or(IrNodeId(0));
	let mut clone_ids = BTreeMap::new();
	for body_id in &candidate.subgraph.nodes {
		next_id = IrNodeId(
			next_id
				.0
				.checked_add(1)
				.ok_or(BuildError::SUBGRAPH_INLINING_NODE_ID_EXHAUSTED)?,
		);
		clone_ids.insert(*body_id, next_id);
	}

	let call_source = graph
		.node(call_id)
		.expect("inlining candidate call exists")
		.source
		.clone();
	let call_sources = std::iter::once(call_source.primary)
		.chain(call_source.related.iter().copied())
		.collect::<Vec<_>>();
	let clone_port = |port: PortRef| PortRef {
		node: clone_ids[&port.node],
		index: port.index,
	};
	let execution_input = candidate
		.subgraph
		.inputs
		.iter()
		.find(|boundary| boundary.kind == SubgraphBoundaryKind::EXECUTION)
		.expect("candidate has one execution input")
		.target;
	let execution_output = candidate
		.subgraph
		.outputs
		.iter()
		.find(|boundary| boundary.kind == SubgraphBoundaryKind::EXECUTION)
		.expect("candidate has one execution output")
		.target;
	let data_inputs: BTreeMap<_, _> = candidate
		.invocation
		.inputs
		.iter()
		.filter_map(|binding| {
			candidate
				.subgraph
				.inputs
				.iter()
				.find(|boundary| boundary.port == binding.boundary)
				.map(|boundary| (binding.invocation_port, clone_port(boundary.target)))
		})
		.collect();
	let data_outputs: BTreeMap<_, _> = candidate
		.invocation
		.outputs
		.iter()
		.filter_map(|binding| {
			candidate
				.subgraph
				.outputs
				.iter()
				.find(|boundary| boundary.port == binding.boundary)
				.map(|boundary| (binding.invocation_port, clone_port(boundary.target)))
		})
		.collect();

	let mut builder = IRBuilder::new();
	let remaining_invocations: Vec<_> = graph
		.subgraph_invocations
		.iter()
		.filter(|invocation| invocation.ir_node != call_id)
		.cloned()
		.collect();
	let remaining_target_reference = graph.nodes.iter().any(|node| {
		if node.id == call_id {
			return false;
		}
		matches!(node.op, IROp::SUBGRAPH { id } if id == candidate.subgraph.id)
	}) || remaining_invocations
		.iter()
		.any(|invocation| invocation.target == candidate.subgraph.id);

	for node in &graph.nodes {
		if node.id == call_id || (!remaining_target_reference && body_ids.contains(&node.id)) {
			continue;
		}
		builder.add_node(node.clone())?;
	}
	for body_id in &candidate.subgraph.nodes {
		let mut node = graph
			.node(*body_id)
			.expect("validated subgraph member exists")
			.clone();
		node.id = clone_ids[body_id];
		node.source = node.source.with_related(call_sources.clone());
		builder.add_node(node)?;
	}

	let mut control_edges = BTreeSet::new();
	for edge in &graph.control_edges {
		if body_ids.contains(&edge.from.node) || body_ids.contains(&edge.to.node) {
			control_edges.insert(ControlEdge {
				from: clone_port(edge.from),
				to: clone_port(edge.to),
			});
		} else if edge.to.node == call_id {
			control_edges.insert(ControlEdge {
				from: edge.from,
				to: clone_port(execution_input),
			});
		} else if edge.from.node == call_id {
			control_edges.insert(ControlEdge {
				from: clone_port(execution_output),
				to: edge.to,
			});
		} else {
			control_edges.insert(*edge);
		}
	}
	for edge in control_edges {
		builder.add_control_edge(edge)?;
	}

	let mut data_edges = BTreeSet::new();
	for edge in &graph.data_edges {
		if body_ids.contains(&edge.from.node) || body_ids.contains(&edge.to.node) {
			data_edges.insert(DataEdge {
				from: clone_port(edge.from),
				to: clone_port(edge.to),
			});
		} else if edge.to.node == call_id {
			if let Some(target) = data_inputs.get(&edge.to) {
				data_edges.insert(DataEdge {
					from: edge.from,
					to: *target,
				});
			}
		} else if edge.from.node == call_id {
			if let Some(source) = data_outputs.get(&edge.from) {
				data_edges.insert(DataEdge {
					from: *source,
					to: edge.to,
				});
			}
		} else {
			data_edges.insert(*edge);
		}
	}
	for edge in data_edges {
		builder.add_data_edge(edge)?;
	}

	for subgraph in &graph.subgraphs {
		if !remaining_target_reference && subgraph.id == candidate.subgraph.id {
			continue;
		}
		builder.add_subgraph(subgraph.clone())?;
	}
	for invocation in remaining_invocations {
		builder.add_subgraph_invocation(invocation)?;
	}

	*graph = builder.build()?;
	Ok(())
}

/// Remove explicitly pure execution steps whose data outputs are unused.
///
/// The pass is deliberately narrower than general dead-code elimination. A
/// node is eligible only when its semantic contract has marked it as `PURE`,
/// its resolved effect set is empty, and it is synchronous. Control edges are
/// rewired through the removed step, while every successor receives the
/// removed node's source mapping as a related source. Effectful, asynchronous,
/// structured-control, declaration, and subgraph operations are preserved.
pub fn prune_unused_dependencies(
	mut graph: IRGraph,
) -> Result<(IRGraph, DependencyPruningReport), BuildError> {
	let mut removed_nodes = BTreeMap::new();

	while let Some(candidate) = find_prunable_dependency(&graph).cloned() {
		let incoming_control: Vec<_> = graph
			.control_edges
			.iter()
			.filter(|edge| edge.to.node == candidate.id)
			.copied()
			.collect();
		let outgoing_control: Vec<_> = graph
			.control_edges
			.iter()
			.filter(|edge| edge.from.node == candidate.id)
			.copied()
			.collect();
		let candidate_sources = std::iter::once(candidate.source.primary)
			.chain(candidate.source.related.iter().copied())
			.collect::<Vec<_>>();
		let mut builder = IRBuilder::new();

		for node in &graph.nodes {
			if node.id == candidate.id {
				continue;
			}
			let mut node = node.clone();
			if outgoing_control.iter().any(|edge| edge.to.node == node.id) {
				node.source = node.source.clone().with_related(candidate_sources.clone());
			}
			builder.add_node(node)?;
		}

		let mut control_edges = graph
			.control_edges
			.iter()
			.filter(|edge| edge.from.node != candidate.id && edge.to.node != candidate.id)
			.copied()
			.collect::<std::collections::BTreeSet<_>>();
		for incoming in &incoming_control {
			for outgoing in &outgoing_control {
				control_edges.insert(ControlEdge {
					from: incoming.from,
					to: outgoing.to,
				});
			}
		}
		for edge in control_edges {
			builder.add_control_edge(edge)?;
		}
		for edge in &graph.data_edges {
			if edge.from.node != candidate.id && edge.to.node != candidate.id {
				builder.add_data_edge(*edge)?;
			}
		}
		for subgraph in &graph.subgraphs {
			builder.add_subgraph(subgraph.clone())?;
		}
		for invocation in &graph.subgraph_invocations {
			builder.add_subgraph_invocation(invocation.clone())?;
		}

		graph = builder.build()?;
		removed_nodes.insert(candidate.id, ());
	}

	Ok((
		graph,
		DependencyPruningReport {
			removed_nodes: removed_nodes.into_keys().collect(),
		},
	))
}

fn find_prunable_dependency(graph: &IRGraph) -> Option<&IRNode> {
	let subgraph_nodes: BTreeMap<_, _> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| subgraph.nodes.iter().copied().map(|node| (node, ())))
		.collect();
	let boundary_targets: BTreeMap<_, _> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| {
			subgraph
				.inputs
				.iter()
				.chain(subgraph.outputs.iter())
				.map(|boundary| (boundary.target.node, ()))
		})
		.collect();

	graph.nodes.iter().find(|node| {
		matches!(node.op, IROp::OPERATION { .. })
			&& node.async_kind == AsyncKind::SYNC
			&& node.effects.is_empty()
			&& !node.returns
			&& node
				.attributes
				.get(IR_PURITY_ATTRIBUTE)
				.is_some_and(|value| value == IR_PURE_VALUE)
			&& !subgraph_nodes.contains_key(&node.id)
			&& !boundary_targets.contains_key(&node.id)
			&& !graph
				.data_edges
				.iter()
				.any(|edge| edge.from.node == node.id)
			&& !graph
				.control_edges
				.iter()
				.any(|edge| edge.from.node == node.id && edge.to.node == node.id)
	})
}

/// Remove IR operations that cannot contribute to an entry, return, or effect.
///
/// The pass preserves control-reachable operations and recursively preserves
/// producers of data consumed by those operations. If the graph has no ENTRY,
/// return, or effect root, it is returned unchanged because the optimizer
/// cannot establish a safe execution root. Explicit module-level declarations
/// are preserved because generators consume them independently of execution
/// reachability. Effectful and return operations remain roots even when an
/// invalid or partial IR graph has no ENTRY; optimization must not discard
/// observable behavior merely because a control root is missing.
pub fn eliminate_unreachable_nodes(
	graph: IRGraph,
) -> Result<(IRGraph, OptimizationReport), BuildError> {
	let root_nodes: Vec<_> = graph
		.nodes
		.iter()
		.filter(|node| {
			matches!(&node.op, IROp::ENTRY { .. }) || node.returns || !node.effects.is_empty()
		})
		.map(|node| node.id)
		.collect();
	if root_nodes.is_empty() {
		return Ok((
			graph,
			OptimizationReport {
				removed_nodes: Vec::new(),
			},
		));
	}

	let mut reachable = BTreeMap::new();
	let mut worklist = root_nodes;
	while let Some(node) = worklist.pop() {
		if reachable.insert(node, ()).is_some() {
			continue;
		}
		for edge in &graph.control_edges {
			if edge.from.node == node {
				worklist.push(edge.to.node);
			}
		}
		for edge in &graph.data_edges {
			if edge.to.node == node {
				worklist.push(edge.from.node);
			}
		}
	}

	let subgraph_nodes: BTreeMap<_, _> = graph
		.subgraphs
		.iter()
		.flat_map(|subgraph| subgraph.nodes.iter().copied().map(|node| (node, ())))
		.collect();
	let removed_nodes: Vec<_> = graph
		.nodes
		.iter()
		.filter(|node| {
			!reachable.contains_key(&node.id)
				&& !subgraph_nodes.contains_key(&node.id)
				&& !matches!(&node.op, IROp::DECLARATION { .. })
		})
		.map(|node| node.id)
		.collect();
	if removed_nodes.is_empty() {
		return Ok((graph, OptimizationReport { removed_nodes }));
	}

	let mut builder = IRBuilder::new();
	for node in &graph.nodes {
		if reachable.contains_key(&node.id)
			|| subgraph_nodes.contains_key(&node.id)
			|| matches!(&node.op, IROp::DECLARATION { .. })
		{
			builder.add_node(node.clone())?;
		}
	}
	for edge in &graph.control_edges {
		if (reachable.contains_key(&edge.from.node) || subgraph_nodes.contains_key(&edge.from.node))
			&& (reachable.contains_key(&edge.to.node) || subgraph_nodes.contains_key(&edge.to.node))
		{
			builder.add_control_edge(*edge)?;
		}
	}
	for edge in &graph.data_edges {
		if (reachable.contains_key(&edge.from.node) || subgraph_nodes.contains_key(&edge.from.node))
			&& (reachable.contains_key(&edge.to.node) || subgraph_nodes.contains_key(&edge.to.node))
		{
			builder.add_data_edge(*edge)?;
		}
	}
	for subgraph in &graph.subgraphs {
		builder.add_subgraph(subgraph.clone())?;
	}
	for invocation in &graph.subgraph_invocations {
		builder.add_subgraph_invocation(invocation.clone())?;
	}

	Ok((builder.build()?, OptimizationReport { removed_nodes }))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn operation(name: &str, id: u32, source: u64, inputs: &[&str], outputs: &[&str]) -> IRNode {
		IRNode {
			id: IrNodeId(id),
			op: IROp::OPERATION {
				name: OperationId::new(name).unwrap(),
			},
			input_types: inputs
				.iter()
				.map(|value| TypeId::new(*value).unwrap())
				.collect(),
			output_types: outputs
				.iter()
				.map(|value| TypeId::new(*value).unwrap())
				.collect(),
			async_kind: AsyncKind::SYNC,
			effects: Vec::new(),
			attributes: BTreeMap::new(),
			returns: false,
			source: SourceMap::node(GraphNodeId(source)),
		}
	}

	fn entry_operation(name: &str, id: u32, source: u64) -> IRNode {
		let mut node = operation(name, id, source, &[], &[]);
		node.op = IROp::ENTRY {
			name: OperationId::new(name).unwrap(),
		};
		node
	}

	fn pure_operation(name: &str, id: u32, source: u64) -> IRNode {
		let mut node = operation(name, id, source, &[], &[]);
		node.attributes
			.insert(IR_PURITY_ATTRIBUTE.to_string(), IR_PURE_VALUE.to_string());
		node
	}

	fn identity_operation(id: u32, source: u64, proven_pure: bool) -> IRNode {
		let mut node = operation("identity", id, source, &["String"], &["String"]);
		if proven_pure {
			node.attributes
				.insert(IR_PURITY_ATTRIBUTE.to_string(), IR_PURE_VALUE.to_string());
		}
		node.attributes.insert(
			IR_CONSTANT_FOLD_ATTRIBUTE.to_string(),
			IR_IDENTITY_FOLD_VALUE.to_string(),
		);
		node
	}

	fn effect_operation(name: &str, id: u32, source: u64, effect: &str) -> IRNode {
		let mut node = operation(name, id, source, &[], &[]);
		node.effects.push(EffectId::new(effect).unwrap());
		node
	}

	fn constant_operation(value: ConstantValue, id: u32, source: u64) -> IRNode {
		IRNode {
			id: IrNodeId(id),
			op: IROp::CONSTANT {
				value: value.clone(),
			},
			input_types: Vec::new(),
			output_types: vec![TypeId::new(value.type_reference()).unwrap()],
			async_kind: AsyncKind::SYNC,
			effects: Vec::new(),
			attributes: BTreeMap::new(),
			returns: false,
			source: SourceMap::node(GraphNodeId(source)),
		}
	}

	#[test]
	fn builds_a_typed_control_and_data_graph() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &["Request"]))
			.unwrap();
		builder
			.add_node(operation("query", 2, 20, &["Request"], &["User"]))
			.unwrap();
		builder
			.add_node(operation("response", 3, 30, &["User"], &[]))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();

		let graph = builder.build().unwrap();
		assert_eq!(graph.nodes().len(), 3);
		assert_eq!(graph.control_edges().len(), 2);
		assert_eq!(graph.data_edges().len(), 2);
		assert_eq!(
			graph.node(IrNodeId(2)).unwrap().source.primary,
			GraphElementId::NODE(GraphNodeId(20))
		);
	}

	#[test]
	fn rejects_dangling_control_edges() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &[]))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(99),
					index: 0,
				},
			})
			.unwrap();

		assert_eq!(builder.build(), Err(BuildError::MissingNode(IrNodeId(99))));
	}

	#[test]
	fn preserves_execution_port_identity_for_distinct_control_edges() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("branch", 1, 10, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("next", 2, 20, &[], &[]))
			.unwrap();
		for output_index in [0, 1] {
			builder
				.add_control_edge(ControlEdge {
					from: PortRef {
						node: IrNodeId(1),
						index: output_index,
					},
					to: PortRef {
						node: IrNodeId(2),
						index: 0,
					},
				})
				.unwrap();
		}

		let graph = builder.build().unwrap();
		assert_eq!(graph.control_edges().len(), 2);
		assert_eq!(graph.control_edges()[0].from.index, 0);
		assert_eq!(graph.control_edges()[1].from.index, 1);
	}

	#[test]
	fn rejects_duplicate_nodes_without_replacing_the_original() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("first", 1, 10, &[], &[]))
			.unwrap();

		assert_eq!(
			builder.add_node(operation("second", 1, 20, &[], &[])),
			Err(BuildError::DuplicateNode(IrNodeId(1)))
		);

		let graph = builder.build().unwrap();
		assert_eq!(
			graph.node(IrNodeId(1)).unwrap().source.primary,
			GraphElementId::NODE(GraphNodeId(10))
		);
	}

	#[test]
	fn rejects_invalid_data_ports() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &["Request"]))
			.unwrap();
		builder
			.add_node(operation("response", 2, 20, &[], &[]))
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 1,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();

		assert_eq!(
			builder.build(),
			Err(BuildError::InvalidOutputPort(PortRef {
				node: IrNodeId(1),
				index: 1
			}))
		);
	}

	#[test]
	fn rejects_type_mismatched_data_edges() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &["Request"]))
			.unwrap();
		builder
			.add_node(operation("response", 2, 20, &["User"], &[]))
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();

		assert!(matches!(
			builder.build(),
			Err(BuildError::TypeMismatch { .. })
		));
	}

	#[test]
	fn accepts_concrete_values_for_any_data_inputs() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &["Request"]))
			.unwrap();
		builder
			.add_node(operation("response", 2, 20, &["ANY"], &[]))
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();

		assert!(builder.build().is_ok());
	}

	#[test]
	fn output_order_is_deterministic_even_when_nodes_are_inserted_differently() {
		let mut first = IRBuilder::new();
		first
			.add_node(operation("response", 3, 30, &[], &[]))
			.unwrap();
		first.add_node(operation("route", 1, 10, &[], &[])).unwrap();
		first.add_node(operation("query", 2, 20, &[], &[])).unwrap();

		let mut second = IRBuilder::new();
		second
			.add_node(operation("query", 2, 20, &[], &[]))
			.unwrap();
		second
			.add_node(operation("route", 1, 10, &[], &[]))
			.unwrap();
		second
			.add_node(operation("response", 3, 30, &[], &[]))
			.unwrap();

		let first = first.build().unwrap();
		let second = second.build().unwrap();
		assert_eq!(first, second);
		assert_eq!(
			serde_json::to_string(&first).unwrap(),
			serde_json::to_string(&second).unwrap()
		);
	}

	#[test]
	fn subgraph_invocation_order_is_deterministic_even_when_inserted_differently() {
		let invocation = |node: u64, ir_node: u32, target: u64| IRSubgraphInvocation {
			node: GraphNodeId(node),
			ir_node: IrNodeId(ir_node),
			target: GraphSubgraphId(target),
			inputs: Vec::new(),
			outputs: Vec::new(),
		};
		let subgraph = |id: u64| IRSubgraph {
			id: GraphSubgraphId(id),
			nodes: vec![IrNodeId(3)],
			inputs: Vec::new(),
			outputs: Vec::new(),
		};
		let subgraph_operation = |id: u32, target: u64, source: u64| IRNode {
			id: IrNodeId(id),
			op: IROp::SUBGRAPH {
				id: GraphSubgraphId(target),
			},
			input_types: Vec::new(),
			output_types: Vec::new(),
			async_kind: AsyncKind::SYNC,
			effects: Vec::new(),
			attributes: BTreeMap::new(),
			returns: false,
			source: SourceMap::node(GraphNodeId(source)),
		};

		let mut first = IRBuilder::new();
		first.add_node(subgraph_operation(1, 40, 10)).unwrap();
		first.add_node(subgraph_operation(2, 41, 11)).unwrap();
		first.add_node(operation("body", 3, 12, &[], &[])).unwrap();
		first.add_subgraph(subgraph(40)).unwrap();
		first.add_subgraph(subgraph(41)).unwrap();
		first
			.add_subgraph_invocation(invocation(102, 2, 41))
			.unwrap();
		first
			.add_subgraph_invocation(invocation(101, 1, 40))
			.unwrap();

		let mut second = IRBuilder::new();
		second.add_node(subgraph_operation(2, 41, 11)).unwrap();
		second.add_node(subgraph_operation(1, 40, 10)).unwrap();
		second.add_node(operation("body", 3, 12, &[], &[])).unwrap();
		second.add_subgraph(subgraph(41)).unwrap();
		second.add_subgraph(subgraph(40)).unwrap();
		second
			.add_subgraph_invocation(invocation(101, 1, 40))
			.unwrap();
		second
			.add_subgraph_invocation(invocation(102, 2, 41))
			.unwrap();

		assert_eq!(first.build().unwrap(), second.build().unwrap());
	}

	#[test]
	fn inlines_a_leaf_subgraph_and_preserves_invocation_traceability() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		let mut call = operation("call", 2, 20, &[], &[]);
		call.op = IROp::SUBGRAPH {
			id: GraphSubgraphId(40),
		};
		builder.add_node(call).unwrap();
		builder
			.add_node(operation("response", 3, 30, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("subgraph_entry", 4, 40, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("subgraph_exit", 5, 50, &[], &[]))
			.unwrap();
		for (from, to) in [(1, 2), (2, 3), (4, 5)] {
			builder
				.add_control_edge(ControlEdge {
					from: PortRef {
						node: IrNodeId(from),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(to),
						index: 0,
					},
				})
				.unwrap();
		}
		builder
			.add_subgraph(IRSubgraph {
				id: GraphSubgraphId(40),
				nodes: vec![IrNodeId(4), IrNodeId(5)],
				inputs: vec![IRSubgraphBoundary {
					port: GraphPortId(401),
					target: PortRef {
						node: IrNodeId(4),
						index: 0,
					},
					kind: SubgraphBoundaryKind::EXECUTION,
					type_id: None,
				}],
				outputs: vec![IRSubgraphBoundary {
					port: GraphPortId(402),
					target: PortRef {
						node: IrNodeId(5),
						index: 0,
					},
					kind: SubgraphBoundaryKind::EXECUTION,
					type_id: None,
				}],
			})
			.unwrap();
		builder
			.add_subgraph_invocation(IRSubgraphInvocation {
				node: GraphNodeId(20),
				ir_node: IrNodeId(2),
				target: GraphSubgraphId(40),
				inputs: Vec::new(),
				outputs: Vec::new(),
			})
			.unwrap();

		let (inlined, report) = inline_non_recursive_subgraphs(builder.build().unwrap()).unwrap();

		assert_eq!(report.inlined_invocations(), &[IrNodeId(2)]);
		assert!(inlined.subgraphs().is_empty());
		assert!(inlined.subgraph_invocations().is_empty());
		assert!(inlined.node(IrNodeId(2)).is_none());
		assert_eq!(
			inlined
				.nodes()
				.iter()
				.map(|node| node.id)
				.collect::<Vec<_>>(),
			[IrNodeId(1), IrNodeId(3), IrNodeId(6), IrNodeId(7)]
		);
		assert_eq!(
			inlined.control_edges(),
			[
				ControlEdge {
					from: PortRef {
						node: IrNodeId(1),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(6),
						index: 0,
					},
				},
				ControlEdge {
					from: PortRef {
						node: IrNodeId(6),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(7),
						index: 0,
					},
				},
				ControlEdge {
					from: PortRef {
						node: IrNodeId(7),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(3),
						index: 0,
					},
				},
			]
		);
		assert_eq!(
			inlined.node(IrNodeId(6)).unwrap().source.related,
			[GraphElementId::NODE(GraphNodeId(20))]
		);

		let (again, second_report) = inline_non_recursive_subgraphs(inlined.clone()).unwrap();
		assert!(second_report.inlined_invocations().is_empty());
		assert_eq!(again, inlined);
	}

	#[test]
	fn rewires_typed_subgraph_data_bindings_when_inlining() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("producer", 1, 10, &[], &["String"]))
			.unwrap();
		let mut call = operation("call", 2, 20, &["String"], &["String"]);
		call.op = IROp::SUBGRAPH {
			id: GraphSubgraphId(40),
		};
		builder.add_node(call).unwrap();
		builder
			.add_node(operation("consumer", 3, 30, &["String"], &[]))
			.unwrap();
		builder
			.add_node(operation(
				"subgraph_transform",
				4,
				40,
				&["String"],
				&["String"],
			))
			.unwrap();
		builder
			.add_node(operation(
				"subgraph_output",
				5,
				50,
				&["String"],
				&["String"],
			))
			.unwrap();
		for (from, to) in [(1, 2), (2, 3), (4, 5)] {
			builder
				.add_control_edge(ControlEdge {
					from: PortRef {
						node: IrNodeId(from),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(to),
						index: 0,
					},
				})
				.unwrap();
		}
		for (from, to) in [(1, 2), (2, 3), (4, 5)] {
			builder
				.add_data_edge(DataEdge {
					from: PortRef {
						node: IrNodeId(from),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(to),
						index: 0,
					},
				})
				.unwrap();
		}
		builder
			.add_subgraph(IRSubgraph {
				id: GraphSubgraphId(40),
				nodes: vec![IrNodeId(4), IrNodeId(5)],
				inputs: vec![
					IRSubgraphBoundary {
						port: GraphPortId(401),
						target: PortRef {
							node: IrNodeId(4),
							index: 0,
						},
						kind: SubgraphBoundaryKind::EXECUTION,
						type_id: None,
					},
					IRSubgraphBoundary {
						port: GraphPortId(403),
						target: PortRef {
							node: IrNodeId(4),
							index: 0,
						},
						kind: SubgraphBoundaryKind::DATA,
						type_id: Some(TypeId::new("String").unwrap()),
					},
				],
				outputs: vec![
					IRSubgraphBoundary {
						port: GraphPortId(402),
						target: PortRef {
							node: IrNodeId(5),
							index: 0,
						},
						kind: SubgraphBoundaryKind::EXECUTION,
						type_id: None,
					},
					IRSubgraphBoundary {
						port: GraphPortId(404),
						target: PortRef {
							node: IrNodeId(5),
							index: 0,
						},
						kind: SubgraphBoundaryKind::DATA,
						type_id: Some(TypeId::new("String").unwrap()),
					},
				],
			})
			.unwrap();
		builder
			.add_subgraph_invocation(IRSubgraphInvocation {
				node: GraphNodeId(20),
				ir_node: IrNodeId(2),
				target: GraphSubgraphId(40),
				inputs: vec![IRSubgraphBinding {
					port: GraphPortId(201),
					invocation_port: PortRef {
						node: IrNodeId(2),
						index: 0,
					},
					boundary: GraphPortId(403),
					type_id: TypeId::new("String").unwrap(),
				}],
				outputs: vec![IRSubgraphBinding {
					port: GraphPortId(202),
					invocation_port: PortRef {
						node: IrNodeId(2),
						index: 0,
					},
					boundary: GraphPortId(404),
					type_id: TypeId::new("String").unwrap(),
				}],
			})
			.unwrap();

		let (inlined, report) = inline_non_recursive_subgraphs(builder.build().unwrap()).unwrap();

		assert_eq!(report.inlined_invocations(), &[IrNodeId(2)]);
		assert_eq!(
			inlined.data_edges(),
			[
				DataEdge {
					from: PortRef {
						node: IrNodeId(1),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(6),
						index: 0,
					},
				},
				DataEdge {
					from: PortRef {
						node: IrNodeId(6),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(7),
						index: 0,
					},
				},
				DataEdge {
					from: PortRef {
						node: IrNodeId(7),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(3),
						index: 0,
					},
				},
			]
		);
	}

	#[test]
	fn leaves_recursive_subgraph_calls_untouched() {
		let mut recursive_call = operation("recursive", 4, 40, &[], &[]);
		recursive_call.op = IROp::SUBGRAPH {
			id: GraphSubgraphId(40),
		};
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		let mut call = operation("call", 2, 20, &[], &[]);
		call.op = IROp::SUBGRAPH {
			id: GraphSubgraphId(40),
		};
		builder.add_node(call).unwrap();
		builder
			.add_node(operation("response", 3, 30, &[], &[]))
			.unwrap();
		builder.add_node(recursive_call).unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_subgraph(IRSubgraph {
				id: GraphSubgraphId(40),
				nodes: vec![IrNodeId(4)],
				inputs: vec![IRSubgraphBoundary {
					port: GraphPortId(401),
					target: PortRef {
						node: IrNodeId(4),
						index: 0,
					},
					kind: SubgraphBoundaryKind::EXECUTION,
					type_id: None,
				}],
				outputs: vec![IRSubgraphBoundary {
					port: GraphPortId(402),
					target: PortRef {
						node: IrNodeId(4),
						index: 0,
					},
					kind: SubgraphBoundaryKind::EXECUTION,
					type_id: None,
				}],
			})
			.unwrap();
		builder
			.add_subgraph_invocation(IRSubgraphInvocation {
				node: GraphNodeId(20),
				ir_node: IrNodeId(2),
				target: GraphSubgraphId(40),
				inputs: Vec::new(),
				outputs: Vec::new(),
			})
			.unwrap();

		let original = builder.build().unwrap();
		let (result, report) = inline_non_recursive_subgraphs(original.clone()).unwrap();

		assert!(report.inlined_invocations().is_empty());
		assert_eq!(result, original);
	}

	#[test]
	fn eliminates_unreachable_nodes_from_an_explicit_entry() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(operation("live", 2, 20, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("dead", 3, 30, &[], &[]))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();

		let graph = builder.build().unwrap();
		let (optimized, report) = eliminate_unreachable_nodes(graph).unwrap();

		assert_eq!(report.removed_nodes(), &[IrNodeId(3)]);
		assert_eq!(optimized.nodes().len(), 2);
		assert!(optimized.node(IrNodeId(1)).is_some());
		assert!(optimized.node(IrNodeId(2)).is_some());
		assert!(optimized.node(IrNodeId(3)).is_none());
		assert_eq!(optimized.control_edges().len(), 1);
		assert_eq!(
			optimized.node(IrNodeId(2)).unwrap().source.primary,
			GraphElementId::NODE(GraphNodeId(20))
		);
	}

	#[test]
	fn prunes_explicitly_pure_dependencies_and_preserves_effect_source_maps() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder.add_node(pure_operation("identity", 2, 20)).unwrap();
		builder
			.add_node(effect_operation("write", 3, 30, "database.write"))
			.unwrap();
		let mut response = entry_operation("response", 4, 40);
		response.op = IROp::RETURN;
		response.returns = true;
		builder.add_node(response).unwrap();
		for (from, to) in [(1, 2), (2, 3), (3, 4)] {
			builder
				.add_control_edge(ControlEdge {
					from: PortRef {
						node: IrNodeId(from),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(to),
						index: 0,
					},
				})
				.unwrap();
		}

		let (optimized, report) = prune_unused_dependencies(builder.build().unwrap()).unwrap();

		assert_eq!(report.removed_nodes(), &[IrNodeId(2)]);
		assert!(optimized.node(IrNodeId(2)).is_none());
		assert_eq!(optimized.control_edges().len(), 2);
		assert_eq!(
			optimized.control_edges()[0],
			ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			}
		);
		let effect = optimized.node(IrNodeId(3)).unwrap();
		assert_eq!(effect.effects, [EffectId::new("database.write").unwrap()]);
		assert_eq!(
			effect.source.related,
			[GraphElementId::NODE(GraphNodeId(20))]
		);
	}

	#[test]
	fn dependency_pruning_preserves_effects_and_is_idempotent() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(effect_operation("write", 2, 20, "database.write"))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();

		let graph = builder.build().unwrap();
		let (optimized, report) = prune_unused_dependencies(graph).unwrap();
		let (again, second_report) = prune_unused_dependencies(optimized.clone()).unwrap();

		assert!(report.removed_nodes().is_empty());
		assert!(second_report.removed_nodes().is_empty());
		assert_eq!(again, optimized);
		assert_eq!(optimized.nodes().len(), 2);
		assert_eq!(
			optimized.node(IrNodeId(2)).unwrap().effects,
			[EffectId::new("database.write").unwrap()]
		);
	}

	#[test]
	fn folds_a_proven_pure_identity_from_a_constant_and_is_idempotent() {
		let build_graph = |reverse: bool| {
			let mut builder = IRBuilder::new();
			let mut nodes = vec![
				entry_operation("route", 1, 10),
				constant_operation(ConstantValue::STRING("value".to_string()), 2, 20),
				identity_operation(3, 30, true),
			];
			let mut response = operation("response", 4, 40, &["String"], &[]);
			response.op = IROp::RETURN;
			response.returns = true;
			nodes.push(response);
			if reverse {
				nodes.reverse();
			}
			for node in nodes {
				builder.add_node(node).unwrap();
			}
			for (from, to) in [(1, 3), (3, 4)] {
				builder
					.add_control_edge(ControlEdge {
						from: PortRef {
							node: IrNodeId(from),
							index: 0,
						},
						to: PortRef {
							node: IrNodeId(to),
							index: 0,
						},
					})
					.unwrap();
			}
			for (from, to) in [(2, 3), (3, 4)] {
				builder
					.add_data_edge(DataEdge {
						from: PortRef {
							node: IrNodeId(from),
							index: 0,
						},
						to: PortRef {
							node: IrNodeId(to),
							index: 0,
						},
					})
					.unwrap();
			}
			builder.build().unwrap()
		};

		let first = build_graph(false);
		let second = build_graph(true);
		assert_eq!(first, second);

		let (folded, report) = fold_constant_control_flow(first).unwrap();
		assert_eq!(report.folded_nodes(), &[IrNodeId(3)]);
		assert!(folded.node(IrNodeId(3)).is_none());
		assert_eq!(
			folded.data_edges(),
			[DataEdge {
				from: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(4),
					index: 0,
				},
			}]
		);
		assert_eq!(folded.control_edges().len(), 1);
		assert_eq!(folded.control_edges()[0].to.node, IrNodeId(4));
		assert_eq!(
			folded.node(IrNodeId(4)).unwrap().source.related,
			[
				GraphElementId::NODE(GraphNodeId(20)),
				GraphElementId::NODE(GraphNodeId(30)),
			]
		);

		let (again, second_report) = fold_constant_control_flow(folded.clone()).unwrap();
		assert!(second_report.folded_nodes().is_empty());
		assert_eq!(again, folded);
	}

	#[test]
	fn does_not_fold_an_identity_without_an_explicit_purity_guarantee() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(constant_operation(
				ConstantValue::STRING("value".to_string()),
				2,
				20,
			))
			.unwrap();
		builder.add_node(identity_operation(3, 30, false)).unwrap();
		let mut response = operation("response", 4, 40, &["String"], &[]);
		response.op = IROp::RETURN;
		response.returns = true;
		builder.add_node(response).unwrap();
		for (from, to) in [(1, 3), (3, 4)] {
			builder
				.add_control_edge(ControlEdge {
					from: PortRef {
						node: IrNodeId(from),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(to),
						index: 0,
					},
				})
				.unwrap();
		}
		for (from, to) in [(2, 3), (3, 4)] {
			builder
				.add_data_edge(DataEdge {
					from: PortRef {
						node: IrNodeId(from),
						index: 0,
					},
					to: PortRef {
						node: IrNodeId(to),
						index: 0,
					},
				})
				.unwrap();
		}
		let original = builder.build().unwrap();
		let (result, report) = fold_constant_control_flow(original.clone()).unwrap();

		assert!(report.folded_nodes().is_empty());
		assert_eq!(result, original);
	}

	#[test]
	fn folds_a_constant_true_branch_and_preserves_traceability() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(constant_operation(ConstantValue::BOOLEAN(true), 2, 20))
			.unwrap();
		builder
			.add_node(IRNode {
				id: IrNodeId(3),
				op: IROp::BRANCH,
				input_types: vec![TypeId::new("Boolean").unwrap()],
				output_types: Vec::new(),
				async_kind: AsyncKind::SYNC,
				effects: Vec::new(),
				attributes: BTreeMap::new(),
				returns: false,
				source: SourceMap::node(GraphNodeId(30)),
			})
			.unwrap();
		builder
			.add_node(operation("live", 4, 40, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("dead", 5, 50, &[], &[]))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(4),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(3),
					index: 1,
				},
				to: PortRef {
					node: IrNodeId(5),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();

		let (folded, report) = fold_constant_control_flow(builder.build().unwrap()).unwrap();
		assert_eq!(report.folded_nodes(), &[IrNodeId(3)]);
		assert!(folded.node(IrNodeId(3)).is_none());
		assert_eq!(folded.control_edges().len(), 1);
		assert_eq!(folded.control_edges()[0].to.node, IrNodeId(4));
		assert!(folded.data_edges().is_empty());
		assert_eq!(
			folded.node(IrNodeId(4)).unwrap().source.related,
			vec![
				GraphElementId::NODE(GraphNodeId(20)),
				GraphElementId::NODE(GraphNodeId(30)),
			]
		);

		let (optimized, reachability) = eliminate_unreachable_nodes(folded).unwrap();
		assert_eq!(reachability.removed_nodes(), &[IrNodeId(2), IrNodeId(5)]);
		assert_eq!(optimized.nodes().len(), 2);
	}

	#[test]
	fn folds_a_constant_false_loop_to_its_done_edge() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(constant_operation(ConstantValue::BOOLEAN(false), 2, 20))
			.unwrap();
		builder
			.add_node(IRNode {
				id: IrNodeId(3),
				op: IROp::LOOP,
				input_types: vec![TypeId::new("Boolean").unwrap()],
				output_types: Vec::new(),
				async_kind: AsyncKind::SYNC,
				effects: Vec::new(),
				attributes: BTreeMap::new(),
				returns: false,
				source: SourceMap::node(GraphNodeId(30)),
			})
			.unwrap();
		builder
			.add_node(operation("body", 4, 40, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("done", 5, 50, &[], &[]))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(4),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(3),
					index: 1,
				},
				to: PortRef {
					node: IrNodeId(5),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
			})
			.unwrap();

		let (folded, report) = fold_constant_control_flow(builder.build().unwrap()).unwrap();
		assert_eq!(report.folded_nodes(), &[IrNodeId(3)]);
		assert_eq!(folded.control_edges().len(), 1);
		assert_eq!(folded.control_edges()[0].to.node, IrNodeId(5));
	}

	#[test]
	fn rejects_malformed_constant_nodes() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(IRNode {
				id: IrNodeId(1),
				op: IROp::CONSTANT {
					value: ConstantValue::BOOLEAN(true),
				},
				input_types: Vec::new(),
				output_types: vec![TypeId::new("String").unwrap()],
				async_kind: AsyncKind::SYNC,
				effects: Vec::new(),
				attributes: BTreeMap::new(),
				returns: false,
				source: SourceMap::node(GraphNodeId(10)),
			})
			.unwrap();

		assert_eq!(
			builder.build(),
			Err(BuildError::INVALID_CONSTANT_NODE(IrNodeId(1)))
		);
	}

	#[test]
	fn preserves_declarations_when_eliminating_unreachable_operations() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(IRNode {
				id: IrNodeId(2),
				op: IROp::DECLARATION {
					name: OperationId::new("backend.entity").unwrap(),
				},
				input_types: Vec::new(),
				output_types: Vec::new(),
				async_kind: AsyncKind::SYNC,
				effects: Vec::new(),
				attributes: BTreeMap::new(),
				returns: false,
				source: SourceMap::node(GraphNodeId(20)),
			})
			.unwrap();
		builder
			.add_node(operation("dead", 3, 30, &[], &[]))
			.unwrap();

		let (optimized, report) = eliminate_unreachable_nodes(builder.build().unwrap()).unwrap();

		assert_eq!(report.removed_nodes(), &[IrNodeId(3)]);
		assert!(optimized.node(IrNodeId(2)).is_some());
		assert_eq!(optimized.nodes().len(), 2);
	}

	#[test]
	fn retains_data_producers_required_by_reachable_operations() {
		let mut builder = IRBuilder::new();
		builder.add_node(entry_operation("route", 1, 10)).unwrap();
		builder
			.add_node(operation("consumer", 2, 20, &["User"], &[]))
			.unwrap();
		builder
			.add_node(operation("producer", 3, 30, &[], &["User"]))
			.unwrap();
		builder
			.add_control_edge(ControlEdge {
				from: PortRef {
					node: IrNodeId(1),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();
		builder
			.add_data_edge(DataEdge {
				from: PortRef {
					node: IrNodeId(3),
					index: 0,
				},
				to: PortRef {
					node: IrNodeId(2),
					index: 0,
				},
			})
			.unwrap();

		let graph = builder.build().unwrap();
		let (optimized, report) = eliminate_unreachable_nodes(graph).unwrap();

		assert!(report.removed_nodes().is_empty());
		assert_eq!(optimized.nodes().len(), 3);
		assert_eq!(optimized.data_edges().len(), 1);
	}

	#[test]
	fn graphs_without_explicit_entries_are_preserved_conservatively() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("first", 1, 10, &[], &[]))
			.unwrap();
		builder
			.add_node(operation("second", 2, 20, &[], &[]))
			.unwrap();

		let graph = builder.build().unwrap();
		let (optimized, report) = eliminate_unreachable_nodes(graph.clone()).unwrap();

		assert_eq!(optimized, graph);
		assert!(report.removed_nodes().is_empty());
	}

	#[test]
	fn builds_and_preserves_subgraph_definitions() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("body", 1, 10, &[], &[]))
			.unwrap();
		builder
			.add_subgraph(IRSubgraph {
				id: GraphSubgraphId(40),
				nodes: vec![IrNodeId(1)],
				inputs: vec![IRSubgraphBoundary {
					port: GraphPortId(41),
					target: PortRef {
						node: IrNodeId(1),
						index: 0,
					},
					kind: SubgraphBoundaryKind::EXECUTION,
					type_id: None,
				}],
				outputs: vec![IRSubgraphBoundary {
					port: GraphPortId(42),
					target: PortRef {
						node: IrNodeId(1),
						index: 0,
					},
					kind: SubgraphBoundaryKind::EXECUTION,
					type_id: None,
				}],
			})
			.unwrap();

		let graph = builder.build().unwrap();
		assert_eq!(graph.subgraphs().len(), 1);
		assert_eq!(graph.subgraphs()[0].id(), GraphSubgraphId(40));
		assert_eq!(graph.subgraphs()[0].nodes(), &[IrNodeId(1)]);
		assert!(serde_json::to_string(&graph)
			.unwrap()
			.contains("\"subgraphs\""));
	}

	#[test]
	fn rejects_subgraph_definitions_with_missing_members() {
		let mut builder = IRBuilder::new();
		builder
			.add_subgraph(IRSubgraph {
				id: GraphSubgraphId(40),
				nodes: vec![IrNodeId(99)],
				inputs: Vec::new(),
				outputs: Vec::new(),
			})
			.unwrap();

		assert_eq!(
			builder.build(),
			Err(BuildError::MissingSubgraphNode {
				subgraph: GraphSubgraphId(40),
				node: IrNodeId(99),
			})
		);
	}

	#[test]
	fn rejects_typed_subgraph_boundaries_without_resolved_types() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("body", 1, 10, &[], &[]))
			.unwrap();
		builder
			.add_subgraph(IRSubgraph {
				id: GraphSubgraphId(40),
				nodes: vec![IrNodeId(1)],
				inputs: vec![IRSubgraphBoundary {
					port: GraphPortId(41),
					target: PortRef {
						node: IrNodeId(1),
						index: 0,
					},
					kind: SubgraphBoundaryKind::DATA,
					type_id: None,
				}],
				outputs: Vec::new(),
			})
			.unwrap();

		assert_eq!(
			builder.build(),
			Err(BuildError::MissingSubgraphBoundaryType(GraphPortId(41)))
		);
	}

	#[test]
	fn loads_current_ir_and_migrates_the_previous_version_deterministically() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &[]))
			.unwrap();
		let graph = builder.build().unwrap();
		let mut legacy = serde_json::to_value(&graph).unwrap();
		legacy["version"] = serde_json::Value::from(3_u32);
		legacy
			.as_object_mut()
			.unwrap()
			.remove("subgraph_invocations");

		let loaded = IRGraph::from_json_with_migrations(&serde_json::to_string(&legacy).unwrap())
			.expect("the previous IR version should have a deterministic migration");

		assert_eq!(loaded.graph(), &graph);
		assert_eq!(loaded.graph().version(), IRGraph::CURRENT_VERSION);
		assert_eq!(
			loaded.migrations(),
			&[IRMigration {
				from_version: 3,
				to_version: IRGraph::CURRENT_VERSION,
			}]
		);
	}

	#[test]
	fn rejects_unsupported_ir_versions_before_deserialization() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(operation("route", 1, 10, &[], &[]))
			.unwrap();
		let graph = builder.build().unwrap();
		let mut future = serde_json::to_value(&graph).unwrap();
		future["version"] = serde_json::Value::from(IRGraph::CURRENT_VERSION + 1);

		assert_eq!(
			IRGraph::from_json(&serde_json::to_string(&future).unwrap()),
			Err(IRLoadError::UNSUPPORTED_VERSION {
				found: IRGraph::CURRENT_VERSION + 1,
				current: IRGraph::CURRENT_VERSION,
			})
		);
	}

	#[test]
	fn rejects_subgraph_operations_without_a_definition() {
		let mut builder = IRBuilder::new();
		builder
			.add_node(IRNode {
				id: IrNodeId(1),
				op: IROp::SUBGRAPH {
					id: GraphSubgraphId(40),
				},
				input_types: Vec::new(),
				output_types: Vec::new(),
				async_kind: AsyncKind::SYNC,
				effects: Vec::new(),
				attributes: BTreeMap::new(),
				returns: false,
				source: SourceMap::node(GraphNodeId(10)),
			})
			.unwrap();

		assert_eq!(
			builder.build(),
			Err(BuildError::MISSING_SUBGRAPH_TARGET(GraphSubgraphId(40)))
		);
	}

	#[test]
	fn source_map_related_ids_are_sorted_and_deduplicated() {
		let source = SourceMap::node(GraphNodeId(10)).with_related([
			GraphElementId::EDGE(GraphEdgeId(9)),
			GraphElementId::PORT(GraphPortId(3)),
			GraphElementId::EDGE(GraphEdgeId(9)),
		]);

		assert_eq!(source.related.len(), 2);
		assert!(source.related[0] < source.related[1]);
	}

	#[test]
	fn source_map_does_not_repeat_its_primary_id() {
		let source = SourceMap::node(GraphNodeId(10)).with_related([
			GraphElementId::NODE(GraphNodeId(10)),
			GraphElementId::PORT(GraphPortId(3)),
		]);

		assert_eq!(source.related, vec![GraphElementId::PORT(GraphPortId(3))]);
	}
}
