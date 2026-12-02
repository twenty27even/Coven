import { useEffect, useState } from "react";
import { Plus, Trash2, Check, Play, Globe, Shield, Keyboard, Cpu, Palette, Sparkles, Wrench, Zap, Loader2 } from "lucide-react";
import { useI18n, Lang } from "../i18n";
import { api, ModelInfo, AppSettings, AddModelInput, CustomToolInfo, SkillInfo } from "../lib/api";
import { useTheme, Theme, Accent } from "../lib/theme";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Card } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { cn } from "@/lib/utils";

const SECTIONS = [
  { id: "general", label: "Общие", icon: Globe },
  { id: "appearance", label: "Интерфейс", icon: Palette },
  { id: "models", label: "Модели", icon: Cpu },
  { id: "skills", label: "Скиллы", icon: Sparkles },
  { id: "tools", label: "Инструменты", icon: Wrench },
  { id: "permissions", label: "Доступ", icon: Shield },
  { id: "hotkeys", label: "Хоткеи", icon: Keyboard },
];

export default function SettingsPage() {
  const { t, lang, setLang } = useI18n();
  const { theme, accent, userName, setTheme, setAccent, setUserName } = useTheme();
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [skills, setSkills] = useState<SkillInfo[]>([]);
  const [customTools, setCustomTools] = useState<CustomToolInfo[]>([]);
  const [settings, setSettings] = useState<AppSettings>({
    language: lang, permission_mode: "ask",
    emergency_hotkey: "ctrl+alt+esc", default_workspace: ".",
    default_model_id: null, auto_subagents: true, auto_review: true,
  });
  const [lmBusy, setLmBusy] = useState(false);
  const [lmResult, setLmResult] = useState<string | null>(null);
  const [toolTest, setToolTest] = useState<Record<string, { ok: boolean; text: string }>>({});
  const [activeSection, setActiveSection] = useState("general");
  const [showAddModel, setShowAddModel] = useState(false);
  const [showAddSkill, setShowAddSkill] = useState(false);
  const [showAddTool, setShowAddTool] = useState(false);
  const [testResult, setTestResult] = useState<Record<string, { ok: boolean; text: string }>>({});

  const loadData = async () => {
    try { setModels(await api.listModels()); } catch {}
    try { setSkills(await api.listSkills()); } catch {}
    try { setCustomTools(await api.listCustomTools()); } catch {}
    try { setSettings(await api.getSettings()); } catch {}
  };

  useEffect(() => { loadData(); }, []);

  const save = async () => {
    await api.saveSettings(settings);
    setLang(settings.language as Lang);
  };

  return (
    <div className="flex-1 flex overflow-hidden">
      <div className="w-56 border-r border-border/50 p-4 space-y-1 shrink-0 bg-background/30 backdrop-blur-sm">
        <h2 className="px-2 mb-4 text-xs font-semibold text-muted-foreground uppercase tracking-wider">Настройки</h2>
        {SECTIONS.map((s) => (
          <button
            key={s.id}
            onClick={() => setActiveSection(s.id)}
            className={cn(
              "w-full flex items-center gap-2 px-3 py-2 rounded-lg text-xs font-medium transition-colors",
              activeSection === s.id ? "bg-primary/10 text-primary" : "text-muted-foreground hover:bg-secondary/50 hover:text-foreground"
            )}
          >
            <s.icon className="w-4 h-4" />
            {s.label}
          </button>
        ))}
      </div>

      <div className="flex-1 overflow-auto p-8">
        <div className="max-w-xl mx-auto space-y-6">
          
          {activeSection === "general" && (
            <>
              <h3 className="text-lg font-semibold mb-4">Профиль</h3>
              <Card className="p-5 glass-panel border-0 space-y-5">
                <div>
                  <Label className="text-sm font-medium">Ваше имя</Label>
                  <p className="text-xs text-muted-foreground mt-0.5 mb-2">Отображается в боковом меню</p>
                  <Input className="bg-background/50 border-border/50 h-9 text-sm" value={userName} onChange={(e) => setUserName(e.target.value)} />
                </div>
                <div className="border-t border-border/50 pt-5">
                  <Label className="text-sm font-medium">Язык интерфейса</Label>
                  <div className="mt-2">
                    <Select value={lang} onValueChange={(l: string | null) => { if (l) { setLang(l as Lang); setSettings(s => ({ ...s, language: l })); } }}>
                      <SelectTrigger className="w-[160px] h-9 text-sm bg-background/50 border-border/50"><SelectValue /></SelectTrigger>
                      <SelectContent className="bg-popover border-border">
                        <SelectItem value="ru">Русский</SelectItem>
                        <SelectItem value="en">English</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                </div>

                <div className="border-t border-border/50 pt-5">
                  <Label className="text-sm font-medium">Модель по умолчанию</Label>
                  <p className="text-xs text-muted-foreground mt-0.5 mb-2">
                    Используется в быстрых чатах и новых проектах
                  </p>
                  <Select
                    value={settings.default_model_id ?? "__auto__"}
                    onValueChange={(v: string | null) =>
                      setSettings((s) => ({ ...s, default_model_id: !v || v === "__auto__" ? null : v }))
                    }
                  >
                    <SelectTrigger className="bg-background/50 border-border/50 h-9 text-sm">
                      <SelectValue placeholder="Автоматически" />
                    </SelectTrigger>
                    <SelectContent className="bg-popover border-border">
                      <SelectItem value="__auto__">Автоматически (первая доступная)</SelectItem>
                      {models.map((m) => (
                        <SelectItem key={m.id} value={m.id}>{m.name}</SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>

                <div className="border-t border-border/50 pt-5 space-y-3">
                  <ToggleRow
                    label="Субагенты включены"
                    hint="Агент сможет делегировать код, ревью и тесты специалистам"
                    checked={settings.auto_subagents !== false}
                    onChange={(v) => setSettings((s) => ({ ...s, auto_subagents: v }))}
                  />
                  <ToggleRow
                    label="Проверка перед ответом"
                    hint="Агент сам перечитывает изменения и запускает сборку/тесты"
                    checked={settings.auto_review !== false}
                    onChange={(v) => setSettings((s) => ({ ...s, auto_review: v }))}
                  />
                </div>
              </Card>
            </>
          )}

          {activeSection === "appearance" && (
            <>
              <h3 className="text-lg font-semibold mb-4">Интерфейс</h3>
              <Card className="p-5 glass-panel border-0 space-y-6">
                <div>
                  <Label className="text-sm font-medium mb-3 block">Тема оформления</Label>
                  <div className="grid grid-cols-3 gap-3">
                    {[
                      { id: "dark", label: "Obsidian", bg: "#09090b", fg: "#fafafa" },
                      { id: "light", label: "Porcelain", bg: "#f8fafc", fg: "#0f172a" },
                      { id: "midnight", label: "Midnight", bg: "#0f172a", fg: "#f8fafc" },
                    ].map((t) => (
                      <button
                        key={t.id}
                        onClick={() => setTheme(t.id as Theme)}
                        className={cn(
                          "flex flex-col items-center gap-2 p-2 rounded-xl border-2 transition-all",
                          theme === t.id ? "border-primary bg-primary/5" : "border-border/50 hover:border-muted-foreground"
                        )}
                      >
                        <div className="w-full h-12 rounded-md border border-white/10 flex items-center justify-center" style={{ backgroundColor: t.bg, color: t.fg }}>
                          <span className="text-[10px] font-medium">Aa</span>
                        </div>
                        <span className={cn("text-xs font-medium", theme === t.id ? "text-primary" : "text-muted-foreground")}>{t.label}</span>
                      </button>
                    ))}
                  </div>
                </div>

                <div className="border-t border-border/50 pt-5">
                  <Label className="text-sm font-medium mb-3 block">Акцентный цвет</Label>
                  <div className="flex gap-2">
                    {[
                      { id: "violet", label: "Фиолетовый" },
                      { id: "blue", label: "Синий" },
                      { id: "emerald", label: "Изумрудный" },
                    ].map((c) => (
                      <Button
                        key={c.id}
                        variant={accent === c.id ? "default" : "outline"}
                        onClick={() => setAccent(c.id as Accent)}
                        className={cn("h-8 text-xs flex-1", accent === c.id ? "bg-primary text-primary-foreground" : "border-border/50")}
                      >
                        {c.label}
                      </Button>
                    ))}
                  </div>
                </div>
              </Card>
            </>
          )}

          {activeSection === "models" && (
            <>
              <div className="flex items-center justify-between mb-4">
                <h3 className="text-lg font-semibold">Модели</h3>
                <div className="flex items-center gap-2">
                  <Button
                    onClick={async () => {
                      setLmBusy(true);
                      setLmResult(null);
                      try {
                        const id = await api.autoSetupLmStudio();
                        await loadData();
                        setLmResult(id ? "LM Studio подключён — модель добавлена" : "LM Studio не найден или модели уже настроены");
                      } catch (e) {
                        setLmResult(String(e).replace(/^Error:\s*/i, ""));
                      } finally {
                        setLmBusy(false);
                      }
                    }}
                    size="sm"
                    variant="outline"
                    className="h-7 text-xs border-border"
                    disabled={lmBusy}
                  >
                    {lmBusy ? <Loader2 className="w-3.5 h-3.5 mr-1 animate-spin" /> : <Zap className="w-3.5 h-3.5 mr-1" />}
                    Подключить LM Studio
                  </Button>
                  <Button onClick={() => setShowAddModel(true)} size="sm" className="h-7 text-xs bg-primary hover:bg-primary/90 text-primary-foreground">
                    <Plus className="w-3.5 h-3.5 mr-1" />Добавить
                  </Button>
                </div>
              </div>
              {lmResult && (
                <p className="text-xs text-muted-foreground mb-3">{lmResult}</p>
              )}
              <p className="text-xs text-muted-foreground mb-3">
                Для локального кода: запустите LM Studio → Developer → Start Server, затем нажмите
                «Подключить LM Studio». Приложение само найдёт Qwen/Coder-модель.
              </p>
              <div className="space-y-2">
                {models.length === 0 && <p className="text-xs text-muted-foreground py-4 text-center border border-dashed border-border rounded-lg">Нет добавленных моделей</p>}
                {models.map((m) => (
                  <Card key={m.id} className="p-3 glass-panel border-border flex items-center justify-between group">
                    <div className="min-w-0">
                      <div className="text-sm font-medium truncate">{m.name}</div>
                      <div className="text-xs text-muted-foreground">{m.provider} · {m.model_id}</div>
                      {testResult[m.id] && (
                        <div className={cn("text-xs mt-1 break-words", testResult[m.id].ok ? "text-green-400" : "text-red-400")}>
                          {testResult[m.id].ok ? "✓ " : "✗ "}{testResult[m.id].text}
                        </div>
                      )}
                    </div>
                    <div className="flex items-center gap-1 opacity-70 group-hover:opacity-100 transition-opacity">
                      <Button variant="ghost" size="icon" className="h-6 w-6 text-muted-foreground hover:text-foreground" onClick={async () => {
                        setTestResult((r) => ({ ...r, [m.id]: { ok: true, text: "Проверка..." } }));
                        try {
                          const res = await api.testModel(m.id);
                          setTestResult((r) => ({ ...r, [m.id]: { ok: true, text: `OK: ${res}` } }));
                        } catch (e) {
                          const msg = String(e).replace(/^Error:\s*/i, "");
                          const hint = /not found|does not exist/i.test(msg) && m.provider === "ollama"
                            ? " — такого тега нет в Ollama, выберите модель из списка (кнопка «Обновить» в форме добавления)"
                            : "";
                          setTestResult((r) => ({ ...r, [m.id]: { ok: false, text: msg + hint } }));
                        }
                      }}><Play className="w-3 h-3" /></Button>
                      <Button variant="ghost" size="icon" className="h-6 w-6 text-muted-foreground hover:text-destructive" onClick={async () => { await api.deleteModel(m.id); loadData(); }}>
                        <Trash2 className="w-3 h-3" />
                      </Button>
                    </div>
                  </Card>
                ))}
              </div>
            </>
          )}

          {activeSection === "skills" && (
            <>
              <div className="flex items-center justify-between mb-4">
                <h3 className="text-lg font-semibold">Скиллы агентов</h3>
                <Button onClick={() => setShowAddSkill(true)} size="sm" className="h-7 text-xs bg-primary hover:bg-primary/90 text-primary-foreground">
                  <Plus className="w-3.5 h-3.5 mr-1" />Новый скилл
                </Button>
              </div>
              <p className="text-xs text-muted-foreground mb-4">
                Скиллы — текстовые инструкции, которые усиливают агента. С включённым
                «Авто» скилл применяется ко всем агентам и субагентам автоматически.
              </p>
              <div className="space-y-2">
                {skills.length === 0 && <p className="text-xs text-muted-foreground py-4 text-center border border-dashed border-border rounded-lg">Нет добавленных скиллов</p>}
                {skills.map((sk) => (
                  <Card key={sk.id} className="p-3 glass-panel border-border flex items-center justify-between group">
                    <div className="min-w-0 flex-1 pr-4">
                      <div className="text-sm font-medium truncate">{sk.name}</div>
                      <div className="text-xs text-muted-foreground truncate">{sk.description}</div>
                      <div className="text-[11px] text-muted-foreground/70 line-clamp-2 mt-1 whitespace-pre-wrap">
                        {sk.instructions.slice(0, 220)}{sk.instructions.length > 220 ? "…" : ""}
                      </div>
                    </div>
                    <div className="flex items-center gap-2 shrink-0">
                      <button
                        onClick={async () => { await api.setSkillAutoApply(sk.id, !sk.auto_apply); loadData(); }}
                        className={cn(
                          "px-2 py-0.5 rounded-md text-[10px] font-medium border transition-colors",
                          sk.auto_apply
                            ? "bg-primary/10 text-primary border-primary/30"
                            : "text-muted-foreground border-border hover:text-foreground"
                        )}
                        title="Применять этот скилл всем агентам автоматически"
                      >
                        {sk.auto_apply ? "Авто" : "Вручную"}
                      </button>
                      <Button variant="ghost" size="icon" className="h-6 w-6 text-muted-foreground hover:text-destructive opacity-70 group-hover:opacity-100" onClick={async () => { await api.deleteSkill(sk.id); loadData(); }}>
                        <Trash2 className="w-3 h-3" />
                      </Button>
                    </div>
                  </Card>
                ))}
              </div>
            </>
          )}

          {activeSection === "tools" && (
            <>
              <div className="flex items-center justify-between mb-4">
                <h3 className="text-lg font-semibold">Свои инструменты</h3>
                <Button onClick={() => setShowAddTool(true)} size="sm" className="h-7 text-xs bg-primary hover:bg-primary/90 text-primary-foreground">
                  <Plus className="w-3.5 h-3.5 mr-1" />Добавить
                </Button>
              </div>
              <p className="text-xs text-muted-foreground mb-4">
                Инструмент — это команда, которую агент сможет вызывать сам. Аргументы приходят в
                {" "}<code className="font-mono text-[11px]">COVEN_ARGS</code> (JSON), рабочая папка — в{" "}
                <code className="font-mono text-[11px]">COVEN_WORKSPACE</code>. Например:
                {" "}<code className="font-mono text-[11px]">python scripts/lint.py</code>.
              </p>
              <div className="space-y-2">
                {customTools.length === 0 && (
                  <p className="text-xs text-muted-foreground py-4 text-center border border-dashed border-border rounded-lg">
                    Пока нет своих инструментов
                  </p>
                )}
                {customTools.map((tool) => (
                  <Card key={tool.id} className="p-3 glass-panel border-border flex items-start justify-between gap-3 group">
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <Wrench className="w-3.5 h-3.5 text-primary shrink-0" />
                        <span className="text-sm font-medium font-mono truncate">{tool.name}</span>
                        {!tool.enabled && (
                          <span className="text-[10px] text-muted-foreground border border-border rounded px-1">выкл</span>
                        )}
                      </div>
                      <div className="text-xs text-muted-foreground mt-0.5">{tool.description}</div>
                      <div className="text-[11px] text-muted-foreground/80 font-mono mt-1 truncate">{tool.command}</div>
                      {toolTest[tool.id] && (
                        <pre className={cn(
                          "text-[11px] mt-2 p-2 rounded-md overflow-auto max-h-32 whitespace-pre-wrap",
                          toolTest[tool.id].ok ? "bg-green-500/10 text-green-300" : "bg-red-500/10 text-red-300"
                        )}>
                          {toolTest[tool.id].text}
                        </pre>
                      )}
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        onClick={async () => { await api.setCustomToolEnabled(tool.id, !tool.enabled); loadData(); }}
                        className={cn(
                          "px-2 py-0.5 rounded-md text-[10px] font-medium border transition-colors",
                          tool.enabled
                            ? "bg-primary/10 text-primary border-primary/30"
                            : "text-muted-foreground border-border hover:text-foreground"
                        )}
                        title="Разрешить агенту использовать этот инструмент"
                      >
                        {tool.enabled ? "Вкл" : "Выкл"}
                      </button>
                      <Button
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-muted-foreground hover:text-foreground"
                        title="Проверить инструмент"
                        onClick={async () => {
                          setToolTest((r) => ({ ...r, [tool.id]: { ok: true, text: "Запуск…" } }));
                          try {
                            const res = await api.testCustomTool(tool.id, "{}");
                            setToolTest((r) => ({ ...r, [tool.id]: { ok: true, text: res || "(пустой вывод)" } }));
                          } catch (e) {
                            setToolTest((r) => ({ ...r, [tool.id]: { ok: false, text: String(e).replace(/^Error:\s*/i, "") } }));
                          }
                        }}
                      >
                        <Play className="w-3 h-3" />
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-muted-foreground hover:text-destructive opacity-70 group-hover:opacity-100"
                        onClick={async () => { await api.deleteCustomTool(tool.id); loadData(); }}
                      >
                        <Trash2 className="w-3 h-3" />
                      </Button>
                    </div>
                  </Card>
                ))}
              </div>
            </>
          )}

          {activeSection === "permissions" && (
            <>
              <h3 className="text-lg font-semibold mb-4">Безопасность</h3>
              <Card className="p-5 glass-panel border-0 space-y-4">
                <div>
                  <Label className="text-sm font-medium">Режим подтверждения действий</Label>
                  <p className="text-xs text-muted-foreground mt-0.5 mb-2">Контролируйте, что агент может делать без спроса</p>
                  <Select value={settings.permission_mode} onValueChange={(v: string | null) => setSettings((s) => ({ ...s, permission_mode: v ?? "ask" }))}>
                    <SelectTrigger className="bg-background/50 border-border/50 h-9 text-sm"><SelectValue /></SelectTrigger>
                    <SelectContent className="bg-popover border-border">
                      <SelectItem value="auto">Автоматически (без спроса)</SelectItem>
                      <SelectItem value="ask">Спрашивать разрешение</SelectItem>
                      <SelectItem value="readonly">Только чтение</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
              </Card>
            </>
          )}

          {activeSection === "hotkeys" && (
            <>
              <h3 className="text-lg font-semibold mb-4">Хоткеи</h3>
              <Card className="p-5 glass-panel border-0 space-y-4">
                <div>
                  <Label className="text-sm font-medium">Экстренная остановка</Label>
                  <p className="text-xs text-muted-foreground mt-0.5 mb-2">Мгновенно прерывает все действия агента</p>
                  <Input className="font-mono bg-background/50 border-border/50 h-9 text-xs" value={settings.emergency_hotkey} onChange={(e) => setSettings((s) => ({ ...s, emergency_hotkey: e.target.value }))} />
                </div>
              </Card>
            </>
          )}

          <div className="flex justify-end pt-4 border-t border-border/50">
            <Button onClick={save} className="bg-primary hover:bg-primary/90 text-primary-foreground h-9 px-6">
              <Check className="w-4 h-4 mr-2" />Сохранить настройки
            </Button>
          </div>
        </div>
      </div>

      {showAddModel && <AddModelDialog onClose={() => { setShowAddModel(false); loadData(); }} />}
      {showAddSkill && <AddSkillDialog onClose={() => { setShowAddSkill(false); loadData(); }} />}
      {showAddTool && <AddToolDialog onClose={() => { setShowAddTool(false); loadData(); }} />}
    </div>
  );
}

function AddModelDialog({ onClose }: { onClose: () => void }) {
  const [form, setForm] = useState<AddModelInput>({
    name: "", provider: "lmstudio", base_url: "http://localhost:1234/v1", model_id: "", api_key: "",
  });
  const [localModels, setLocalModels] = useState<string[]>([]);
  const [loadingModels, setLoadingModels] = useState(false);
  const [temperature, setTemperature] = useState("0.2");
  const [maxTokens, setMaxTokens] = useState("8192");
  const [contextSize, setContextSize] = useState("32768");
  const [nativeTools, setNativeTools] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const providers: Record<string, { base_url: string; needsKey: boolean }> = {
    lmstudio: { base_url: "http://localhost:1234/v1", needsKey: false },
    ollama: { base_url: "http://localhost:11434", needsKey: false },
    openai: { base_url: "https://api.openai.com/v1", needsKey: true },
    anthropic: { base_url: "https://api.anthropic.com", needsKey: true },
    openrouter: { base_url: "https://openrouter.ai/api/v1", needsKey: true },
    deepseek: { base_url: "https://api.deepseek.com/v1", needsKey: true },
  };
  const isLocal = form.provider === "lmstudio" || form.provider === "ollama";

  const pickModel = (list: string[], current: string) => {
    if (current && list.includes(current)) return current;
    return (
      list.find((m) => /coder/i.test(m)) ??
      list.find((m) => /qwen/i.test(m)) ??
      list[0] ??
      ""
    );
  };

  const loadLocal = async (provider: string, baseUrl: string) => {
    setLoadingModels(true);
    try {
      const list = await api.fetchLocalModels(provider, baseUrl);
      setLocalModels(list);
      setForm((f) => ({ ...f, model_id: pickModel(list, f.model_id) }));
    } catch (e) {
      console.error(e);
    } finally { setLoadingModels(false); }
  };

  useEffect(() => {
    if (isLocal) loadLocal(form.provider, form.base_url ?? "");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [form.provider]);

  const applyQwenPreset = () => {
    setForm((f) => ({
      ...f,
      provider: "lmstudio",
      base_url: "http://localhost:1234/v1",
      name: "Qwen 2.5 Coder (LM Studio)",
      model_id: "",
    }));
    setTemperature("0.2");
    setMaxTokens("8192");
    setContextSize("32768");
    setNativeTools(true);
    loadLocal("lmstudio", "http://localhost:1234/v1");
  };

  const save = async () => {
    setError(null);
    try {
      const caps = {
        native_tool_calls: nativeTools,
        json_mode: true,
        vision: false,
        streaming: true,
        context_size: Math.max(4096, parseInt(contextSize, 10) || 32768),
        max_output_tokens: Math.max(512, parseInt(maxTokens, 10) || 8192),
      };
      const params = {
        temperature: Math.max(0, Math.min(2, parseFloat(temperature) || 0.2)),
        top_p: 0.95,
        repeat_penalty: 1.05,
      };
      await api.addModel({
        ...form,
        name: form.name || form.model_id,
        capabilities_json: JSON.stringify(caps),
        params_json: JSON.stringify(params),
      });
      onClose();
    } catch (e) {
      setError(String(e).replace(/^Error:\s*/i, ""));
    }
  };

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="bg-popover border-border max-w-md max-h-[85vh] overflow-y-auto">
        <DialogHeader><DialogTitle className="text-sm">Новая модель</DialogTitle></DialogHeader>
        <div className="space-y-3 pt-2">
          <button
            onClick={applyQwenPreset}
            className="w-full flex items-center gap-2 p-2.5 rounded-lg border border-primary/30 bg-primary/5 hover:bg-primary/10 text-left transition-colors"
          >
            <Zap className="w-4 h-4 text-primary shrink-0" />
            <div>
              <div className="text-xs font-medium text-primary">Qwen 2.5 Coder (LM Studio)</div>
              <div className="text-[10px] text-muted-foreground">Локальная кодовая модель, без API-ключа</div>
            </div>
          </button>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Имя</Label>
            <Input placeholder="Qwen 2.5 Coder" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} className="h-8 text-xs bg-background border-border" />
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Провайдер</Label>
            <Select value={form.provider} onValueChange={(p: string | null) => { const prov = p ?? "lmstudio"; setForm({ ...form, provider: prov, base_url: providers[prov]?.base_url ?? "" }); setLocalModels([]); }}>
              <SelectTrigger className="h-8 text-xs bg-background border-border"><SelectValue /></SelectTrigger>
              <SelectContent className="bg-popover border-border">
                {Object.keys(providers).map((p) => <SelectItem key={p} value={p}>{p}</SelectItem>)}
              </SelectContent>
            </Select>
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Base URL</Label>
            <Input value={form.base_url} onChange={(e) => setForm({ ...form, base_url: e.target.value })} className="h-8 text-xs font-mono bg-background border-border" />
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Model ID</Label>
            <div className="flex gap-2">
              <Select value={form.model_id} onValueChange={(v: string | null) => setForm({ ...form, model_id: v ?? "" })}>
                <SelectTrigger className="h-8 text-xs font-mono bg-background border-border w-full">
                  <SelectValue placeholder="Нажмите, чтобы выбрать модель" />
                </SelectTrigger>
                <SelectContent className="bg-popover border-border max-h-60">
                  {localModels.length === 0 ? (
                    <div className="p-2 text-xs text-muted-foreground text-center">
                      {loadingModels ? "Ищу модели..." : "Модели не найдены — запустите LM Studio и нажмите «Обновить»"}
                    </div>
                  ) : (
                    localModels.map(m => <SelectItem key={m} value={m}>{m}</SelectItem>)
                  )}
                </SelectContent>
              </Select>
              {isLocal && (
                <Button size="sm" variant="outline" className="h-8 border-border shrink-0" onClick={() => loadLocal(form.provider, form.base_url ?? "")} disabled={loadingModels}>
                  {loadingModels ? "..." : "Обновить"}
                </Button>
              )}
            </div>
            {isLocal && localModels.length > 0 && !localModels.some((m) => /coder/i.test(m)) && (
              <p className="mt-1 text-[10px] text-yellow-500/90">
                Qwen 2.5 Coder не найден. Скачайте его в LM Studio (Discover → Qwen2.5-Coder) и нажмите «Обновить».
              </p>
            )}
          </div>
          {providers[form.provider]?.needsKey && (
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">API Key</Label>
              <Input type="password" value={form.api_key} onChange={(e) => setForm({ ...form, api_key: e.target.value })} className="h-8 text-xs font-mono bg-background border-border" />
            </div>
          )}
          <div className="grid grid-cols-3 gap-2">
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Temp</Label>
              <Input value={temperature} onChange={(e) => setTemperature(e.target.value)} className="h-8 text-xs font-mono bg-background border-border" />
            </div>
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Max tokens</Label>
              <Input value={maxTokens} onChange={(e) => setMaxTokens(e.target.value)} className="h-8 text-xs font-mono bg-background border-border" />
            </div>
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Context</Label>
              <Input value={contextSize} onChange={(e) => setContextSize(e.target.value)} className="h-8 text-xs font-mono bg-background border-border" />
            </div>
          </div>
          <label className="flex items-center gap-2 text-xs text-muted-foreground cursor-pointer">
            <input type="checkbox" checked={nativeTools} onChange={(e) => setNativeTools(e.target.checked)} className="accent-primary" />
            Поддержка function calling (tools) — включите для Qwen Coder
          </label>
          {error && <div className="text-xs text-red-400 break-words">{error}</div>}
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="ghost" size="sm" className="h-8 text-xs" onClick={onClose}>Отмена</Button>
            <Button size="sm" className="h-8 text-xs bg-primary hover:bg-primary/90" onClick={save} disabled={!form.name || !form.model_id}>Добавить</Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function AddSkillDialog({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [inst, setInst] = useState("");
  const [autoApply, setAutoApply] = useState(true);

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="bg-popover border-border max-w-md">
        <DialogHeader><DialogTitle className="text-sm">Новый скилл</DialogTitle></DialogHeader>
        <div className="space-y-3 pt-2">
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Название</Label>
            <Input placeholder="Например: Senior Rust Dev" value={name} onChange={(e) => setName(e.target.value)} className="h-8 text-xs bg-background border-border" />
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Краткое описание</Label>
            <Input placeholder="О чем этот скилл?" value={desc} onChange={(e) => setDesc(e.target.value)} className="h-8 text-xs bg-background border-border" />
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Инструкции (System Prompt)</Label>
            <textarea 
              placeholder="Ты — опытный разработчик на Rust. Всегда используй обработку ошибок через Result..." 
              value={inst} 
              onChange={(e) => setInst(e.target.value)} 
              className="w-full h-32 p-2 text-xs bg-background border border-border rounded-md focus:outline-none focus:ring-1 focus:ring-primary resize-none font-mono" 
            />
          </div>
          <label className="flex items-center gap-2 text-xs text-muted-foreground cursor-pointer">
            <input
              type="checkbox"
              checked={autoApply}
              onChange={(e) => setAutoApply(e.target.checked)}
              className="accent-primary"
            />
            Применять автоматически ко всем агентам
          </label>
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="ghost" size="sm" className="h-8 text-xs" onClick={onClose}>Отмена</Button>
            <Button size="sm" className="h-8 text-xs bg-primary hover:bg-primary/90" onClick={async () => { 
              await api.addSkill(name, desc, inst, autoApply); 
              onClose(); 
            }} disabled={!name || !inst}>Создать</Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function AddToolDialog({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [params, setParams] = useState(
    '{\n  "type": "object",\n  "properties": {\n    "path": { "type": "string", "description": "путь к файлу" }\n  },\n  "required": ["path"]\n}'
  );
  const [cmd, setCmd] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.addCustomTool({
        name: name.trim(),
        description: desc.trim(),
        parameters_json: params,
        command: cmd.trim(),
      });
      onClose();
    } catch (e) {
      setError(String(e).replace(/^Error:\s*/i, ""));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="bg-popover border-border max-w-lg">
        <DialogHeader><DialogTitle className="text-sm">Новый инструмент</DialogTitle></DialogHeader>
        <div className="space-y-3 pt-2 max-h-[70vh] overflow-y-auto pr-1">
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Имя (латиницей)</Label>
            <Input
              placeholder="lint_project"
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="h-8 text-xs font-mono bg-background border-border"
            />
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">
              Что делает — по этому описанию агент выбирает инструмент
            </Label>
            <Input
              placeholder="Проверяет проект линтером и возвращает список проблем"
              value={desc}
              onChange={(e) => setDesc(e.target.value)}
              className="h-8 text-xs bg-background border-border"
            />
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Команда</Label>
            <textarea
              placeholder="python scripts/lint.py --json"
              value={cmd}
              onChange={(e) => setCmd(e.target.value)}
              className="w-full h-16 p-2 text-xs font-mono bg-background border border-border rounded-md focus:outline-none focus:ring-1 focus:ring-primary resize-none"
            />
            <p className="mt-1 text-[10px] text-muted-foreground">
              Аргументы вызова — в переменной COVEN_ARGS, папка проекта — в COVEN_WORKSPACE.
            </p>
          </div>
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Параметры (JSON Schema)</Label>
            <textarea
              value={params}
              onChange={(e) => setParams(e.target.value)}
              className="w-full h-32 p-2 text-xs font-mono bg-background border border-border rounded-md focus:outline-none focus:ring-1 focus:ring-primary resize-none"
            />
          </div>
          {error && <div className="text-xs text-red-400 break-words">{error}</div>}
          <div className="flex justify-end gap-2 pt-1">
            <Button variant="ghost" size="sm" className="h-8 text-xs" onClick={onClose}>Отмена</Button>
            <Button
              size="sm"
              className="h-8 text-xs bg-primary hover:bg-primary/90"
              onClick={save}
              disabled={busy || !name.trim() || !desc.trim() || !cmd.trim()}
            >
              Добавить
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function ToggleRow({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="w-full flex items-center justify-between gap-4 text-left group"
    >
      <div className="min-w-0">
        <div className="text-sm font-medium">{label}</div>
        {hint && <div className="text-xs text-muted-foreground mt-0.5">{hint}</div>}
      </div>
      <div
        className={cn(
          "relative h-5 w-9 shrink-0 rounded-full transition-colors",
          checked ? "bg-primary" : "bg-border"
        )}
      >
        <span
          className={cn(
            "absolute top-0.5 h-4 w-4 rounded-full bg-background transition-all",
            checked ? "left-4.5" : "left-0.5"
          )}
        />
      </div>
    </button>
  );
}