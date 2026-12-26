export type NodeKind =
  | "memory"
  | "decision"
  | "project"
  | "file"
  | "session"
  | "agent"
  | "error";

export type NodeStatus = "active" | "proposed" | "archived";

export interface GraphNode {
  id: string;
  kind: NodeKind | string;
  title: string;
  content: string;
  scope: string;
  source_agent: string;
  status: NodeStatus | string;
  tags: string[];
  created_at: string;
  updated_at: string;
}

export interface GraphEdge {
  id: string;
  src_id: string;
  dst_id: string;
  rel: string;
  weight: number;
  note: string;
  created_at: string;
}

export interface GraphPayload {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface Snapshot {
  id: string;
  node_id: string;
  prev_json: string;
  reason: string;
  created_at: string;
}

export interface AgentEvent {
  id: string;
  agent: string;
  tool: string;
  query_summary: string;
  node_ids: string[];
  created_at: string;
}

export interface Stats {
  total_nodes: number;
  active_nodes: number;
  proposed_nodes: number;
  total_edges: number;
  total_events: number;
  db_path: string;
}

export interface McpInfo {
  url: string;
  claude_snippet: Record<string, unknown>;
}

export const KIND_COLORS: Record<string, string> = {
  project: "#6366f1",
  decision: "#10b981",
  memory: "#38bdf8",
  error: "#f43f5e",
  file: "#a855f7",
  session: "#f59e0b",
  agent: "#ec4899",
};

export const EDGE_RELS = [
  "RELATED_TO",
  "DECIDED_IN",
  "AFFECTS_FILE",
  "SOLVES_ERROR",
  "SIMILAR_TO",
  "SUPERSEDES",
  "CONTRADICTS",
  "CREATED_IN_SESSION",
  "USED_BY_AGENT",
];

export interface AgentSession {
  id: string;
  agent: string;
  title: string;
  project: string;
  directory: string;
  model: string;
  message_count: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cost_usd: number;
  created_at: string;
  updated_at: string;
  is_live: boolean;
  source_path: string;
}

export interface AgentBucket {
  agent: string;
  sessions: number;
  live: number;
  input_tokens: number;
  output_tokens: number;
  cost_usd: number;
}

export interface SessionsReport {
  sessions: AgentSession[];
  agents: AgentBucket[];
  total_sessions: number;
  live_count: number;
  total_tokens: number;
  total_cost_usd: number;
}

export interface McpClientStatus {
  id: string;
  name: string;
  path: string;
  exists: boolean;
  configured: boolean;
  patchable: boolean;
  snippet: string;
}

export const AGENT_COLORS: Record<string, string> = {
  antigravity: "#6366f1",
  "claude-code": "#f59e0b",
  opencode: "#10b981",
  codex: "#38bdf8",
};
