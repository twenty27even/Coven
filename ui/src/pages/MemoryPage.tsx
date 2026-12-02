import { useEffect, useState } from "react";
import { Trash2, BookOpen, Brain } from "lucide-react";
import { useI18n } from "../i18n";
import { api, LessonInfo, FactInfo } from "../lib/api";

export default function MemoryPage() {
  const { t } = useI18n();
  const [lessons, setLessons] = useState<LessonInfo[]>([]);
  const [facts, setFacts] = useState<FactInfo[]>([]);
  const [tab, setTab] = useState<"lessons" | "facts">("lessons");

  const refresh = async () => {
    try { setLessons(await api.listLessons()); } catch {}
    try { setFacts(await api.listFacts()); } catch {}
  };

  useEffect(() => { refresh(); }, []);

  const forget = async (id: string) => {
    await api.forgetLesson(id);
    await refresh();
  };

  return (
    <div className="flex-1 overflow-y-auto p-6">
      <div className="max-w-3xl mx-auto">
        <h1 className="text-2xl font-bold mb-4">{t("memory.title")}</h1>

        <div className="flex gap-2 mb-4">
          <button
            onClick={() => setTab("lessons")}
            className={tab === "lessons" ? "btn-primary" : "btn-ghost"}
          >
            <BookOpen className="w-4 h-4" />
            {t("memory.lessons")} ({lessons.length})
          </button>
          <button
            onClick={() => setTab("facts")}
            className={tab === "facts" ? "btn-primary" : "btn-ghost"}
          >
            <Brain className="w-4 h-4" />
            {t("memory.facts")} ({facts.length})
          </button>
        </div>

        {tab === "lessons" && (
          <div className="space-y-3">
            {lessons.length === 0 && (
              <div className="text-center text-gray-500 py-12">{t("memory.empty")}</div>
            )}
            {lessons.map((l) => (
              <div key={l.id} className="card p-4">
                <div className="flex items-start justify-between gap-3">
                  <div className="flex-1 min-w-0">
                    <div className="text-xs text-gray-500 mb-1">
                      {l.context} · hits: {l.hits}
                    </div>
                    <div className="text-sm text-red-400 mb-1">
                      ❌ {l.mistake}
                    </div>
                    <div className="text-sm text-green-400">
                      ✅ {l.correct_action}
                    </div>
                  </div>
                  <button onClick={() => forget(l.id)} className="btn-ghost text-red-400">
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {tab === "facts" && (
          <div className="space-y-3">
            {facts.length === 0 && (
              <div className="text-center text-gray-500 py-12">{t("memory.empty")}</div>
            )}
            {facts.map((f) => (
              <div key={f.id} className="card p-4">
                <div className="text-xs text-gray-500 mb-1">{f.kind} · {f.agent_id ?? "global"}</div>
                <div className="text-sm">{f.content}</div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}