import { useCallback, useEffect, useState } from "react";
import {
  ReactFlow, Background, Controls, MiniMap,
  Node, Edge, addEdge, useNodesState, useEdgesState,
  Connection, NodeProps, Handle, Position, EdgeProps,
  getBezierPath, EdgeLabelRenderer, useReactFlow, ReactFlowProvider,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { Plus, Save, Crown, User, Star, Trash2, Maximize2, X, LayoutGrid } from "lucide-react";
import { useI18n } from "../i18n";
import { api, ModelInfo } from "../lib/api";
import { cn } from "../lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Card } from "@/components/ui/card";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Label } from "@/components/ui/label";

interface AgentNodeData {
  name: string;
  role: "orchestrator" | "worker" | "specialist";
  system_prompt: string;
  model_id: string | null;
  tools: string[];
  skills: string[];
  used_by_orchestrator: boolean;
  can_spawn_subagents: boolean;
}

const roleIcon = { orchestrator: Crown, worker: User, specialist: Star };

function AgentNode({ data, selected }: NodeProps) {
  const d = data as unknown as AgentNodeData;
  const Icon = roleIcon[d.role] ?? User;
  return (
    <div className={cn(
      "px-3 py-2 rounded-md border bg-card min-w-[180px] transition-all shadow-sm",
      selected ? "border-primary ring-1 ring-primary" : "border-border hover:border-muted-foreground"
    )}>
      <Handle type="target" position={Position.Top} className="!bg-muted-foreground !w-2 !h-2" />
      <div className="flex items-center gap-2">
        <Icon className="w-3.5 h-3.5 text-muted-foreground" />
        <span className="text-xs font-semibold text-foreground truncate">{d.name}</span>
      </div>
      <div className="text-[10px] text-muted-foreground mt-1 flex justify-between">
        <span>{d.role}</span>
        {d.tools?.length > 0 && <span>{d.tools.length} tools</span>}
      </div>
      <Handle type="source" position={Position.Bottom} className="!bg-muted-foreground !w-2 !h-2" />
    </div>
  );
}

function DeletableEdge(props: EdgeProps) {
  const [path, labelX, labelY] = getBezierPath(props);
  const { setEdges } = useReactFlow();
  return (
    <>
      <path d={path} fill="none" stroke="var(--color-border)" strokeWidth={1.5} />
      <EdgeLabelRenderer>
        <button
          style={{
            position: "absolute",
            transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
            pointerEvents: "all",
          }}
          className="w-4 h-4 rounded-full bg-background border border-border text-muted-foreground hover:text-destructive hover:border-destructive flex items-center justify-center transition-colors"
          onClick={(e) => {
            e.stopPropagation();
            setEdges((eds) => eds.filter((x) => x.id !== props.id));
          }}
        >
          <X className="w-2.5 h-2.5" />
        </button>
      </EdgeLabelRenderer>
    </>
  );
}

const nodeTypes = { agent: AgentNode };
const edgeTypes = { default: DeletableEdge };

function GraphPageInner() {
  const { t } = useI18n();
  const [nodes, setNodes, onNodesChange] = useNodesState<Node>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  const [graphId, setGraphId] = useState<string | null>(null);
  const [graphName, setGraphName] = useState("Архитектура");
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [allSkills, setAllSkills] = useState<any[]>([]);
  const [saved, setSaved] = useState(false);
  const [selected, setSelected] = useState<Node | null>(null);
  const { fitView } = useReactFlow();

  useEffect(() => {
    (async () => {
      try {
        const json = await api.getGraph();
        const g = JSON.parse(json);
        setGraphId(g.id);
        setGraphName(g.name);
        const parsed = g.nodes.map((a: any) => ({
          id: a.id, type: "agent",
          position: { x: a.pos_x || 0, y: a.pos_y || 0 },
          data: {
            name: a.name, role: a.role, system_prompt: a.system_prompt,
            model_id: a.model_id, tools: a.tools || [], skills: a.skills || [],
            used_by_orchestrator: a.used_by_orchestrator,
            can_spawn_subagents: a.can_spawn_subagents,
          },
        }));
        setNodes(parsed);
        setEdges(g.edges.map((e: any, i: number) => ({
          id: `e${i}-${e.from}-${e.to}`, source: e.from, target: e.to, type: "default",
        })));
        setTimeout(() => fitView({ duration: 400 }), 200);
        // если узлы сгруппированы в одну точку (например, агентов создал сам агент) — раскладываем
        const spots = new Set(parsed.map((n: any) => `${Math.round(n.position.x / 40)}:${Math.round(n.position.y / 40)}`));
        if (parsed.length > 2 && spots.size < parsed.length) {
          setTimeout(() => layoutGraph(), 350);
        }
      } catch (e) { console.error(e); }
      try { setModels(await api.listModels()); } catch {}
      try { setAllSkills(await api.listSkills()); } catch {}
    })();
  }, []);

  const layoutGraph = () => {
    setNodes((ns) => {
      if (ns.length === 0) return ns;
      const orch = ns.find((n) => (n.data as any).role === "orchestrator") ?? ns[0];
      const others = ns.filter((n) => n.id !== orch.id);
      const radius = Math.max(280, Math.min(560, others.length * 70));
      const cx = 420;
      const cy = 320;
      return ns.map((n) => {
        if (n.id === orch.id) return { ...n, position: { x: cx, y: cy } };
        const i = others.findIndex((o) => o.id === n.id);
        const angle = (2 * Math.PI * i) / Math.max(1, others.length) - Math.PI / 2;
        return { ...n, position: { x: cx + radius * Math.cos(angle), y: cy + radius * Math.sin(angle) } };
      });
    });
    setEdges((eds) => {
      // связи от оркестратора к остальным — чтобы граф читался как дерево
      const orch = nodes.find((n) => (n.data as any).role === "orchestrator");
      if (!orch) return eds;
      const missing = nodes
        .filter((n) => n.id !== orch.id)
        .filter((n) => !eds.some((e) => e.source === orch.id && e.target === n.id))
        .map((n) => ({ id: `e-${orch.id}-${n.id}`, source: orch.id, target: n.id, type: "default" }));
      return [...eds, ...missing];
    });
    setTimeout(() => fitView({ duration: 400 }), 120);
  };

  const onConnect = useCallback(
    (params: Connection) => setEdges((eds) => addEdge({ ...params, type: "default" }, eds)),
    [setEdges]
  );

  const addAgent = (x = 200, y = 200) => {
    const id = crypto.randomUUID();
    const orch = nodes.find((n) => (n.data as any).role === "orchestrator");
    const newNode: Node = {
      id, type: "agent",
      position: { x, y },
      data: {
        name: `agent_${nodes.length}`, role: "worker",
        system_prompt: "Ты — полезный помощник.",
        model_id: null, tools: ["file_read", "file_list"], skills: [],
        used_by_orchestrator: true, can_spawn_subagents: false,
      },
    };
    setNodes((n) => [...n, newNode]);
    if (orch) setEdges((e) => [...e, { id: `e-${id}`, source: orch.id, target: id, type: "default" }]);
    setSelected(newNode);
  };

  const deleteAgent = (id: string) => {
    setNodes((n) => n.filter((x) => x.id !== id));
    setEdges((e) => e.filter((ed) => ed.source !== id && ed.target !== id));
    setSelected(null);
  };

  const updateSelected = (patch: Partial<AgentNodeData>) => {
    if (!selected) return;
    const updated = { ...selected, data: { ...selected.data, ...patch } };
    setNodes((n) => n.map((x) => (x.id === selected.id ? updated : x)));
    setSelected(updated);
  };

  const save = async () => {
    if (!graphId) return;
    const graph = {
      id: graphId, name: graphName, version: 1,
      nodes: nodes.map((n) => {
        const d = n.data as unknown as AgentNodeData;
        return {
          id: n.id, name: d.name, role: d.role,
          system_prompt: d.system_prompt, model_id: d.model_id,
          tools: d.tools, skills: d.skills || [],
          can_spawn_subagents: d.can_spawn_subagents,
          used_by_orchestrator: d.used_by_orchestrator,
          pos_x: n.position.x, pos_y: n.position.y,
          color: null, icon: null,
        };
      }),
      edges: edges.map((e) => ({ from: e.source, to: e.target, label: null })),
    };
    await api.saveGraph(JSON.stringify(graph));
    setSaved(true);
    setTimeout(() => setSaved(false), 1800);
  };

  return (
    <div className="flex-1 flex relative">
      <div className="absolute top-4 left-4 z-10 flex gap-2 items-center bg-card/80 backdrop-blur-md p-1.5 rounded-lg border border-border shadow-sm">
        <span className="px-2 text-xs font-medium text-muted-foreground">{graphName}</span>
        <div className="w-px h-4 bg-border mx-1" />
        <Button size="sm" variant="ghost" onClick={() => addAgent()} className="h-7 text-xs">
          <Plus className="w-3.5 h-3.5 mr-1" />Агент
        </Button>
        <Button size="sm" variant="ghost" onClick={() => fitView({ duration: 300 })} className="h-7 text-xs">
          <Maximize2 className="w-3.5 h-3.5 mr-1" />Fit
        </Button>
        <Button size="sm" variant="ghost" onClick={layoutGraph} className="h-7 text-xs" title="Разложить узлы по кругу">
          <LayoutGrid className="w-3.5 h-3.5 mr-1" />Разложить
        </Button>
        <Button size="sm" variant="ghost" onClick={save} className="h-7 text-xs text-primary hover:text-primary">
          <Save className="w-3.5 h-3.5 mr-1" />{saved ? "Сохранено" : "Сохранить"}
        </Button>
      </div>

      <ReactFlow
        nodes={nodes} edges={edges}
        onNodesChange={onNodesChange}
        onEdgesChange={onEdgesChange}
        onConnect={onConnect}
        onNodeClick={(_, node) => setSelected(node)}
        onPaneClick={() => setSelected(null)}
        nodeTypes={nodeTypes} edgeTypes={edgeTypes}
        fitView colorMode="dark"
        className="bg-background"
      >
        <Background gap={20} size={1} color="var(--color-border)" />
        <Controls className="!bg-card !border !border-border !text-muted-foreground [&>button]:!border-b [&>button]:!border-border" />
        <MiniMap pannable zoomable className="!bg-card !border !border-border" />
      </ReactFlow>

      {selected && (
        <Card className="absolute top-4 right-4 w-72 bg-card/95 backdrop-blur-xl border-border p-4 z-10 space-y-4 max-h-[calc(100vh-32px)] overflow-auto shadow-2xl">
          <div className="flex items-center justify-between">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">Свойства</h3>
            <Button variant="ghost" size="icon" className="h-6 w-6 text-muted-foreground" onClick={() => setSelected(null)}>
              <X className="w-3.5 h-3.5" />
            </Button>
          </div>
          
          <div className="space-y-3">
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Имя</Label>
              <Input className="h-7 text-xs bg-background border-border" value={(selected.data as any).name} onChange={(e) => updateSelected({ name: e.target.value })} />
            </div>
            
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Роль</Label>
              <Select value={(selected.data as any).role} onValueChange={(v: string | null) => updateSelected({ role: (v ?? "worker") as any })}>
                <SelectTrigger className="h-7 text-xs bg-background border-border"><SelectValue /></SelectTrigger>
                <SelectContent className="bg-popover border-border">
                  <SelectItem value="worker">Worker</SelectItem>
                  <SelectItem value="specialist">Specialist</SelectItem>
                </SelectContent>
              </Select>
            </div>
            
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">System Prompt</Label>
              <Textarea rows={3} className="text-xs bg-background border-border resize-none" value={(selected.data as any).system_prompt} onChange={(e) => updateSelected({ system_prompt: e.target.value })} />
            </div>

            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Модель</Label>
              <Select value={(selected.data as any).model_id ?? "_default"} onValueChange={(v: string | null) => updateSelected({ model_id: v === "_default" ? null : (v ?? null) })}>
                <SelectTrigger className="h-7 text-xs bg-background border-border"><SelectValue /></SelectTrigger>
                <SelectContent className="bg-popover border-border">
                  <SelectItem value="_default">Наследовать</SelectItem>
                  {models.map((m) => <SelectItem key={m.id} value={m.id}>{m.name}</SelectItem>)}
                </SelectContent>
              </Select>
            </div>

            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Инструменты</Label>
              <Input className="h-7 text-xs bg-background border-border font-mono" value={(selected.data as any).tools.join(", ")} onChange={(e) => updateSelected({ tools: e.target.value.split(",").map((s) => s.trim()).filter(Boolean) })} />
            </div>

            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Скиллы</Label>
              <div className="space-y-1 mt-1 max-h-32 overflow-y-auto pr-1">
                {allSkills.map(sk => {
                  const isAttached = (selected.data as any).skills?.includes(sk.id);
                  return (
                    <div key={sk.id} className="flex items-center gap-2">
                      <input 
                        type="checkbox" 
                        id={`skill-${sk.id}`} 
                        className="accent-primary w-3 h-3"
                        checked={isAttached}
                        onChange={(e) => {
                          const currentSkills = (selected.data as any).skills || [];
                          const newSkills = e.target.checked 
                            ? [...currentSkills, sk.id] 
                            : currentSkills.filter((id: string) => id !== sk.id);
                          updateSelected({ skills: newSkills });
                        }}
                      />
                      <Label htmlFor={`skill-${sk.id}`} className="text-xs cursor-pointer truncate">{sk.name}</Label>
                    </div>
                  );
                })}
                {allSkills.length === 0 && <span className="text-[10px] text-muted-foreground">Нет скиллов</span>}
              </div>
            </div>
          </div>

          <Button variant="destructive" size="sm" className="w-full h-7 text-xs" onClick={() => deleteAgent(selected.id)}>
            <Trash2 className="w-3 h-3 mr-1" />Удалить
          </Button>
        </Card>
      )}
    </div>
  );
}

export default function GraphPage() {
  return (
    <ReactFlowProvider>
      <GraphPageInner />
    </ReactFlowProvider>
  );
}