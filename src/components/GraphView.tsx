import React, { useEffect, useMemo, useRef, useState } from "react";
import { GraphEdge, GraphNode, KIND_COLORS } from "../types";

interface Props {
  nodes: GraphNode[];
  edges: GraphEdge[];
  selectedId: string | null;
  onSelect: (id: string | null) => void;
}

interface Pos {
  x: number;
  y: number;
  vx: number;
  vy: number;
}

export const GraphView: React.FC<Props> = ({
  nodes,
  edges,
  selectedId,
  onSelect,
}) => {
  const [positions, setPositions] = useState<Record<string, Pos>>({});
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [zoom, setZoom] = useState(1);
  const [draggingNode, setDraggingNode] = useState<string | null>(null);
  const [panning, setPanning] = useState(false);
  const lastMouse = useRef({ x: 0, y: 0 });
  const svgRef = useRef<SVGSVGElement | null>(null);

  // Compute clean initial circular + spring layout whenever node set changes
  useEffect(() => {
    setPositions((prev) => {
      const next: Record<string, Pos> = {};
      const count = Math.max(nodes.length, 1);
      nodes.forEach((n, i) => {
        if (prev[n.id]) {
          next[n.id] = { ...prev[n.id] };
        } else {
          const angle = (i / count) * Math.PI * 2;
          const r = Math.min(220, 70 + count * 18);
          next[n.id] = {
            x: 420 + Math.cos(angle) * r,
            y: 300 + Math.sin(angle) * r,
            vx: 0,
            vy: 0,
          };
        }
      });

      // Run 90 lightweight deterministic force iterations for crisp spacing
      for (let step = 0; step < 90; step++) {
        // Repulsion between nodes
        for (let i = 0; i < nodes.length; i++) {
          for (let j = i + 1; j < nodes.length; j++) {
            const a = next[nodes[i].id];
            const b = next[nodes[j].id];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let dist = Math.hypot(dx, dy) || 0.01;
            const rep = 4200 / (dist * dist);
            const fx = (dx / dist) * rep;
            const fy = (dy / dist) * rep;
            a.vx -= fx;
            a.vy -= fy;
            b.vx += fx;
            b.vy += fy;
          }
        }
        // Spring attraction along edges
        for (const e of edges) {
          const a = next[e.src_id];
          const b = next[e.dst_id];
          if (!a || !b) continue;
          const dx = b.x - a.x;
          const dy = b.y - a.y;
          const dist = Math.hypot(dx, dy) || 0.01;
          const target = 165;
          const pull = (dist - target) * 0.04;
          const fx = (dx / dist) * pull;
          const fy = (dy / dist) * pull;
          a.vx += fx;
          a.vy += fy;
          b.vx -= fx;
          b.vy -= fy;
        }
        // Center gravity + damping
        for (const n of nodes) {
          const p = next[n.id];
          p.vx += (420 - p.x) * 0.008;
          p.vy += (300 - p.y) * 0.008;
          p.vx *= 0.8;
          p.vy *= 0.8;
          p.x += p.vx;
          p.y += p.vy;
        }
      }
      return next;
    });
  }, [nodes, edges]);

  const connectedToSelected = useMemo(() => {
    const s = new Set<string>();
    if (!selectedId) return s;
    s.add(selectedId);
    for (const e of edges) {
      if (e.src_id === selectedId) s.add(e.dst_id);
      if (e.dst_id === selectedId) s.add(e.src_id);
    }
    return s;
  }, [selectedId, edges]);

  const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    const dx = e.clientX - lastMouse.current.x;
    const dy = e.clientY - lastMouse.current.y;
    lastMouse.current = { x: e.clientX, y: e.clientY };

    if (draggingNode) {
      setPositions((prev) => {
        const cur = prev[draggingNode];
        if (!cur) return prev;
        return {
          ...prev,
          [draggingNode]: {
            ...cur,
            x: cur.x + dx / zoom,
            y: cur.y + dy / zoom,
          },
        };
      });
    } else if (panning) {
      setPan((p) => ({ x: p.x + dx, y: p.y + dy }));
    }
  };

  const handleWheel = (e: React.WheelEvent<SVGSVGElement>) => {
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.1 : 0.9;
    setZoom((z) => Math.min(2.6, Math.max(0.35, z * factor)));
  };

  return (
    <div className="relative h-full w-full overflow-hidden rounded-xl border border-zinc-800 bg-zinc-950">
      {/* Subtle legend */}
      <div className="pointer-events-none absolute left-3 top-3 z-10 flex flex-wrap gap-2 rounded-lg border border-zinc-800/80 bg-zinc-900/85 px-2.5 py-1.5 text-[11px] text-zinc-300 backdrop-blur">
        {Object.entries(KIND_COLORS).map(([kind, color]) => (
          <span key={kind} className="flex items-center gap-1 capitalize">
            <span
              className="inline-block h-2.5 w-2.5 rounded-full"
              style={{ backgroundColor: color }}
            />
            {kind}
          </span>
        ))}
        <span className="flex items-center gap-1 text-amber-300">
          <span className="inline-block h-2.5 w-2.5 rounded-full border border-dashed border-amber-400" />
          proposed
        </span>
      </div>

      <div className="absolute bottom-3 right-3 z-10 flex gap-1">
        <button
          className="rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-300 hover:bg-zinc-800"
          onClick={() => {
            setPan({ x: 0, y: 0 });
            setZoom(1);
          }}
        >
          Reset View
        </button>
      </div>

      {nodes.length === 0 ? (
        <div className="flex h-full items-center justify-center text-sm text-zinc-500">
          No nodes match the current filter.
        </div>
      ) : (
        <svg
          ref={svgRef}
          className="h-full w-full cursor-grab active:cursor-grabbing"
          onMouseDown={(e) => {
            lastMouse.current = { x: e.clientX, y: e.clientY };
            if (e.target === svgRef.current) {
              setPanning(true);
              onSelect(null);
            }
          }}
          onMouseMove={handleMouseMove}
          onMouseUp={() => {
            setDraggingNode(null);
            setPanning(false);
          }}
          onMouseLeave={() => {
            setDraggingNode(null);
            setPanning(false);
          }}
          onWheel={handleWheel}
        >
          <defs>
            <pattern
              id="grid"
              width="36"
              height="36"
              patternUnits="userSpaceOnUse"
            >
              <path
                d="M 36 0 L 0 0 0 36"
                fill="none"
                stroke="#18181b"
                strokeWidth="1"
              />
            </pattern>
            <marker
              id="arrow"
              viewBox="0 0 10 10"
              refX="22"
              refY="5"
              markerWidth="6"
              markerHeight="6"
              orient="auto-start-reverse"
            >
              <path d="M 0 0 L 10 5 L 0 10 z" fill="#52525b" />
            </marker>
          </defs>
          <rect width="100%" height="100%" fill="url(#grid)" />

          <g transform={`translate(${pan.x}, ${pan.y}) scale(${zoom})`}>
            {/* Edges */}
            {edges.map((e) => {
              const a = positions[e.src_id];
              const b = positions[e.dst_id];
              if (!a || !b) return null;
              const isDim =
                selectedId !== null &&
                e.src_id !== selectedId &&
                e.dst_id !== selectedId;
              const isConflict = e.rel === "CONTRADICTS";
              const mx = (a.x + b.x) / 2;
              const my = (a.y + b.y) / 2;
              return (
                <g key={e.id} opacity={isDim ? 0.18 : 0.92}>
                  <line
                    x1={a.x}
                    y1={a.y}
                    x2={b.x}
                    y2={b.y}
                    stroke={isConflict ? "#f43f5e" : "#52525b"}
                    strokeWidth={isConflict ? 2.2 : 1.5}
                    strokeDasharray={isConflict ? "5 4" : undefined}
                    markerEnd="url(#arrow)"
                  />
                  <text
                    x={mx}
                    y={my - 4}
                    textAnchor="middle"
                    fontSize="9"
                    fill={isConflict ? "#fda4af" : "#71717a"}
                    className="pointer-events-none select-none"
                  >
                    {e.rel}
                  </text>
                </g>
              );
            })}

            {/* Nodes */}
            {nodes.map((n) => {
              const p = positions[n.id];
              if (!p) return null;
              const color = KIND_COLORS[n.kind] ?? "#71717a";
              const isSelected = selectedId === n.id;
              const isProposed = n.status === "proposed";
              const isDim =
                selectedId !== null && !connectedToSelected.has(n.id);
              const r = n.kind === "project" ? 20 : 15;
              const label =
                n.title.length > 26 ? `${n.title.slice(0, 24)}…` : n.title;

              return (
                <g
                  key={n.id}
                  transform={`translate(${p.x}, ${p.y})`}
                  opacity={isDim ? 0.25 : 1}
                  className="cursor-pointer"
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    lastMouse.current = { x: e.clientX, y: e.clientY };
                    setDraggingNode(n.id);
                    onSelect(n.id);
                  }}
                >
                  {(isSelected || isProposed) && (
                    <circle
                      r={r + 6}
                      fill="none"
                      stroke={isSelected ? "#ffffff" : "#f59e0b"}
                      strokeWidth={isSelected ? 2 : 1.8}
                      strokeDasharray={isProposed ? "4 3" : undefined}
                    />
                  )}
                  <circle
                    r={r}
                    fill={color}
                    fillOpacity={0.22}
                    stroke={color}
                    strokeWidth={2}
                  />
                  <circle r={5} fill={color} />
                  <text
                    y={r + 14}
                    textAnchor="middle"
                    fontSize="11"
                    fontWeight={isSelected ? 600 : 500}
                    fill="#e4e4e7"
                    className="pointer-events-none select-none"
                  >
                    {label}
                  </text>
                </g>
              );
            })}
          </g>
        </svg>
      )}
    </div>
  );
};
