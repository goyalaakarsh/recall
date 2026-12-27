import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  BookmarkPlus,
  Check,
  Copy,
  Database,
  Edit3,
  FileDown,
  GitBranch,
  History,
  Layers,
  Link2,
  Play,
  Plus,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { api } from "./api";
import { GraphView } from "./components/GraphView";
import {
  AGENT_COLORS,
  AgentEvent,
  AgentSession,
  EDGE_RELS,
  GraphEdge,
  GraphNode,
  KIND_COLORS,
  McpClientStatus,
  McpInfo,
  SessionsReport,
  Snapshot,
  Stats,
} from "./types";

type Tab = "sessions" | "graph" | "staging" | "memories" | "agents";

function fmtTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

function fmtRelative(iso: string): string {
  const diff = Math.max(0, Math.floor((Date.now() - Date.parse(iso)) / 1000));
  if (Number.isNaN(diff)) return iso.slice(0, 16);
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

export default function App() {
  const [tab, setTab] = useState<Tab>("sessions");
  const [nodes, setNodes] = useState<GraphNode[]>([]);
  const [edges, setEdges] = useState<GraphEdge[]>([]);
  const [allScopes, setAllScopes] = useState<string[]>(["global"]);
  const [stats, setStats] = useState<Stats | null>(null);
  const [events, setEvents] = useState<AgentEvent[]>([]);
  const [mcpInfo, setMcpInfo] = useState<McpInfo | null>(null);
  const [mcpClients, setMcpClients] = useState<McpClientStatus[]>([]);
  const [hideSessions, setHideSessions] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  // Real sessions monitor state
  const [report, setReport] = useState<SessionsReport | null>(null);
  const [scanning, setScanning] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [agentFilter, setAgentFilter] = useState("all");
  const [liveOnly, setLiveOnly] = useState(false);
  const [sessionQuery, setSessionQuery] = useState("");
  const [selectedSession, setSelectedSession] = useState<AgentSession | null>(null);
  const [sessionPreview, setSessionPreview] = useState<string[]>([]);
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [promoteKind, setPromoteKind] = useState("decision");
  const [promoteTitle, setPromoteTitle] = useState("");
  const [promoteContent, setPromoteContent] = useState("");
  const [showPromoteModal, setShowPromoteModal] = useState(false);

  // Graph filters
  const [scopeFilter, setScopeFilter] = useState("all");
  const [kindFilter, setKindFilter] = useState("all");
  const [statusFilter, setStatusFilter] = useState("all");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [snapshots, setSnapshots] = useState<Snapshot[]>([]);

  // Search / Create form
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<GraphNode[]>([]);
  const [showNewForm, setShowNewForm] = useState(false);
  const [newNode, setNewNode] = useState({
    kind: "memory",
    title: "",
    content: "",
    scope: "global",
    tags: "",
  });

  // Add edge form
  const [edgeTarget, setEdgeTarget] = useState("");
  const [edgeRel, setEdgeRel] = useState("RELATED_TO");
  const [exportMd, setExportMd] = useState<string | null>(null);

  // Inline Graph Node editing
  const [editingNode, setEditingNode] = useState(false);
  const [editTitle, setEditTitle] = useState("");
  const [editContent, setEditContent] = useState("");
  const [editScope, setEditScope] = useState("");
  const [editTags, setEditTags] = useState("");

  // Live MCP Playground (MCP Peek style)
  const [pgTool, setPgTool] = useState("context_search");
  const [pgArg, setPgArg] = useState("glow");
  const [pgOutput, setPgOutput] = useState("");
  const [pgTokens, setPgTokens] = useState(0);
  const [pgRunning, setPgRunning] = useState(false);

  const notify = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 4000);
  };

  const refreshSessions = useCallback(async () => {
    setScanning(true);
    try {
      const r = await api.scanSessions(80);
      setReport(r);
      try {
        localStorage.setItem("recall_sessions_v1", JSON.stringify(r));
      } catch {
        /* ignore quota */
      }
    } catch (err) {
      notify(`Scan error: ${String(err)}`);
    } finally {
      setScanning(false);
    }
  }, []);

  const refresh = useCallback(async () => {
    try {
      const [g, s, ev, info, sc, clients] = await Promise.all([
        api.getGraph(scopeFilter, statusFilter, kindFilter),
        api.getStats(),
        api.listEvents(80),
        api.getMcpInfo(),
        api.listScopes(),
        api.listMcpClients(),
      ]);
      setNodes(g.nodes);
      setEdges(g.edges);
      setStats(s);
      setEvents(ev);
      setMcpInfo(info);
      setAllScopes(sc);
      setMcpClients(clients);
      try {
        localStorage.setItem(
          "recall_boot_v1",
          JSON.stringify({ nodes: g.nodes, edges: g.edges, stats: s, scopes: sc })
        );
      } catch {
        /* ignore quota */
      }
    } catch (err) {
      notify(`Error: ${String(err)}`);
    }
  }, [scopeFilter, statusFilter, kindFilter]);

  // Frame-1 instant cache hydration (<5ms) + deferred background agent session scan
  useEffect(() => {
    try {
      const rawBoot = localStorage.getItem("recall_boot_v1");
      if (rawBoot) {
        const b = JSON.parse(rawBoot);
        if (Array.isArray(b.nodes)) setNodes(b.nodes);
        if (Array.isArray(b.edges)) setEdges(b.edges);
        if (b.stats) setStats(b.stats);
        if (Array.isArray(b.scopes)) setAllScopes(b.scopes);
      }
      const rawSess = localStorage.getItem("recall_sessions_v1");
      if (rawSess) setReport(JSON.parse(rawSess));
    } catch {
      /* ignore corrupt cache */
    }
    const t = setTimeout(() => {
      refreshSessions();
    }, 180);
    return () => clearTimeout(t);
  }, [refreshSessions]);

  // Refresh graph/stats independently of session disk scanning!
  useEffect(() => {
    refresh();
  }, [refresh]);

  // Auto-refresh sessions monitor every 20s while visible
  useEffect(() => {
    if (tab !== "sessions") return;
    const t = setInterval(refreshSessions, 20000);
    return () => clearInterval(t);
  }, [tab, refreshSessions]);

  useEffect(() => {
    if (!selectedId) {
      setSnapshots([]);
      return;
    }
    let cancelled = false;
    api
      .listSnapshots(selectedId)
      .then((snaps) => {
        if (!cancelled) setSnapshots(snaps);
      })
      .catch(() => {
        if (!cancelled) setSnapshots([]);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedId]);

  useEffect(() => {
    if (tab !== "memories") return;
    let cancelled = false;
    api
      .searchNodes(searchQuery, scopeFilter, true, 60)
      .then((res) => {
        if (!cancelled) setSearchResults(res);
      })
      .catch(() => {
        if (!cancelled) setSearchResults([]);
      });
    return () => {
      cancelled = true;
    };
  }, [tab, searchQuery, scopeFilter, nodes]);

  useEffect(() => {
    if (!selectedSession) {
      setSessionPreview([]);
      return;
    }
    let cancelled = false;
    setLoadingPreview(true);
    api
      .getSessionPreview(selectedSession.source_path, selectedSession.agent)
      .then((lines) => {
        if (!cancelled) setSessionPreview(lines);
      })
      .catch(() => {
        if (!cancelled) setSessionPreview([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingPreview(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedSession]);

  const filteredSessions = useMemo(() => {
    if (!report) return [];
    const q = sessionQuery.trim().toLowerCase();
    return report.sessions.filter((s) => {
      if (agentFilter !== "all" && s.agent !== agentFilter) return false;
      if (liveOnly && !s.is_live) return false;
      if (!q) return true;
      return (
        s.title.toLowerCase().includes(q) ||
        s.project.toLowerCase().includes(q) ||
        s.directory.toLowerCase().includes(q) ||
        s.model.toLowerCase().includes(q) ||
        s.agent.toLowerCase().includes(q)
      );
    });
  }, [report, agentFilter, liveOnly, sessionQuery]);

  const proposedNodes = useMemo(
    () => nodes.filter((n) => n.status === "proposed"),
    [nodes]
  );
  const selectedNode = useMemo(
    () => nodes.find((n) => n.id === selectedId) ?? null,
    [nodes, selectedId]
  );
  const selectedEdges = useMemo(
    () =>
      selectedId
        ? edges.filter((e) => e.src_id === selectedId || e.dst_id === selectedId)
        : [],
    [edges, selectedId]
  );
  const nodeById = useMemo(() => {
    const m = new Map<string, GraphNode>();
    nodes.forEach((n) => m.set(n.id, n));
    return m;
  }, [nodes]);

  const handleSyncToGraph = async () => {
    setSyncing(true);
    try {
      const res = await api.syncSessionsToGraph(12);
      notify(
        `Synced ${res.synced_sessions} real sessions across ${res.synced_projects} projects into graph`
      );
      await refresh();
    } catch (err) {
      notify(`Sync failed: ${String(err)}`);
    } finally {
      setSyncing(false);
    }
  };

  const handleOpenPromote = (s: AgentSession) => {
    setPromoteKind("decision");
    setPromoteTitle(s.title);
    setPromoteContent(
      sessionPreview.length > 0 ? sessionPreview.join("\n\n") : s.title
    );
    setShowPromoteModal(true);
  };

  const handleConfirmPromote = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedSession || !promoteTitle.trim()) return;
    const node = await api.promoteSessionToMemory({
      session: selectedSession,
      kind: promoteKind,
      title: promoteTitle,
      content: promoteContent,
    });
    setShowPromoteModal(false);
    setSelectedId(node.id);
    notify(`Promoted "${node.title}" to Knowledge Graph`);
    await refresh();
  };

  const handleCreateNode = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newNode.title.trim()) return;
    const created = await api.createNode({
      kind: newNode.kind,
      title: newNode.title,
      content: newNode.content,
      scope: newNode.scope || "global",
      source_agent: "user",
      status: "active",
      tags: newNode.tags
        .split(",")
        .map((t) => t.trim())
        .filter(Boolean),
    });
    setNewNode({ kind: "memory", title: "", content: "", scope: "global", tags: "" });
    setShowNewForm(false);
    setSelectedId(created.id);
    notify(`Created "${created.title}"`);
    await refresh();
  };

  const handleApprove = async (node: GraphNode) => {
    await api.updateNode({
      id: node.id,
      status: "active",
      reason: "approved from staging",
    });
    notify(`Approved "${node.title}"`);
    await refresh();
  };

  const handleArchive = async (node: GraphNode) => {
    await api.updateNode({
      id: node.id,
      status: "archived",
      reason: "archived",
    });
    notify(`Archived "${node.title}"`);
    await refresh();
  };

  const handleAddEdge = async () => {
    if (!selectedId || !edgeTarget) return;
    await api.createEdge({
      src_id: selectedId,
      dst_id: edgeTarget,
      rel: edgeRel,
    });
    setEdgeTarget("");
    notify("Link added");
    await refresh();
  };

  const handleExport = async () => {
    const md = await api.exportMarkdown(scopeFilter);
    setExportMd(md);
  };

  return (
    <div className="flex h-screen flex-col bg-zinc-950 text-zinc-100">
      {/* Header */}
      <header className="flex items-center justify-between border-b border-zinc-800 bg-zinc-950 px-4 py-2.5">
        <div className="flex items-center gap-3">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-600/20 text-indigo-400">
            <GitBranch size={18} />
          </div>
          <div>
            <h1 className="text-sm font-semibold tracking-tight">Context Hub</h1>
            <p className="text-[11px] text-zinc-400">
              {report
                ? `${report.total_sessions} real sessions · ${report.live_count} live · MCP :4717`
                : "Scanning local AI agents..."}
            </p>
          </div>
        </div>

        <nav className="flex items-center gap-1 rounded-lg border border-zinc-800 bg-zinc-900 p-0.5 text-xs">
          {(
            [
              ["sessions", "Sessions"],
              ["graph", "Graph"],
              ["staging", `Staging (${stats?.proposed_nodes ?? proposedNodes.length})`],
              ["memories", "Memories"],
              ["agents", "Agents & MCP"],
            ] as [Tab, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              onClick={() => setTab(id)}
              className={`rounded-md px-3 py-1.5 font-medium transition ${
                tab === id
                  ? "bg-indigo-600 text-white"
                  : "text-zinc-400 hover:text-zinc-100"
              }`}
            >
              {label}
            </button>
          ))}
        </nav>

        <div className="flex items-center gap-2">
          <button
            onClick={handleSyncToGraph}
            disabled={syncing}
            className="flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-600/20 px-3 py-1.5 text-xs font-medium text-indigo-200 hover:bg-indigo-600/30 disabled:opacity-50"
            title="Sync latest real sessions & projects from all detected agents into the SQLite graph"
          >
            <Sparkles size={13} /> {syncing ? "Syncing…" : "Sync to Graph"}
          </button>
          <button
            onClick={() => setShowNewForm(true)}
            className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
          >
            <Plus size={14} /> Node
          </button>
          <button
            onClick={() => {
              refresh();
              refreshSessions();
            }}
            className="rounded-lg border border-zinc-700 bg-zinc-900 p-1.5 text-zinc-300 hover:bg-zinc-800"
            title="Refresh all"
          >
            <RefreshCw size={14} className={scanning ? "animate-spin" : ""} />
          </button>
        </div>
      </header>

      <main className="flex min-h-0 flex-1 overflow-hidden">
        {/* TAB 1: REAL MULTI-AGENT SESSIONS MONITOR */}
        {tab === "sessions" && (
          <div className="flex h-full w-full gap-3 p-3">
            <div className="flex min-w-0 flex-1 flex-col gap-3">
              {/* KPI Strip */}
              <div className="grid grid-cols-2 gap-2.5 md:grid-cols-4">
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 px-3.5 py-2.5">
                  <div className="text-[11px] text-zinc-400">Sessions Scanned</div>
                  <div className="text-xl font-semibold">
                    {report?.total_sessions ?? 0}
                  </div>
                </div>
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 px-3.5 py-2.5">
                  <div className="text-[11px] text-zinc-400">Live (last 5m)</div>
                  <div className="flex items-center gap-2 text-xl font-semibold text-emerald-400">
                    {(report?.live_count ?? 0) > 0 && (
                      <span className="h-2.5 w-2.5 animate-pulse rounded-full bg-emerald-400" />
                    )}
                    {report?.live_count ?? 0}
                  </div>
                </div>
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 px-3.5 py-2.5">
                  <div className="text-[11px] text-zinc-400">Tokens (in+out)</div>
                  <div className="text-xl font-semibold text-sky-300">
                    {fmtTokens(report?.total_tokens ?? 0)}
                  </div>
                </div>
                <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 px-3.5 py-2.5">
                  <div className="text-[11px] text-zinc-400">Tracked Cost (OpenCode)</div>
                  <div className="text-xl font-semibold text-amber-300">
                    ${(report?.total_cost_usd ?? 0).toFixed(2)}
                  </div>
                </div>
              </div>

              {/* Filter Bar */}
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <div className="relative min-w-[220px] flex-1">
                  <Search
                    size={14}
                    className="absolute left-2.5 top-1/2 -translate-y-1/2 text-zinc-500"
                  />
                  <input
                    value={sessionQuery}
                    onChange={(e) => setSessionQuery(e.target.value)}
                    placeholder="Filter by title, project, folder, model…"
                    className="w-full rounded-lg border border-zinc-700 bg-zinc-900 py-1.5 pl-8 pr-3 text-xs outline-none focus:border-indigo-500"
                  />
                </div>
                <button
                  onClick={() => setAgentFilter("all")}
                  className={`rounded-full px-2.5 py-1 ${
                    agentFilter === "all"
                      ? "bg-zinc-100 text-zinc-950 font-medium"
                      : "bg-zinc-900 text-zinc-400 border border-zinc-800"
                  }`}
                >
                  All
                </button>
                {(report?.agents ?? []).map((b) => (
                  <button
                    key={b.agent}
                    onClick={() => setAgentFilter(b.agent)}
                    className={`flex items-center gap-1.5 rounded-full border px-2.5 py-1 capitalize ${
                      agentFilter === b.agent
                        ? "border-transparent bg-zinc-100 text-zinc-950 font-medium"
                        : "border-zinc-800 bg-zinc-900 text-zinc-300"
                    }`}
                  >
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: AGENT_COLORS[b.agent] ?? "#71717a" }}
                    />
                    {b.agent} ({b.sessions})
                  </button>
                ))}
                <button
                  onClick={() => setLiveOnly(!liveOnly)}
                  className={`rounded-full border px-2.5 py-1 ${
                    liveOnly
                      ? "border-emerald-500 bg-emerald-500/20 text-emerald-300"
                      : "border-zinc-800 bg-zinc-900 text-zinc-400"
                  }`}
                >
                  Live only
                </button>
              </div>

              {/* Session List */}
              <div className="min-h-0 flex-1 overflow-y-auto rounded-xl border border-zinc-800 bg-zinc-900/40">
                {filteredSessions.length === 0 ? (
                  <div className="flex h-full items-center justify-center text-sm text-zinc-500">
                    No matching sessions found.
                  </div>
                ) : (
                  <div className="divide-y divide-zinc-800/80">
                    {filteredSessions.map((s) => {
                      const active =
                        selectedSession?.id === s.id &&
                        selectedSession?.agent === s.agent;
                      const color = AGENT_COLORS[s.agent] ?? "#71717a";
                      return (
                        <button
                          key={`${s.agent}:${s.id}`}
                          onClick={() => setSelectedSession(s)}
                          className={`flex w-full items-center gap-3 px-3.5 py-2.5 text-left transition ${
                            active
                              ? "bg-indigo-600/15"
                              : "hover:bg-zinc-800/50"
                          }`}
                        >
                          <span
                            className="h-2.5 w-2.5 shrink-0 rounded-full"
                            style={{ backgroundColor: color }}
                          />
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              {s.is_live && (
                                <span className="rounded bg-emerald-500/20 px-1.5 py-0.5 text-[9px] font-bold uppercase text-emerald-300">
                                  LIVE
                                </span>
                              )}
                              <span className="truncate text-xs font-medium text-zinc-100">
                                {s.title}
                              </span>
                            </div>
                            <div className="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] text-zinc-400">
                              <span className="capitalize text-zinc-300">
                                {s.agent}
                              </span>
                              <span>·</span>
                              <span className="truncate max-w-[200px]">
                                {s.project}
                              </span>
                              <span>·</span>
                              <span className="text-zinc-500">{s.model}</span>
                            </div>
                          </div>
                          <div className="shrink-0 text-right text-[11px]">
                            <div className="text-zinc-300">
                              {s.input_tokens + s.output_tokens > 0
                                ? `${fmtTokens(s.input_tokens + s.output_tokens)} tok`
                                : s.message_count > 0
                                ? `${s.message_count} events`
                                : "—"}
                            </div>
                            <div className="text-zinc-500">
                              {s.cost_usd > 0 ? `$${s.cost_usd.toFixed(3)} · ` : ""}
                              {fmtRelative(s.updated_at)}
                            </div>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>

            {/* Session Inspector */}
            <aside className="flex w-96 shrink-0 flex-col overflow-y-auto rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
              {!selectedSession ? (
                <div className="flex h-full flex-col items-center justify-center text-center text-sm text-zinc-500">
                  <Layers className="mb-2 opacity-40" size={28} />
                  Click any real session to inspect its model, tokens, directory, preview, and promote insights straight into your Knowledge Graph.
                </div>
              ) : (
                <div className="flex flex-col gap-3">
                  <div>
                    <div className="mb-1.5 flex items-center gap-2">
                      <span
                        className="rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase"
                        style={{
                          backgroundColor: `${AGENT_COLORS[selectedSession.agent] ?? "#71717a"}25`,
                          color: AGENT_COLORS[selectedSession.agent] ?? "#a1a1aa",
                        }}
                      >
                        {selectedSession.agent}
                      </span>
                      {selectedSession.is_live && (
                        <span className="rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-emerald-300">
                          Live
                        </span>
                      )}
                    </div>
                    <h2 className="text-sm font-semibold leading-snug">
                      {selectedSession.title}
                    </h2>
                    <p className="mt-1 break-all text-[11px] text-zinc-400">
                      {selectedSession.directory || selectedSession.project}
                    </p>
                  </div>

                  <div className="grid grid-cols-2 gap-2 text-xs">
                    <div className="rounded-lg bg-zinc-950 p-2">
                      <div className="text-[10px] text-zinc-500">Model</div>
                      <div className="truncate font-medium">
                        {selectedSession.model}
                      </div>
                    </div>
                    <div className="rounded-lg bg-zinc-950 p-2">
                      <div className="text-[10px] text-zinc-500">Cost</div>
                      <div className="font-medium text-amber-300">
                        ${selectedSession.cost_usd.toFixed(4)}
                      </div>
                    </div>
                    <div className="rounded-lg bg-zinc-950 p-2">
                      <div className="text-[10px] text-zinc-500">Input / Output</div>
                      <div className="font-medium">
                        {fmtTokens(selectedSession.input_tokens)} /{" "}
                        {fmtTokens(selectedSession.output_tokens)}
                      </div>
                    </div>
                    <div className="rounded-lg bg-zinc-950 p-2">
                      <div className="text-[10px] text-zinc-500">Cache Read</div>
                      <div className="font-medium text-sky-300">
                        {fmtTokens(selectedSession.cache_read_tokens)}
                      </div>
                    </div>
                  </div>

                  <button
                    onClick={() => handleOpenPromote(selectedSession)}
                    className="flex items-center justify-center gap-1.5 rounded-lg bg-indigo-600 py-2 text-xs font-medium text-white hover:bg-indigo-500"
                  >
                    <BookmarkPlus size={14} /> Promote to Memory Graph
                  </button>
                  <button
                    onClick={() => {
                      const md = [
                        `# Session Handoff: ${selectedSession.title}`,
                        `- **Agent:** ${selectedSession.agent} | **Model:** ${selectedSession.model}`,
                        `- **Project:** ${selectedSession.project}`,
                        `- **Directory:** \`${selectedSession.directory || selectedSession.project}\``,
                        `- **Tokens:** ${selectedSession.input_tokens} in / ${selectedSession.output_tokens} out (cache ${selectedSession.cache_read_tokens})`,
                        selectedSession.cost_usd > 0
                          ? `- **Cost:** $${selectedSession.cost_usd.toFixed(4)}`
                          : "",
                        "",
                        "## Key Transcript Excerpts",
                        ...sessionPreview.map((l) => `- ${l}`),
                      ]
                        .filter(Boolean)
                        .join("\n");
                      navigator.clipboard.writeText(md);
                      notify("Copied Cross-Agent Handoff Markdown!");
                    }}
                    className="flex items-center justify-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-800 py-1.5 text-xs font-medium text-zinc-200 hover:bg-zinc-700"
                  >
                    <Copy size={13} /> Copy Handoff Pack
                  </button>

                  <div className="border-t border-zinc-800 pt-3">
                    <h3 className="mb-2 text-xs font-semibold text-zinc-300">
                      Transcript Preview
                    </h3>
                    {loadingPreview ? (
                      <p className="text-xs text-zinc-500">Reading log…</p>
                    ) : sessionPreview.length === 0 ? (
                      <p className="text-xs text-zinc-500">
                        No text snippets extracted for this session.
                      </p>
                    ) : (
                      <div className="flex flex-col gap-1.5">
                        {sessionPreview.map((line, i) => (
                          <div
                            key={i}
                            className="rounded-md border border-zinc-800 bg-zinc-950 p-2 text-[11px] leading-relaxed text-zinc-300"
                          >
                            {line}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              )}
            </aside>
          </div>
        )}

        {/* TAB 2: GRAPH EXPLORER */}
        {tab === "graph" && (
          <div className="flex h-full w-full gap-3 p-3">
            <div className="flex min-w-0 flex-1 flex-col gap-2">
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <select
                  value={scopeFilter}
                  onChange={(e) => setScopeFilter(e.target.value)}
                  className="rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1 text-zinc-200"
                >
                  <option value="all">All scopes</option>
                  {allScopes.map((s) => (
                    <option key={s} value={s}>
                      {s}
                    </option>
                  ))}
                </select>
                <select
                  value={kindFilter}
                  onChange={(e) => setKindFilter(e.target.value)}
                  className="rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1 text-zinc-200"
                >
                  <option value="all">All kinds</option>
                  {Object.keys(KIND_COLORS).map((k) => (
                    <option key={k} value={k}>
                      {k}
                    </option>
                  ))}
                </select>
                <select
                  value={statusFilter}
                  onChange={(e) => setStatusFilter(e.target.value)}
                  className="rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1 text-zinc-200"
                >
                  <option value="all">All statuses</option>
                  <option value="active">active</option>
                  <option value="proposed">proposed</option>
                  <option value="archived">archived</option>
                </select>
                <label className="flex cursor-pointer items-center gap-1.5 rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1 text-zinc-300">
                  <input
                    type="checkbox"
                    checked={hideSessions}
                    onChange={(e) => setHideSessions(e.target.checked)}
                  />
                  Hide sessions
                </label>
                <button
                  onClick={async () => {
                    const added = await api.autoLinkGraph();
                    notify(
                      added > 0
                        ? `Auto-linked ${added} cross-agent SIMILAR_TO connection(s)`
                        : "No new cross-agent links found yet"
                    );
                    await refresh();
                  }}
                  className="flex items-center gap-1 rounded-md border border-indigo-500/40 bg-indigo-600/20 px-2.5 py-1 text-indigo-200 hover:bg-indigo-600/30"
                >
                  <Link2 size={12} /> Auto-Link Dots
                </button>
                <span className="ml-auto text-zinc-500">
                  {nodes.length} nodes · {edges.length} edges
                </span>
              </div>

              <div className="min-h-0 flex-1">
                <GraphView
                  nodes={hideSessions ? nodes.filter((n) => n.kind !== "session") : nodes}
                  edges={
                    hideSessions
                      ? edges.filter((e) => {
                          const s = nodeById.get(e.src_id);
                          const d = nodeById.get(e.dst_id);
                          return s?.kind !== "session" && d?.kind !== "session";
                        })
                      : edges
                  }
                  selectedId={selectedId}
                  onSelect={setSelectedId}
                />
              </div>
            </div>

            <aside className="flex w-88 shrink-0 flex-col overflow-y-auto rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
              {!selectedNode ? (
                <div className="flex h-full flex-col items-center justify-center text-center text-sm text-zinc-500">
                  <GitBranch className="mb-2 opacity-40" size={28} />
                  Click any node to inspect its content, provenance, connected dots, and rollback history.
                </div>
              ) : (
                <div className="flex flex-col gap-4">
                  <div>
                    <div className="mb-1.5 flex items-center gap-2">
                      <span
                        className="rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase"
                        style={{
                          backgroundColor: `${KIND_COLORS[selectedNode.kind] ?? "#71717a"}25`,
                          color: KIND_COLORS[selectedNode.kind] ?? "#a1a1aa",
                        }}
                      >
                        {selectedNode.kind}
                      </span>
                      <span
                        className={`rounded px-1.5 py-0.5 text-[10px] font-medium uppercase ${
                          selectedNode.status === "proposed"
                            ? "bg-amber-500/20 text-amber-300"
                            : selectedNode.status === "archived"
                            ? "bg-zinc-700 text-zinc-300"
                            : "bg-emerald-500/20 text-emerald-300"
                        }`}
                      >
                        {selectedNode.status}
                      </span>
                    </div>
                    <h2 className="text-base font-semibold leading-snug">
                      {selectedNode.title}
                    </h2>
                    <p className="mt-1 text-[11px] text-zinc-400">
                      Scope: <span className="text-zinc-200">{selectedNode.scope}</span> · Source:{" "}
                      <span className="text-zinc-200">{selectedNode.source_agent}</span>
                    </p>
                  </div>

                  <p className="whitespace-pre-wrap rounded-lg border border-zinc-800 bg-zinc-950 p-3 text-xs leading-relaxed text-zinc-300">
                    {selectedNode.content}
                  </p>

                  <div className="flex gap-2">
                    <button
                      onClick={() => {
                        if (editingNode) {
                          setEditingNode(false);
                        } else {
                          setEditTitle(selectedNode.title);
                          setEditContent(selectedNode.content);
                          setEditScope(selectedNode.scope);
                          setEditTags(selectedNode.tags.join(", "));
                          setEditingNode(true);
                        }
                      }}
                      className="flex items-center justify-center gap-1 rounded-lg border border-zinc-700 bg-zinc-800 px-2.5 py-1.5 text-xs text-zinc-200 hover:bg-zinc-700"
                      title="Edit node (saves rollback snapshot)"
                    >
                      <Edit3 size={13} /> Edit
                    </button>
                    {selectedNode.status === "proposed" && (
                      <button
                        onClick={() => handleApprove(selectedNode)}
                        className="flex flex-1 items-center justify-center gap-1 rounded-lg bg-emerald-600 py-1.5 text-xs font-medium text-white hover:bg-emerald-500"
                      >
                        <Check size={13} /> Approve
                      </button>
                    )}
                    {selectedNode.status !== "archived" && (
                      <button
                        onClick={() => handleArchive(selectedNode)}
                        className="flex-1 rounded-lg border border-zinc-700 bg-zinc-800 py-1.5 text-xs text-zinc-200 hover:bg-zinc-700"
                      >
                        Archive
                      </button>
                    )}
                    <button
                      onClick={async () => {
                        await api.deleteNode(selectedNode.id);
                        setSelectedId(null);
                        setEditingNode(false);
                        notify("Deleted node");
                        await refresh();
                      }}
                      className="rounded-lg border border-rose-800/60 bg-rose-950/50 px-2.5 py-1.5 text-xs text-rose-300 hover:bg-rose-900/50"
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>

                  {editingNode && (
                    <div className="flex flex-col gap-2 rounded-lg border border-indigo-500/40 bg-zinc-950 p-2.5 text-xs">
                      <input
                        value={editTitle}
                        onChange={(e) => setEditTitle(e.target.value)}
                        placeholder="Title"
                        className="rounded border border-zinc-700 bg-zinc-900 px-2 py-1"
                      />
                      <input
                        value={editScope}
                        onChange={(e) => setEditScope(e.target.value)}
                        placeholder="Scope"
                        className="rounded border border-zinc-700 bg-zinc-900 px-2 py-1"
                      />
                      <textarea
                        rows={4}
                        value={editContent}
                        onChange={(e) => setEditContent(e.target.value)}
                        className="rounded border border-zinc-700 bg-zinc-900 px-2 py-1"
                      />
                      <input
                        value={editTags}
                        onChange={(e) => setEditTags(e.target.value)}
                        placeholder="tags, comma, separated"
                        className="rounded border border-zinc-700 bg-zinc-900 px-2 py-1"
                      />
                      <button
                        onClick={async () => {
                          await api.updateNode({
                            id: selectedNode.id,
                            title: editTitle,
                            content: editContent,
                            scope: editScope || "global",
                            tags: editTags
                              .split(",")
                              .map((t) => t.trim())
                              .filter(Boolean),
                            reason: "inline edit",
                          });
                          setEditingNode(false);
                          notify("Saved changes (rollback snapshot created)");
                          await refresh();
                        }}
                        className="rounded bg-indigo-600 py-1 font-medium text-white hover:bg-indigo-500"
                      >
                        Save Node
                      </button>
                    </div>
                  )}

                  <div className="border-t border-zinc-800 pt-3">
                    <h3 className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-zinc-300">
                      <Link2 size={13} /> Connected Dots ({selectedEdges.length})
                    </h3>
                    <div className="flex flex-col gap-1.5">
                      {selectedEdges.map((e) => {
                        const isOut = e.src_id === selectedNode.id;
                        const other = nodeById.get(isOut ? e.dst_id : e.src_id);
                        return (
                          <div
                            key={e.id}
                            className="flex items-center justify-between gap-2 rounded-md border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-[11px]"
                          >
                            <button
                              onClick={() => other && setSelectedId(other.id)}
                              className="truncate text-left hover:text-indigo-300"
                            >
                              <span className="text-zinc-500">
                                {isOut ? "→" : "←"} {e.rel}:{" "}
                              </span>
                              <span className="text-zinc-200">
                                {other?.title ?? "(missing)"}
                              </span>
                            </button>
                            <button
                              onClick={async () => {
                                await api.deleteEdge(e.id);
                                await refresh();
                              }}
                              className="text-zinc-500 hover:text-rose-400"
                            >
                              <X size={12} />
                            </button>
                          </div>
                        );
                      })}
                    </div>

                    <div className="mt-2.5 flex flex-col gap-1.5">
                      <div className="flex gap-1.5">
                        <select
                          value={edgeRel}
                          onChange={(e) => setEdgeRel(e.target.value)}
                          className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1 text-[11px]"
                        >
                          {EDGE_RELS.map((r) => (
                            <option key={r} value={r}>
                              {r}
                            </option>
                          ))}
                        </select>
                        <select
                          value={edgeTarget}
                          onChange={(e) => setEdgeTarget(e.target.value)}
                          className="min-w-0 flex-1 rounded border border-zinc-700 bg-zinc-950 px-2 py-1 text-[11px]"
                        >
                          <option value="">Link to node…</option>
                          {nodes
                            .filter((n) => n.id !== selectedNode.id)
                            .map((n) => (
                              <option key={n.id} value={n.id}>
                                {n.title}
                              </option>
                            ))}
                        </select>
                      </div>
                      <button
                        disabled={!edgeTarget}
                        onClick={handleAddEdge}
                        className="rounded bg-zinc-800 py-1 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700 disabled:opacity-40"
                      >
                        Add Connection
                      </button>
                    </div>
                  </div>

                  {snapshots.length > 0 && (
                    <div className="border-t border-zinc-800 pt-3">
                      <h3 className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-zinc-300">
                        <History size={13} /> Snapshots ({snapshots.length})
                      </h3>
                      <div className="flex flex-col gap-1">
                        {snapshots.map((sn) => (
                          <div
                            key={sn.id}
                            className="flex items-center justify-between rounded bg-zinc-950 px-2 py-1 text-[11px]"
                          >
                            <span className="text-zinc-400">
                              {sn.reason} · {sn.created_at.slice(0, 16).replace("T", " ")}
                            </span>
                            <button
                              onClick={async () => {
                                await api.rollbackSnapshot(sn.id);
                                notify("Rolled back node");
                                await refresh();
                              }}
                              className="text-indigo-400 hover:underline"
                            >
                              Restore
                            </button>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              )}
            </aside>
          </div>
        )}

        {/* TAB 3: STAGING */}
        {tab === "staging" && (
          <div className="mx-auto w-full max-w-4xl overflow-y-auto p-6">
            <h2 className="text-lg font-semibold">Staging / Approval Queue</h2>
            <p className="mb-4 text-xs text-zinc-400">
              Agent writes via MCP <code>context_propose</code> land here first so nothing silently pollutes or overwrites your graph.
            </p>
            {proposedNodes.length === 0 ? (
              <div className="rounded-xl border border-dashed border-zinc-800 p-10 text-center text-sm text-zinc-500">
                Queue is empty. All agent memories are reviewed.
              </div>
            ) : (
              <div className="flex flex-col gap-3">
                {proposedNodes.map((n) => (
                  <div
                    key={n.id}
                    className="rounded-xl border border-amber-500/30 bg-zinc-900/70 p-4"
                  >
                    <div className="flex items-start justify-between gap-4">
                      <div>
                        <span className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-amber-300">
                          {n.kind} · from {n.source_agent}
                        </span>
                        <h3 className="mt-1.5 text-sm font-semibold">{n.title}</h3>
                        <p className="mt-1 text-xs leading-relaxed text-zinc-300">
                          {n.content}
                        </p>
                      </div>
                      <div className="flex shrink-0 gap-2">
                        <button
                          onClick={() => handleApprove(n)}
                          className="flex items-center gap-1 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-500"
                        >
                          <Check size={14} /> Approve
                        </button>
                        <button
                          onClick={async () => {
                            await api.deleteNode(n.id);
                            notify("Rejected proposal");
                            await refresh();
                          }}
                          className="flex items-center gap-1 rounded-lg border border-rose-800 bg-rose-950/60 px-3 py-1.5 text-xs text-rose-300 hover:bg-rose-900/60"
                        >
                          <X size={14} /> Reject
                        </button>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* TAB 4: MEMORIES */}
        {tab === "memories" && (
          <div className="mx-auto flex w-full max-w-5xl flex-col gap-4 overflow-y-auto p-6">
            <div className="flex items-center gap-2">
              <div className="relative flex-1">
                <Search
                  size={15}
                  className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500"
                />
                <input
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  placeholder="Instant SQLite FTS5 search across memories, decisions, sessions…"
                  className="w-full rounded-lg border border-zinc-700 bg-zinc-900 py-2 pl-9 pr-3 text-sm outline-none focus:border-indigo-500"
                />
              </div>
              <button
                onClick={handleExport}
                className="flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs text-zinc-200 hover:bg-zinc-800"
              >
                <FileDown size={14} /> Export AGENTS.md
              </button>
            </div>

            <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
              {searchResults.map((n) => (
                <div
                  key={n.id}
                  onClick={() => {
                    setSelectedId(n.id);
                    setTab("graph");
                  }}
                  className="cursor-pointer rounded-xl border border-zinc-800 bg-zinc-900/60 p-3.5 transition hover:border-indigo-500/60"
                >
                  <div className="mb-1 flex items-center justify-between">
                    <span
                      className="text-[10px] font-semibold uppercase"
                      style={{ color: KIND_COLORS[n.kind] ?? "#a1a1aa" }}
                    >
                      {n.kind}
                    </span>
                    <span className="text-[10px] text-zinc-500">{n.scope}</span>
                  </div>
                  <h3 className="text-sm font-medium">{n.title}</h3>
                  <p className="mt-1 line-clamp-2 text-xs text-zinc-400">
                    {n.content}
                  </p>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* TAB 5: AGENTS & MCP */}
        {tab === "agents" && (
          <div className="mx-auto flex w-full max-w-4xl flex-col gap-5 overflow-y-auto p-6">
            <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
              <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
                <h2 className="mb-1 flex items-center gap-2 text-sm font-semibold">
                  <Database size={15} className="text-indigo-400" /> Local Graph Store
                </h2>
                <p className="break-all text-xs text-zinc-400">
                  {stats?.db_path ?? "-"}
                </p>
                <div className="mt-3 grid grid-cols-3 gap-2 text-center">
                  <div className="rounded-lg bg-zinc-950 p-2">
                    <div className="text-lg font-semibold">{stats?.total_nodes ?? 0}</div>
                    <div className="text-[10px] text-zinc-500">Nodes</div>
                  </div>
                  <div className="rounded-lg bg-zinc-950 p-2">
                    <div className="text-lg font-semibold">{stats?.total_edges ?? 0}</div>
                    <div className="text-[10px] text-zinc-500">Edges</div>
                  </div>
                  <div className="rounded-lg bg-zinc-950 p-2">
                    <div className="text-lg font-semibold text-amber-300">
                      {stats?.proposed_nodes ?? 0}
                    </div>
                    <div className="text-[10px] text-zinc-500">Queued</div>
                  </div>
                </div>
              </div>

              <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
                <div className="mb-1 flex items-center justify-between">
                  <h2 className="text-sm font-semibold">Shared MCP Endpoint</h2>
                  <button
                    onClick={() => {
                      if (mcpInfo) {
                        navigator.clipboard.writeText(
                          JSON.stringify(mcpInfo.claude_snippet, null, 2)
                        );
                        notify("Copied MCP config snippet");
                      }
                    }}
                    className="flex items-center gap-1 rounded bg-zinc-800 px-2 py-1 text-[11px] hover:bg-zinc-700"
                  >
                    <Copy size={12} /> Copy JSON
                  </button>
                </div>
                <p className="mb-2 text-xs text-emerald-400">
                  ● Listening on {mcpInfo?.url ?? "http://127.0.0.1:4717/mcp"}
                </p>
                <pre className="overflow-x-auto rounded-lg bg-zinc-950 p-2.5 text-[11px] text-zinc-300">
                  {JSON.stringify(mcpInfo?.claude_snippet ?? {}, null, 2)}
                </pre>
              </div>
            </div>

            <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
              <h2 className="mb-1 text-sm font-semibold">
                One-Click MCP Client Registration
              </h2>
              <p className="mb-3 text-xs text-zinc-400">
                Creates a <code>.bak</code> backup before modifying any config file. Never touches existing servers.
              </p>
              <div className="flex flex-col gap-2">
                {mcpClients.map((c) => (
                  <div
                    key={c.id}
                    className="flex flex-col gap-1.5 rounded-lg border border-zinc-800 bg-zinc-950 p-3 text-xs"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div>
                        <span className="font-semibold text-zinc-100">{c.name}</span>{" "}
                        {c.configured ? (
                          <span className="rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-300">
                            registered
                          </span>
                        ) : c.exists ? (
                          <span className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] text-amber-300">
                            not configured
                          </span>
                        ) : (
                          <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-400">
                            file missing
                          </span>
                        )}
                      </div>
                      <div className="flex gap-1.5">
                        {c.patchable && !c.configured && (
                          <button
                            onClick={async () => {
                              try {
                                const msg = await api.patchMcpClient(c.id);
                                notify(msg);
                                await refresh();
                              } catch (err) {
                                notify(`Patch error: ${String(err)}`);
                              }
                            }}
                            className="rounded bg-indigo-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-indigo-500"
                          >
                            Register
                          </button>
                        )}
                        {c.patchable && c.configured && (
                          <button
                            onClick={async () => {
                              try {
                                const msg = await api.removeMcpClient(c.id);
                                notify(msg);
                                await refresh();
                              } catch (err) {
                                notify(`Remove error: ${String(err)}`);
                              }
                            }}
                            className="rounded border border-rose-800 px-2.5 py-1 text-[11px] text-rose-300 hover:bg-rose-950"
                          >
                            Remove
                          </button>
                        )}
                        <button
                          onClick={() => {
                            navigator.clipboard.writeText(c.snippet);
                            notify(`Copied ${c.name} snippet`);
                          }}
                          className="rounded bg-zinc-800 px-2 py-1 text-[11px] hover:bg-zinc-700"
                        >
                          Copy
                        </button>
                      </div>
                    </div>
                    <div className="truncate text-[10px] text-zinc-500">{c.path}</div>
                  </div>
                ))}
              </div>
            </div>

            <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
              <div className="mb-2 flex items-center justify-between">
                <h2 className="flex items-center gap-2 text-sm font-semibold">
                  <Play size={14} className="text-sky-400" /> Live MCP Playground & Token Meter
                </h2>
                {pgTokens > 0 && (
                  <span className="rounded bg-sky-500/20 px-2 py-0.5 text-[10px] font-semibold text-sky-300">
                    ~{pgTokens} est. tokens
                  </span>
                )}
              </div>
              <div className="flex flex-wrap gap-2 text-xs">
                <select
                  value={pgTool}
                  onChange={(e) => setPgTool(e.target.value)}
                  className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1.5"
                >
                  <option value="context_search">context_search</option>
                  <option value="context_trace">context_trace</option>
                  <option value="context_neighbors">context_neighbors (node_id)</option>
                </select>
                <input
                  value={pgArg}
                  onChange={(e) => setPgArg(e.target.value)}
                  placeholder="Query or node_id…"
                  className="min-w-[180px] flex-1 rounded border border-zinc-700 bg-zinc-950 px-2.5 py-1.5"
                />
                <button
                  disabled={pgRunning}
                  onClick={async () => {
                    setPgRunning(true);
                    try {
                      const args =
                        pgTool === "context_search"
                          ? { query: pgArg, source_agent: "playground" }
                          : pgTool === "context_trace"
                          ? { topic: pgArg, source_agent: "playground" }
                          : { node_id: pgArg, depth: 2, source_agent: "playground" };
                      const res = await fetch(
                        mcpInfo?.url ?? "http://127.0.0.1:4717/mcp",
                        {
                          method: "POST",
                          headers: { "Content-Type": "application/json" },
                          body: JSON.stringify({
                            jsonrpc: "2.0",
                            id: Date.now(),
                            method: "tools/call",
                            params: { name: pgTool, arguments: args },
                          }),
                        }
                      );
                      const data = await res.json();
                      const text =
                        data?.result?.content?.[0]?.text ??
                        JSON.stringify(data, null, 2);
                      setPgOutput(text);
                      setPgTokens(Math.max(1, Math.ceil(text.length / 4)));
                      await refresh();
                    } catch (err) {
                      setPgOutput(`MCP request failed: ${String(err)}`);
                    } finally {
                      setPgRunning(false);
                    }
                  }}
                  className="rounded bg-sky-600 px-3 py-1.5 font-medium text-white hover:bg-sky-500 disabled:opacity-50"
                >
                  {pgRunning ? "Running…" : "Run Tool"}
                </button>
              </div>
              {pgOutput && (
                <pre className="mt-2.5 max-h-56 overflow-auto rounded-lg bg-zinc-950 p-2.5 text-[11px] text-zinc-300">
                  {pgOutput}
                </pre>
              )}
            </div>

            <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4">
              <h2 className="mb-3 flex items-center gap-2 text-sm font-semibold">
                <Activity size={15} className="text-emerald-400" /> Live Agent Activity Log
              </h2>
              <div className="flex flex-col gap-1.5">
                {events.map((ev) => (
                  <div
                    key={ev.id}
                    className="flex items-center justify-between rounded-lg bg-zinc-950 px-3 py-2 text-xs"
                  >
                    <div>
                      <span className="font-semibold text-indigo-400">
                        {ev.agent}
                      </span>{" "}
                      <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-300">
                        {ev.tool}
                      </span>{" "}
                      <span className="text-zinc-300">{ev.query_summary}</span>
                    </div>
                    <span className="text-[10px] text-zinc-500">
                      {ev.created_at.slice(0, 19).replace("T", " ")}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}
      </main>

      {/* Promote Session to Memory Modal */}
      {showPromoteModal && selectedSession && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
          <form
            onSubmit={handleConfirmPromote}
            className="w-full max-w-lg rounded-xl border border-zinc-700 bg-zinc-900 p-5 shadow-2xl"
          >
            <h2 className="mb-1 text-base font-semibold">
              Promote Session to Knowledge Graph
            </h2>
            <p className="mb-3 text-xs text-zinc-400">
              Links directly to <b>{selectedSession.agent}</b> session in{" "}
              <b>{selectedSession.project}</b> so all other agents can recall it.
            </p>
            <div className="flex flex-col gap-2.5 text-xs">
              <select
                value={promoteKind}
                onChange={(e) => setPromoteKind(e.target.value)}
                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
              >
                <option value="decision">decision</option>
                <option value="memory">memory</option>
                <option value="error">error</option>
              </select>
              <input
                required
                value={promoteTitle}
                onChange={(e) => setPromoteTitle(e.target.value)}
                placeholder="Memory title"
                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
              />
              <textarea
                rows={5}
                value={promoteContent}
                onChange={(e) => setPromoteContent(e.target.value)}
                placeholder="What should other agents remember from this session?"
                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
              />
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowPromoteModal(false)}
                className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
              >
                Save & Link
              </button>
            </div>
          </form>
        </div>
      )}

      {/* New Node Modal */}
      {showNewForm && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
          <form
            onSubmit={handleCreateNode}
            className="w-full max-w-lg rounded-xl border border-zinc-700 bg-zinc-900 p-5 shadow-2xl"
          >
            <h2 className="mb-3 text-base font-semibold">Add Graph Node</h2>
            <div className="flex flex-col gap-2.5 text-xs">
              <div className="grid grid-cols-2 gap-2">
                <select
                  value={newNode.kind}
                  onChange={(e) => setNewNode({ ...newNode, kind: e.target.value })}
                  className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
                >
                  {Object.keys(KIND_COLORS).map((k) => (
                    <option key={k} value={k}>
                      {k}
                    </option>
                  ))}
                </select>
                <input
                  value={newNode.scope}
                  onChange={(e) => setNewNode({ ...newNode, scope: e.target.value })}
                  placeholder="Scope (e.g. global, context-hub)"
                  className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
                />
              </div>
              <input
                required
                value={newNode.title}
                onChange={(e) => setNewNode({ ...newNode, title: e.target.value })}
                placeholder="Title"
                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
              />
              <textarea
                rows={4}
                value={newNode.content}
                onChange={(e) => setNewNode({ ...newNode, content: e.target.value })}
                placeholder="Details, rule, error fix, or decision rationale..."
                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
              />
              <input
                value={newNode.tags}
                onChange={(e) => setNewNode({ ...newNode, tags: e.target.value })}
                placeholder="Tags (comma-separated)"
                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2"
              />
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowNewForm(false)}
                className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
              >
                Create Node
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Markdown Export Modal */}
      {exportMd !== null && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
          <div className="flex max-h-[80vh] w-full max-w-2xl flex-col rounded-xl border border-zinc-700 bg-zinc-900 p-5 shadow-2xl">
            <div className="mb-3 flex items-center justify-between">
              <h2 className="text-base font-semibold">AGENTS.md / CLAUDE.md Export</h2>
              <button onClick={() => setExportMd(null)}>
                <X size={16} />
              </button>
            </div>
            <pre className="min-h-0 flex-1 overflow-auto rounded-lg bg-zinc-950 p-3 text-xs text-zinc-300">
              {exportMd}
            </pre>
            <div className="mt-3 flex justify-end gap-2">
              <button
                onClick={() => {
                  navigator.clipboard.writeText(exportMd);
                  notify("Copied Markdown export");
                }}
                className="flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
              >
                <Copy size={13} /> Copy Markdown
              </button>
            </div>
          </div>
        </div>
      )}

      {toast && (
        <div className="fixed bottom-4 left-1/2 z-50 -translate-x-1/2 rounded-lg border border-zinc-700 bg-zinc-900 px-4 py-2 text-xs text-zinc-100 shadow-lg">
          {toast}
        </div>
      )}

      <footer className="flex shrink-0 items-center justify-end border-t border-zinc-800/80 px-4 py-1 text-[10.5px] text-zinc-500">
        <span>
          Recall v0.1.0 · Built by{" "}
          <a
            href="https://aakarshgoyal.in"
            onClick={(e) => {
              e.preventDefault();
              invoke("open_url", { url: "https://aakarshgoyal.in" }).catch(() => {});
            }}
            className="cursor-pointer text-zinc-300 underline decoration-zinc-600 underline-offset-2 hover:text-white"
          >
            Aakarsh Goyal
          </a>
        </span>
      </footer>
    </div>
  );
}
