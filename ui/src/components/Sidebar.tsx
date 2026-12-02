import { NavLink, useNavigate } from "react-router-dom";
import { useEffect, useState } from "react";
import {
  MessageSquare,
  Network,
  Brain,
  Settings,
  Plus,
  User,
  Trash2,
  Folder,
  FolderOpen,
  ChevronRight,
  ChevronDown,
  Settings2,
  GitBranch,
  Sparkles,
} from "lucide-react";
import { useI18n } from "../i18n";
import { api, ChatSummary, ProjectInfo } from "../lib/api";
import { useTheme } from "../lib/theme";
import { cn } from "../lib/utils";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import ProjectDialog from "./ProjectDialog";

export default function Sidebar() {
  const { t, lang } = useI18n();
  const { userName } = useTheme();
  const navigate = useNavigate();
  const [chats, setChats] = useState<ChatSummary[]>([]);
  const [projects, setProjects] = useState<ProjectInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [dialog, setDialog] = useState<{ open: boolean; project?: ProjectInfo | null }>({ open: false });

  const refresh = async () => {
    const [c, p] = await Promise.all([
      api.listChats().catch(() => [] as ChatSummary[]),
      api.listProjects().catch(() => [] as ProjectInfo[]),
    ]);
    setChats(c);
    setProjects(p);
  };

  useEffect(() => { refresh(); }, []);

  const openProject = (p: ProjectInfo) =>
    setExpanded((e) => ({ ...e, [p.id]: !e[p.id] }));

  const startChat = async (projectId: string | null) => {
    setLoading(true);
    try {
      const graphJson = await api.getGraph();
      const graph = JSON.parse(graphJson);
      const id = await api.createChat("Новый чат", graph.id, lang, projectId);
      if (projectId) localStorage.setItem("coven.project", projectId);
      else localStorage.removeItem("coven.project");
      navigate(`/chat/${id}`);
      await refresh();
    } finally {
      setLoading(false);
    }
  };

  const removeChat = async (id: string) => {
    if (!confirm("Удалить этот чат?")) return;
    await api.deleteChat(id).catch(() => {});
    await refresh();
  };

  const removeProject = async (p: ProjectInfo) => {
    if (!confirm(`Удалить проект «${p.name}»? Чаты останутся, но потеряют привязку к папке.`)) return;
    await api.deleteProject(p.id).catch(() => {});
    await refresh();
  };

  const chatsOf = (projectId: string | null) =>
    chats.filter((c) => (c.project_id ?? null) === projectId);

  const loose = chatsOf(null);

  const renderChat = (c: ChatSummary) => (
    <div
      key={c.id}
      onClick={() => navigate(`/chat/${c.id}`)}
      className="w-full cursor-pointer text-left px-2.5 py-1.5 text-xs rounded-lg text-muted-foreground hover:bg-secondary/50 hover:text-foreground transition-all group flex items-center justify-between"
    >
      <span className="truncate">{c.title}</span>
      <Trash2
        className="w-3.5 h-3.5 opacity-0 group-hover:opacity-100 hover:text-red-400 transition-opacity shrink-0"
        onClick={(e) => { e.stopPropagation(); removeChat(c.id); }}
      />
    </div>
  );

  return (
    <aside className="w-64 shrink-0 flex flex-col glass-panel border-r border-y-0 border-l-0 z-20">
      <div className="h-16 px-4 flex items-center justify-between border-b border-border/50">
        <div className="flex items-center gap-3 min-w-0">
          <div className="w-10 h-10 rounded-[14px] bg-gradient-to-br from-violet-500 via-indigo-500 to-sky-500 flex items-center justify-center shadow-lg shadow-indigo-500/20">
            <Sparkles className="w-[19px] h-[19px] text-white" />
          </div>
          <div className="flex flex-col min-w-0">
            <span className="text-[14px] font-bold tracking-tight truncate">COVEN</span>
            <span className="text-[10px] text-muted-foreground truncate">{userName || "Локальный AI · Гость"}</span>
          </div>
        </div>
        <Button
          variant="ghost"
          size="icon"
          className="h-8 w-8 text-muted-foreground hover:text-foreground hover:bg-secondary/50"
          title="Новый проект"
          onClick={() => setDialog({ open: true, project: null })}
        >
          <Plus className="w-4 h-4" />
        </Button>
      </div>

      <nav className="p-3 space-y-1">
        <SidebarLink to="/chat" icon={MessageSquare} label={t("nav.chat")} />
        <SidebarLink to="/graph" icon={Network} label={t("nav.graph")} />
        <SidebarLink to="/memory" icon={Brain} label={t("nav.memory")} />
      </nav>

      <div className="px-4 py-2">
        <div className="h-px w-full bg-border/50" />
      </div>

      <ScrollArea className="flex-1 px-3">
        <div className="space-y-1 pb-4">
          <div className="px-2 mb-1 flex items-center justify-between">
            <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground/70">
              Проекты
            </span>
            <button
              className="text-[10px] text-muted-foreground hover:text-foreground"
              onClick={() => setDialog({ open: true, project: null })}
            >
              + добавить
            </button>
          </div>

          {projects.length === 0 && (
            <div className="px-2 py-2 text-[11px] text-muted-foreground">
              Проектов нет. Создайте проект — и все его чаты будут работать в выбранной папке.
            </div>
          )}

          {projects.map((p) => {
            const isOpen = !!expanded[p.id];
            const projectChats = chatsOf(p.id);
            return (
              <div key={p.id} className="rounded-lg">
                <div className="group flex items-center gap-1 rounded-lg px-1.5 py-1.5 hover:bg-secondary/40">
                  <button className="text-muted-foreground shrink-0" onClick={() => openProject(p)}>
                    {isOpen ? <ChevronDown className="w-3 h-3" /> : <ChevronRight className="w-3 h-3" />}
                  </button>
                  <button
                    className="flex-1 min-w-0 text-left"
                    onClick={() => openProject(p)}
                    title={p.workspace_path}
                  >
                    <div className="flex items-center gap-1.5">
                      {isOpen ? (
                        <FolderOpen className="w-3.5 h-3.5 text-primary shrink-0" />
                      ) : (
                        <Folder className="w-3.5 h-3.5 text-primary shrink-0" />
                      )}
                      <span className="text-xs font-medium truncate">{p.name}</span>
                      {p.git_enabled && p.git_available && (
                        <GitBranch className="w-3 h-3 text-muted-foreground shrink-0" />
                      )}
                    </div>
                    <div className="text-[10px] text-muted-foreground truncate pl-5">
                      {p.workspace_path}
                    </div>
                  </button>
                  <div className="flex items-center gap-0.5 opacity-0 group-hover:opacity-100 transition-opacity">
                    <button
                      title="Настройки проекта"
                      className="text-muted-foreground hover:text-foreground p-0.5"
                      onClick={() => setDialog({ open: true, project: p })}
                    >
                      <Settings2 className="w-3.5 h-3.5" />
                    </button>
                    <button
                      title="Новый чат в проекте"
                      className="text-muted-foreground hover:text-foreground p-0.5 disabled:opacity-40"
                      disabled={loading}
                      onClick={() => startChat(p.id)}
                    >
                      <Plus className="w-3.5 h-3.5" />
                    </button>
                    <button
                      title="Удалить проект"
                      className="text-muted-foreground hover:text-red-400 p-0.5"
                      onClick={() => removeProject(p)}
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                {isOpen && (
                  <div className="ml-4 space-y-0.5 border-l border-border/50 pl-1.5">
                    {projectChats.length === 0 && (
                      <div className="px-2 py-1 text-[10px] text-muted-foreground">
                        Чатов пока нет
                      </div>
                    )}
                    {projectChats.map(renderChat)}
                  </div>
                )}
              </div>
            );
          })}

          <div className="pt-3 px-2 mb-1 flex items-center justify-between">
            <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground/70">
              История
            </span>
            <button
              className="text-[10px] text-muted-foreground hover:text-foreground"
              onClick={() => startChat(null)}
            >
              + чат
            </button>
          </div>
          {loose.length === 0 && (
            <div className="px-2 py-1 text-[10px] text-muted-foreground">Пусто</div>
          )}
          {loose.map(renderChat)}
        </div>
      </ScrollArea>

      <div className="p-3 border-t border-border/50">
        <NavLink
          to="/settings"
          className={({ isActive }) =>
            cn(
              "flex items-center gap-2.5 px-3 py-2 rounded-lg text-xs font-medium transition-all",
              isActive
                ? "bg-primary/10 text-primary"
                : "text-muted-foreground hover:text-foreground hover:bg-secondary/50"
            )
          }
        >
          <Settings className="w-4 h-4" />
          {t("nav.settings")}
        </NavLink>
      </div>

      {dialog.open && (
        <ProjectDialog
          project={dialog.project ?? null}
          onClose={() => setDialog({ open: false })}
          onSaved={refresh}
        />
      )}
    </aside>
  );
}

function SidebarLink({ to, icon: Icon, label }: { to: string; icon: any; label: string }) {
  return (
    <NavLink
      to={to}
      className={({ isActive }) =>
        cn(
          "flex items-center gap-2.5 px-3 py-2 rounded-lg text-xs font-medium transition-all",
          isActive
            ? "bg-primary/10 text-primary"
            : "text-muted-foreground hover:text-foreground hover:bg-secondary/50"
        )
      }
    >
      <Icon className="w-4 h-4" />
      {label}
    </NavLink>
  );
}
