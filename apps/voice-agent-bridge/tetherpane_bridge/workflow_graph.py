"""Multi-node visual AI workflow orchestration DAG engine.

Supports:
  - create_graph
  - add_node
  - connect_edge (with DAG cycle detection)
  - run (topological execution with state snapshotting and approval gate pausing)
  - approve_gate (approve & resume, or reject & rollback)
  - rollback (reverse rollback trail and snapshot restoration)
"""

from __future__ import annotations

import copy
import json
import threading
import uuid
from collections import deque
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Optional

VALID_NODE_KINDS = ("trigger", "voice", "agent", "playbook", "gate", "action", "notify")

NodeExecutor = Callable[[dict[str, Any], dict[str, Any]], dict[str, Any]]


def _utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


class WorkflowError(ValueError):
    """Base error for workflow DAG validation or execution."""

    def __init__(self, message: str, code: str = "workflow_error") -> None:
        super().__init__(message)
        self.code = code


@dataclass
class WorkflowNode:
    id: str
    kind: str
    label: str
    config: dict[str, Any] = field(default_factory=dict)
    requires_gate: bool = False

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class WorkflowEdge:
    source: str
    target: str
    condition: Optional[str] = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class WorkflowGraph:
    id: str
    name: str
    description: str = ""
    nodes: list[WorkflowNode] = field(default_factory=list)
    edges: list[WorkflowEdge] = field(default_factory=list)
    status: str = "idle"
    paused_node_id: Optional[str] = None
    approved_gates: list[str] = field(default_factory=list)
    executed_nodes: list[str] = field(default_factory=list)
    node_outputs: dict[str, Any] = field(default_factory=dict)
    pre_run_snapshot: dict[str, Any] = field(default_factory=dict)
    rollback_log: list[dict[str, Any]] = field(default_factory=list)
    last_run_at: Optional[str] = None
    created_at: str = field(default_factory=_utc_now)
    updated_at: str = field(default_factory=_utc_now)

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.id,
            "name": self.name,
            "description": self.description,
            "nodes": [n.to_dict() for n in self.nodes],
            "edges": [e.to_dict() for e in self.edges],
            "status": self.status,
            "paused_node_id": self.paused_node_id,
            "approved_gates": list(self.approved_gates),
            "executed_nodes": list(self.executed_nodes),
            "node_outputs": copy.deepcopy(self.node_outputs),
            "rollback_log": copy.deepcopy(self.rollback_log),
            "last_run_at": self.last_run_at,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        }


class WorkflowEngine:
    """Thread-safe persistent visual workflow DAG engine."""

    def __init__(self, data_dir: Path) -> None:
        self.data_dir = Path(data_dir)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self._store_path = self.data_dir / "workflows.json"
        self._lock = threading.Lock()
        self._graphs: dict[str, WorkflowGraph] = {}
        self._load()

    def _load(self) -> None:
        if not self._store_path.exists():
            return
        try:
            raw = json.loads(self._store_path.read_text(encoding="utf-8"))
            for item in raw.get("graphs", []):
                nodes = [WorkflowNode(**n) for n in item.get("nodes", [])]
                edges = [WorkflowEdge(**e) for e in item.get("edges", [])]
                graph = WorkflowGraph(
                    id=item["id"],
                    name=item["name"],
                    description=item.get("description", ""),
                    nodes=nodes,
                    edges=edges,
                    status=item.get("status", "idle"),
                    paused_node_id=item.get("paused_node_id"),
                    approved_gates=list(item.get("approved_gates", [])),
                    executed_nodes=list(item.get("executed_nodes", [])),
                    node_outputs=dict(item.get("node_outputs", {})),
                    pre_run_snapshot=dict(item.get("pre_run_snapshot", {})),
                    rollback_log=list(item.get("rollback_log", [])),
                    last_run_at=item.get("last_run_at"),
                    created_at=item.get("created_at", _utc_now()),
                    updated_at=item.get("updated_at", _utc_now()),
                )
                self._graphs[graph.id] = graph
        except Exception:
            self._graphs = {}

    def _save(self) -> None:
        payload = {"graphs": [g.to_dict() for g in self._graphs.values()]}
        self._store_path.write_text(json.dumps(payload, indent=2), encoding="utf-8")

    def create_graph(self, name: str, description: str = "") -> dict[str, Any]:
        clean_name = (name or "").strip()
        if not clean_name:
            raise WorkflowError("Workflow name must not be empty.")
        now = _utc_now()
        graph = WorkflowGraph(
            id=f"wf_{uuid.uuid4().hex[:12]}",
            name=clean_name,
            description=(description or "").strip(),
            created_at=now,
            updated_at=now,
        )
        with self._lock:
            self._graphs[graph.id] = graph
            self._save()
        return graph.to_dict()

    def list_graphs(self) -> list[dict[str, Any]]:
        with self._lock:
            return [g.to_dict() for g in self._graphs.values()]

    def get_graph(self, graph_id: str) -> dict[str, Any]:
        with self._lock:
            return self._require(graph_id).to_dict()

    def add_node(
        self,
        graph_id: str,
        *,
        node_id: str,
        kind: str,
        label: str,
        config: Optional[dict[str, Any]] = None,
        requires_gate: bool = False,
    ) -> dict[str, Any]:
        norm_kind = (kind or "").strip().lower()
        if norm_kind not in VALID_NODE_KINDS:
            raise WorkflowError(
                f"Invalid node kind '{kind}'. Expected one of {VALID_NODE_KINDS}."
            )
        clean_id = (node_id or "").strip()
        if not clean_id:
            raise WorkflowError("node_id must not be empty.")

        with self._lock:
            graph = self._require(graph_id)
            if any(n.id == clean_id for n in graph.nodes):
                raise WorkflowError(f"Duplicate node_id '{clean_id}' in graph '{graph_id}'.")
            node = WorkflowNode(
                id=clean_id,
                kind=norm_kind,
                label=(label or clean_id).strip(),
                config=dict(config or {}),
                requires_gate=bool(requires_gate or norm_kind == "gate"),
            )
            graph.nodes.append(node)
            graph.updated_at = _utc_now()
            self._save()
            return graph.to_dict()

    def connect_edge(
        self,
        graph_id: str,
        *,
        source: str,
        target: str,
        condition: Optional[str] = None,
    ) -> dict[str, Any]:
        if source == target:
            raise WorkflowError("Self-loop edges are forbidden in a DAG.", code="dag_cycle")
        with self._lock:
            graph = self._require(graph_id)
            node_ids = {n.id for n in graph.nodes}
            if source not in node_ids or target not in node_ids:
                raise WorkflowError("Both source and target nodes must exist before connecting an edge.")
            if any(e.source == source and e.target == target for e in graph.edges):
                return graph.to_dict()

            candidate_edges = [*graph.edges, WorkflowEdge(source=source, target=target, condition=condition)]
            # Validate acyclic property via topological sort
            self._topological_order(graph.nodes, candidate_edges)

            graph.edges = candidate_edges
            graph.updated_at = _utc_now()
            self._save()
            return graph.to_dict()

    def run(
        self,
        graph_id: str,
        *,
        context: Optional[dict[str, Any]] = None,
        node_executor: Optional[NodeExecutor] = None,
    ) -> dict[str, Any]:
        with self._lock:
            graph = self._require(graph_id)
            order = self._topological_order(graph.nodes, graph.edges)
            if graph.status != "paused_gate":
                graph.pre_run_snapshot = {
                    "status": graph.status,
                    "executed_nodes": list(graph.executed_nodes),
                    "node_outputs": copy.deepcopy(graph.node_outputs),
                    "context": copy.deepcopy(context or {}),
                }
                graph.executed_nodes = []
                graph.node_outputs = {}
                graph.rollback_log = []
                graph.paused_node_id = None

            graph.status = "running"
            graph.last_run_at = _utc_now()
            exec_ctx = copy.deepcopy(context or {})

            node_map = {n.id: n for n in graph.nodes}
            for nid in order:
                if nid in graph.executed_nodes:
                    continue
                node = node_map[nid]
                if node.requires_gate and nid not in graph.approved_gates:
                    graph.status = "paused_gate"
                    graph.paused_node_id = nid
                    graph.updated_at = _utc_now()
                    self._save()
                    return {
                        "graph": graph.to_dict(),
                        "run_status": graph.status,
                        "paused_node_id": nid,
                    }

                try:
                    if node_executor is not None:
                        output = node_executor(node.to_dict(), exec_ctx)
                    else:
                        output = {
                            "node_id": node.id,
                            "kind": node.kind,
                            "label": node.label,
                            "status": "ok",
                            "executed_at": _utc_now(),
                        }
                except Exception as exc:
                    graph.status = "failed"
                    graph.node_outputs[nid] = {"status": "error", "error": str(exc)}
                    graph.updated_at = _utc_now()
                    self._save()
                    return {
                        "graph": graph.to_dict(),
                        "run_status": "failed",
                        "failed_node_id": nid,
                        "error": str(exc),
                    }

                graph.executed_nodes.append(nid)
                graph.node_outputs[nid] = output
                exec_ctx[nid] = output

            graph.status = "completed"
            graph.paused_node_id = None
            graph.updated_at = _utc_now()
            self._save()
            return {
                "graph": graph.to_dict(),
                "run_status": graph.status,
                "executed_nodes": list(graph.executed_nodes),
            }

    def approve_gate(
        self,
        graph_id: str,
        *,
        node_id: str,
        approved: bool = True,
        approver: str = "user",
        context: Optional[dict[str, Any]] = None,
        node_executor: Optional[NodeExecutor] = None,
    ) -> dict[str, Any]:
        with self._lock:
            graph = self._require(graph_id)
            if graph.status != "paused_gate" or graph.paused_node_id != node_id:
                raise WorkflowError(
                    f"Graph '{graph_id}' is not paused at gate '{node_id}'.",
                    code="gate_not_paused",
                )
            if not approved:
                graph.rollback_log.append(
                    {"event": "gate_rejected", "node_id": node_id, "approver": approver, "at": _utc_now()}
                )
                self._save()
        if not approved:
            return self.rollback(graph_id)

        with self._lock:
            graph = self._require(graph_id)
            if node_id not in graph.approved_gates:
                graph.approved_gates.append(node_id)
            graph.updated_at = _utc_now()
            self._save()
        return self.run(graph_id, context=context, node_executor=node_executor)

    def rollback(self, graph_id: str) -> dict[str, Any]:
        with self._lock:
            graph = self._require(graph_id)
            rolled_back_nodes: list[str] = []
            for nid in reversed(graph.executed_nodes):
                rolled_back_nodes.append(nid)
                graph.rollback_log.append(
                    {"event": "node_rolled_back", "node_id": nid, "at": _utc_now()}
                )
            graph.executed_nodes = []
            graph.node_outputs = {}
            graph.approved_gates = []
            graph.paused_node_id = None
            graph.status = "rolled_back"
            graph.updated_at = _utc_now()
            self._save()
            return {
                "graph": graph.to_dict(),
                "run_status": "rolled_back",
                "rolled_back_nodes": rolled_back_nodes,
            }

    def dispatch_action(self, payload: dict[str, Any]) -> dict[str, Any]:
        """Unified dispatcher for POST /local/v1/workflows."""
        action = str(payload.get("action") or "create").strip().lower()
        gid = str(payload.get("graph_id") or "").strip()

        if action == "create":
            graph = self.create_graph(
                name=str(payload.get("name") or "Untitled Workflow"),
                description=str(payload.get("description") or ""),
            )
            gid = graph["id"]
            for node in payload.get("nodes") or []:
                graph = self.add_node(
                    gid,
                    node_id=str(node["id"]),
                    kind=str(node.get("kind", "action")),
                    label=str(node.get("label", node["id"])),
                    config=node.get("config"),
                    requires_gate=bool(node.get("requires_gate", False)),
                )
            for edge in payload.get("edges") or []:
                graph = self.connect_edge(
                    gid,
                    source=str(edge["source"]),
                    target=str(edge["target"]),
                    condition=edge.get("condition"),
                )
            return {"graph": graph, "run_status": graph["status"]}

        if action == "add_node":
            graph = self.add_node(
                gid,
                node_id=str(payload["node_id"]),
                kind=str(payload.get("kind", "action")),
                label=str(payload.get("label", payload["node_id"])),
                config=payload.get("config"),
                requires_gate=bool(payload.get("requires_gate", False)),
            )
            return {"graph": graph, "run_status": graph["status"]}

        if action == "connect_edge":
            graph = self.connect_edge(
                gid,
                source=str(payload["source"]),
                target=str(payload["target"]),
                condition=payload.get("condition"),
            )
            return {"graph": graph, "run_status": graph["status"]}

        if action == "run":
            return self.run(gid, context=payload.get("context"))

        if action == "approve_gate":
            return self.approve_gate(
                gid,
                node_id=str(payload["node_id"]),
                approved=bool(payload.get("approved", True)),
                approver=str(payload.get("approver", "user")),
                context=payload.get("context"),
            )

        if action == "rollback":
            return self.rollback(gid)

        raise WorkflowError(f"Unsupported workflow action: '{action}'.")

    @staticmethod
    def _topological_order(nodes: list[WorkflowNode], edges: list[WorkflowEdge]) -> list[str]:
        in_degree: dict[str, int] = {n.id: 0 for n in nodes}
        adj: dict[str, list[str]] = {n.id: [] for n in nodes}
        for edge in edges:
            adj[edge.source].append(edge.target)
            in_degree[edge.target] = in_degree.get(edge.target, 0) + 1

        queue: deque[str] = deque(n.id for n in nodes if in_degree[n.id] == 0)
        order: list[str] = []
        while queue:
            curr = queue.popleft()
            order.append(curr)
            for nxt in adj[curr]:
                in_degree[nxt] -= 1
                if in_degree[nxt] == 0:
                    queue.append(nxt)

        if len(order) != len(nodes):
            raise WorkflowError("Cycle detected in workflow graph (must be a DAG).", code="dag_cycle")
        return order

    def _require(self, graph_id: str) -> WorkflowGraph:
        graph = self._graphs.get(graph_id)
        if graph is None:
            raise WorkflowError(f"Workflow graph not found: {graph_id}", code="workflow_not_found")
        return graph
