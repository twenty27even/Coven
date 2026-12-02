import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, GitBranch } from "lucide-react";
import { api, ModelInfo, ProjectInfo, ProjectInput } from "../lib/api";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";

interface Props {
  project?: ProjectInfo | null;
  onClose: () => void;
  onSaved: () => void;
}

const PERMISSION_MODES = [
  { id: "ask", label: "Спрашивать подтверждение" },
  { id: "auto", label: "Авто, без подтверждений" },
  { id: "readonly", label: "Только чтение" },
];

export default function ProjectDialog({ project, onClose, onSaved }: Props) {
  const [form, setForm] = useState<ProjectInput>({
    name: project?.name ?? "",
    workspace_path: project?.workspace_path ?? "",
    model_id: project?.model_id ?? null,
    permission_mode: project?.permission_mode ?? "ask",
    git_enabled: project?.git_enabled ?? true,
    auto_check: project?.auto_check ?? true,
    run_command: project?.run_command ?? "",
    check_command: project?.check_command ?? "",
    instructions: project?.instructions ?? "",
  });
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [gitOk, setGitOk] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.listModels().then(setModels).catch(() => {});
    api.gitAvailable().then(setGitOk).catch(() => setGitOk(false));
  }, []);

  const pickFolder = async () => {
    try {
      const dir = await open({ directory: true, multiple: false, title: "Рабочая папка проекта" });
      if (typeof dir === "string") setForm((f) => ({ ...f, workspace_path: dir }));
    } catch (e) {
      setError(String(e));
    }
  };

  const save = async () => {
    setBusy(true);
    setError(null);
    const payload: ProjectInput = {
      ...form,
      model_id: form.model_id || null,
      run_command: form.run_command?.trim() ? form.run_command : null,
      check_command: form.check_command?.trim() ? form.check_command : null,
    };
    try {
      if (project) await api.updateProject(project.id, payload);
      else await api.createProject(payload);
      onSaved();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="bg-popover border-border max-w-lg">
        <DialogHeader>
          <DialogTitle className="text-sm">
            {project ? "Настройки проекта" : "Новый проект"}
          </DialogTitle>
        </DialogHeader>

        <div className="space-y-3 pt-2 max-h-[70vh] overflow-y-auto pr-1">
          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Название проекта</Label>
            <Input
              placeholder="Например: Магазин на Next.js"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              className="h-8 text-xs bg-background border-border"
            />
          </div>

          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">Рабочая папка</Label>
            <div className="flex gap-2">
              <Input
                placeholder="E:\projects\my-app"
                value={form.workspace_path}
                onChange={(e) => setForm({ ...form, workspace_path: e.target.value })}
                className="h-8 text-xs font-mono bg-background border-border"
              />
              <Button
                size="sm"
                variant="outline"
                className="h-8 border-border shrink-0"
                onClick={pickFolder}
              >
                <FolderOpen className="w-3.5 h-3.5 mr-1" />
                Выбрать
              </Button>
            </div>
            <p className="mt-1 text-[10px] text-muted-foreground">
              Все чаты проекта работают и создают код только в этой папке.
            </p>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Модель проекта</Label>
              <select
                value={form.model_id ?? ""}
                onChange={(e) => setForm({ ...form, model_id: e.target.value || null })}
                className="h-8 w-full rounded-md border border-border bg-background px-2 text-xs"
              >
                <option value="">Первая доступная</option>
                {models.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <Label className="text-[10px] uppercase text-muted-foreground">Подтверждения</Label>
              <select
                value={form.permission_mode}
                onChange={(e) => setForm({ ...form, permission_mode: e.target.value })}
                className="h-8 w-full rounded-md border border-border bg-background px-2 text-xs"
              >
                {PERMISSION_MODES.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="space-y-2 rounded-lg border border-border/60 p-3">
            <label className="flex items-start gap-2 text-xs">
              <input
                type="checkbox"
                checked={!!form.git_enabled}
                disabled={!gitOk}
                onChange={(e) => setForm({ ...form, git_enabled: e.target.checked })}
                className="mt-0.5 accent-primary"
              />
              <span>
                <span className="flex items-center gap-1 font-medium">
                  <GitBranch className="w-3.5 h-3.5" /> Git
                </span>
                <span className="text-muted-foreground">
                  {gitOk
                    ? "Агент сможет смотреть статус, diff и делать коммиты."
                    : "Git не найден в системе — установите Git for Windows."}
                </span>
              </span>
            </label>

            <label className="flex items-start gap-2 text-xs">
              <input
                type="checkbox"
                checked={!!form.auto_check}
                onChange={(e) => setForm({ ...form, auto_check: e.target.checked })}
                className="mt-0.5 accent-primary"
              />
              <span>
                <span className="font-medium">Автопроверка запуска</span>
                <span className="block text-muted-foreground">
                  Агент сам читает лог запущенной программы и исправляет ошибки, пока вы тестируете.
                </span>
              </span>
            </label>
          </div>

          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">
              Команда запуска (необязательно)
            </Label>
            <Input
              placeholder="npm run dev"
              value={form.run_command ?? ""}
              onChange={(e) => setForm({ ...form, run_command: e.target.value })}
              className="h-8 text-xs font-mono bg-background border-border"
            />
          </div>

          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">
              Команда проверки — сборка или тесты
            </Label>
            <Input
              placeholder="npm run build && npm test"
              value={form.check_command ?? ""}
              onChange={(e) => setForm({ ...form, check_command: e.target.value })}
              className="h-8 text-xs font-mono bg-background border-border"
            />
            <p className="mt-1 text-[10px] text-muted-foreground">
              Агент запускает её перед финальным ответом и сам исправляет всё, что падает.
            </p>
          </div>

          <div>
            <Label className="text-[10px] uppercase text-muted-foreground">
              Требования и правила проекта
            </Label>
            <textarea
              placeholder="Например: TypeScript strict, никаких any; компоненты в src/components; тесты обязательны."
              value={form.instructions}
              onChange={(e) => setForm({ ...form, instructions: e.target.value })}
              className="w-full h-24 p-2 text-xs bg-background border border-border rounded-md focus:outline-none focus:ring-1 focus:ring-primary resize-none"
            />
          </div>

          {error && <div className="text-xs text-red-400 break-words">{error}</div>}

          <div className="flex justify-end gap-2 pt-1">
            <Button variant="ghost" size="sm" className="h-8 text-xs" onClick={onClose}>
              Отмена
            </Button>
            <Button
              size="sm"
              className="h-8 text-xs bg-primary hover:bg-primary/90"
              onClick={save}
              disabled={busy || !form.name.trim() || !form.workspace_path.trim()}
            >
              {project ? "Сохранить" : "Создать проект"}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
