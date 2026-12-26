import { invoke } from "@tauri-apps/api/core";
import type {
  AgentEvent,
  AgentSession,
  GraphEdge,
  GraphNode,
  GraphPayload,
  McpClientStatus,
  McpInfo,
  SessionsReport,
  Snapshot,
  Stats,
} from "./types";

export const api = {
  autoLinkGraph: () => invoke<number>("auto_link_graph"),
  listMcpClients: () => invoke<McpClientStatus[]>("list_mcp_clients"),
  patchMcpClient: (id: string) => invoke<string>("patch_mcp_client", { id }),
  removeMcpClient: (id: string) => invoke<string>("remove_mcp_client", { id }),
  scanSessions: (limitPerAgent = 60) =>
    invoke<SessionsReport>("scan_sessions", { limitPerAgent }),
  getSessionPreview: (sourcePath: string, agent: string) =>
    invoke<string[]>("get_session_preview", { sourcePath, agent }),
  syncSessionsToGraph: (limitPerAgent = 15) =>
    invoke<{ synced_sessions: number; synced_projects: number }>(
      "sync_sessions_to_graph",
      { limitPerAgent }
    ),
  promoteSessionToMemory: (input: {
    session: AgentSession;
    kind: string;
    title: string;
    content: string;
  }) => invoke<GraphNode>("promote_session_to_memory", input),
  listScopes: () => invoke<string[]>("list_scopes"),
  getStats: () => invoke<Stats>("get_stats"),
  getMcpInfo: () => invoke<McpInfo>("get_mcp_info"),
  getGraph: (scope?: string, status?: string, kind?: string) =>
    invoke<GraphPayload>("get_graph", { scope, status, kind }),
  searchNodes: (
    query: string,
    scope?: string,
    includeProposed = true,
    limit = 50
  ) =>
    invoke<GraphNode[]>("search_nodes", {
      query,
      scope,
      includeProposed,
      limit,
    }),
  getNeighbors: (nodeId: string, depth = 1, relFilter?: string) =>
    invoke<GraphPayload>("get_neighbors", { nodeId, depth, relFilter }),
  createNode: (input: {
    kind: string;
    title: string;
    content: string;
    scope?: string;
    source_agent?: string;
    status?: string;
    tags?: string[];
  }) => invoke<GraphNode>("create_node", { input }),
  updateNode: (input: {
    id: string;
    kind?: string;
    title?: string;
    content?: string;
    scope?: string;
    status?: string;
    tags?: string[];
    reason?: string;
  }) => invoke<GraphNode>("update_node", { input }),
  deleteNode: (id: string) => invoke<void>("delete_node", { id }),
  createEdge: (input: {
    src_id: string;
    dst_id: string;
    rel: string;
    weight?: number;
    note?: string;
  }) => invoke<GraphEdge>("create_edge", { input }),
  deleteEdge: (id: string) => invoke<void>("delete_edge", { id }),
  listSnapshots: (nodeId: string) =>
    invoke<Snapshot[]>("list_snapshots", { nodeId }),
  rollbackSnapshot: (snapshotId: string) =>
    invoke<GraphNode>("rollback_snapshot", { snapshotId }),
  listEvents: (limit = 100) => invoke<AgentEvent[]>("list_events", { limit }),
  exportMarkdown: (scope: string) =>
    invoke<string>("export_markdown", { scope }),
};
