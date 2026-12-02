import { Shield, AlertTriangle, Bot, Terminal, GitBranch, FileText } from "lucide-react";
import { useI18n } from "../i18n";
import { api, PermissionPrompt } from "../lib/api";
import { Button } from "@/components/ui/button";

interface Props {
  prompt: PermissionPrompt;
  onClose: () => void;
}

const ACTION_META: Record<string, { label: string; icon: any }> = {
  "agent.spawn": { label: "Запустить субагента", icon: Bot },
  "process.start": { label: "Запустить программу", icon: Terminal },
  "process.stop": { label: "Остановить программу", icon: Terminal },
  "git.commit": { label: "Сделать коммит", icon: GitBranch },
  "git.init": { label: "Инициализировать git", icon: GitBranch },
  "fs.write": { label: "Записать файл", icon: FileText },
  "fs.delete": { label: "Удалить файл", icon: FileText },
  "shell.exec": { label: "Выполнить команду", icon: Terminal },
};

export default function PermissionDialog({ prompt, onClose }: Props) {
  const { t } = useI18n();

  const respond = async (decision: "approved" | "denied") => {
    try {
      await api.respondPermission(prompt.id, decision);
    } finally {
      onClose();
    }
  };

  const dangerColors: Record<string, string> = {
    safe: "text-green-400 bg-green-400/10",
    low: "text-blue-400 bg-blue-400/10",
    medium: "text-yellow-400 bg-yellow-400/10",
    high: "text-red-400 bg-red-400/10",
  };

  const meta = ACTION_META[prompt.action];
  const Icon = meta?.icon ?? Shield;
  const payload = (prompt.payload ?? {}) as Record<string, unknown>;

  // Показываем главные поля запроса человеческим языком, остальное — как JSON.
  const summary: Array<[string, string]> = [];
  if (typeof payload.name === "string" && prompt.action === "agent.spawn") {
    summary.push(["Имя субагента", payload.name]);
  }
  if (typeof payload.system_prompt === "string" && prompt.action === "agent.spawn") {
    summary.push(["Задача", payload.system_prompt]);
  }
  if (typeof payload.command === "string") summary.push(["Команда", payload.command]);
  if (typeof payload.message === "string" && prompt.action === "git.commit") {
    summary.push(["Сообщение коммита", payload.message]);
  }
  if (typeof payload.path === "string") summary.push(["Путь", payload.path]);
  if (typeof payload.cmd === "string") summary.push(["Команда", payload.cmd]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm">
      <div className="rounded-xl border border-border bg-card p-6 max-w-lg w-full mx-4 shadow-2xl">
        <div className="flex items-center gap-3 mb-4">
          <div className="p-2 rounded-lg bg-primary/15">
            <Icon className="w-5 h-5 text-primary" />
          </div>
          <div>
            <h2 className="text-sm font-semibold">{t("permission.title")}</h2>
            <p className="text-xs text-muted-foreground">{meta?.label ?? prompt.action}</p>
          </div>
        </div>

        <div className="space-y-3 mb-6">
          {summary.length > 0 && (
            <div className="space-y-2">
              {summary.map(([k, v]) => (
                <div key={k}>
                  <div className="text-[10px] uppercase text-muted-foreground mb-0.5">{k}</div>
                  <div className="text-xs bg-secondary/40 border border-border rounded-lg px-3 py-2 whitespace-pre-wrap break-words max-h-40 overflow-auto">
                    {v}
                  </div>
                </div>
              ))}
            </div>
          )}

          <div className="flex items-center gap-2">
            <span className="text-[10px] uppercase text-muted-foreground">{t("permission.danger")}</span>
            <span className={`inline-block px-2 py-0.5 rounded text-[10px] font-medium ${dangerColors[prompt.danger] ?? ""}`}>
              {prompt.danger}
            </span>
          </div>

          {summary.length === 0 && (
            <pre className="text-[11px] bg-secondary/40 border border-border px-3 py-2 rounded-lg overflow-auto max-h-40">
              {JSON.stringify(prompt.payload, null, 2)}
            </pre>
          )}

          <div className="flex items-start gap-2 text-[11px] text-muted-foreground">
            <AlertTriangle className="w-3.5 h-3.5 shrink-0 mt-0.5 text-yellow-500" />
            Разрешите только если понимаете, что именно сделает агент. Отказ остановит этот шаг.
          </div>
        </div>

        <div className="flex gap-2 justify-end">
          <Button variant="ghost" size="sm" className="h-8 text-xs" onClick={() => respond("denied")}>
            {t("permission.deny")}
          </Button>
          <Button size="sm" className="h-8 text-xs bg-primary hover:bg-primary/90" onClick={() => respond("approved")}>
            {t("permission.allow")}
          </Button>
        </div>
      </div>
    </div>
  );
}
