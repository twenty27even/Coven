import { useEffect, useRef, useState } from "react";
import { useParams, useNavigate } from "react-router-dom";
import { Send, Square, Bot, User, Wrench, Sparkles, AlertCircle, Shield } from "lucide-react";
import { useI18n } from "../i18n";
import { api, onAgentEvent, AgentEventPayload, MessageSummary, ModelInfo } from "../lib/api";
import { cn, formatTime } from "../lib/utils";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { Badge } from "@/components/ui/badge";

interface LiveItem {
  kind: "thinking" | "tool_call" | "tool_result" | "final" | "error";
  agent: string;
  text?: string;
  name?: string;
  args?: unknown;
  result?: unknown;
}

const SUGGESTIONS = [
  "Напиши функцию на Rust для парсинга JSON",
  "Создай лендинг с тёмной темой",
  "Прочитай файл README.md и объясни проект",
  "Найди все TODO в проекте",
];

// Функция для очистки сырых JSON-тегов из истории
function cleanRawToolCalls(text: string): string {
  if (!text) return "";
  let cleaned = text;
  cleaned = cleaned.replace(/<tool_calls?>[\s\S]*?<\/tool_calls?>/gi, "");
  cleaned = cleaned.replace(/```json\s*\{[\s\S]*?"tool"[\s\S]*?\}\s*```/g, "");
  cleaned = cleaned.replace(/\{[\s\n]*"tool"[\s\n]*:[\s\S]*?\}/g, "");
  return cleaned.trim();
}

export default function ChatPage() {
  const { id: chatId } = useParams();
  const navigate = useNavigate();
  const { t, lang } = useI18n();
  const [messages, setMessages] = useState<MessageSummary[]>([]);
  const [live, setLive] = useState<LiveItem[]>([]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [permMode, setPermMode] = useState<string>("ask");
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!chatId) return;
    setMessages([]); setLive([]);
    api.loadMessages(chatId).then(setMessages).catch((e) => setError(String(e)));
  }, [chatId]);

  useEffect(() => {
    api.getSettings().then(s => setPermMode(s.permission_mode)).catch(() => {});
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onAgentEvent((p: AgentEventPayload) => {
      setLive((prev) => [...prev, {
        kind: p.kind, agent: p.agent, text: p.content ?? p.message,
        name: p.name, args: p.args, result: p.result,
      }]);
    }).then((fn) => (unlisten = fn));
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [messages, live]);

  const send = async () => {
    if (!chatId || !input.trim() || busy) return;
    const text = input.trim();
    setInput(""); setError(null); setBusy(true); setLive([]);
    setMessages((m) => [...m, {
      id: "tmp", role: "user", agent_id: null, content: text,
      tool_calls_json: null, created_at: new Date().toISOString(),
    }]);
    try {
      await api.sendMessage(chatId, text);
      setMessages(await api.loadMessages(chatId));
      setLive([]);
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };

  const stop = async () => { if (chatId) try { await api.stopCurrent(chatId); } catch {} };

  const newChatWithSuggestion = async (s: string) => {
    try {
      const graphJson = await api.getGraph();
      const graph = JSON.parse(graphJson);
      const id = await api.createChat(`Чат ${new Date().toLocaleDateString()}`, graph.id, lang);
      navigate(`/chat/${id}`);
      setTimeout(() => setInput(s), 100);
    } catch {}
  };

  if (!chatId || messages.length === 0 && live.length === 0) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center p-8">
        <div className="max-w-2xl w-full text-center">
          <div className="inline-flex items-center justify-center w-16 h-16 rounded-2xl bg-primary/10 mb-6">
            <Sparkles className="w-8 h-8 text-primary" />
          </div>
          <h1 className="text-3xl font-semibold mb-2 tracking-tight">Чем помочь?</h1>
          <p className="text-muted-foreground mb-8 text-sm">{t("chat.empty")}</p>

          <div className="grid grid-cols-2 gap-2 max-w-lg mx-auto">
            {SUGGESTIONS.map((s) => (
              <button
                key={s}
                onClick={() => newChatWithSuggestion(s)}
                className="text-left p-3 rounded-lg border border-border bg-card/50 hover:bg-secondary hover:border-muted-foreground transition-colors text-xs text-muted-foreground hover:text-foreground"
              >
                {s}
              </button>
            ))}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="flex-1 flex flex-col h-full overflow-hidden">
      
      {/* Контейнер для прокрутки */}
      <div ref={scrollRef} className="flex-1 overflow-y-auto min-h-0 w-full pb-4">
        <div className="max-w-3xl mx-auto px-6 py-8 space-y-6">
          {messages.map((m) => <MessageBubble key={m.id} m={m} />)}
          {live.map((l, i) => <LiveItemView key={i} item={l} />)}
          {busy && live.length === 0 && (
            <div className="flex items-center gap-2 text-muted-foreground text-sm">
              <div className="w-2 h-2 rounded-full bg-primary animate-pulse" />
              {t("chat.thinking")}...
            </div>
          )}
          {error && (
            <div className="flex items-start gap-2 p-3 rounded-lg bg-red-500/10 border border-red-500/30 text-red-400 text-sm">
              <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
              <div>{error}</div>
            </div>
          )}
        </div>
      </div>

      {/* Поле ввода (зафиксировано внизу) */}
      <div className="shrink-0 border-t border-border/50 bg-background/50 backdrop-blur-sm">
        <div className="max-w-3xl mx-auto p-4">
          <div className="flex items-center justify-between mb-2">
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <Shield className="w-3.5 h-3.5" />
              <span>Режим:</span>
              <select 
                value={permMode}
                onChange={async (e) => {
                  const mode = e.target.value;
                  setPermMode(mode);
                  const s = await api.getSettings();
                  s.permission_mode = mode;
                  await api.saveSettings(s);
                }}
                className="bg-transparent border-none text-foreground cursor-pointer focus:ring-0 text-xs font-medium outline-none"
              >
                <option value="auto" className="bg-background">Авто</option>
                <option value="ask" className="bg-background">Спрашивать</option>
                <option value="readonly" className="bg-background">Только чтение</option>
              </select>
            </div>
          </div>
          
          <div className="relative">
            <Textarea
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); }
              }}
              placeholder={t("chat.placeholder")}
              rows={1}
              disabled={busy}
              className="resize-none min-h-[52px] max-h-40 pr-24 bg-secondary/30 border-border focus-visible:ring-primary"
            />
            <div className="absolute right-2 bottom-2 flex gap-1">
              {busy ? (
                <Button onClick={stop} size="sm" variant="destructive" className="h-8">
                  <Square className="w-3.5 h-3.5 mr-1" />
                  {t("chat.stop")}
                </Button>
              ) : (
                <Button onClick={send} disabled={!input.trim()} size="sm" className="h-8 bg-primary hover:bg-primary/90 text-primary-foreground">
                  <Send className="w-3.5 h-3.5 mr-1" />
                  {t("chat.send")}
                </Button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

function MessageBubble({ m }: { m: MessageSummary }) {
  const isUser = m.role === "user";
  const Icon = isUser ? User : Bot;
  const displayContent = cleanRawToolCalls(m.content);
  
  if (!displayContent) return null; // Скрываем пустые сообщения, если там был только JSON

  return (
    <div className={cn("flex gap-3", isUser && "flex-row-reverse")}>
      <div className={cn("w-8 h-8 rounded-lg flex items-center justify-center shrink-0",
        isUser ? "bg-primary/20 text-primary" : "bg-secondary text-muted-foreground")}>
        <Icon className="w-4 h-4" />
      </div>
      <div className={cn("flex-1 min-w-0", isUser && "flex flex-col items-end")}>
        <div className={cn("inline-block px-4 py-2.5 rounded-2xl text-sm whitespace-pre-wrap break-words max-w-full",
          isUser ? "bg-primary text-primary-foreground" : "bg-secondary/50 text-foreground")}>
          {displayContent}
        </div>
        <div className="text-[10px] text-muted-foreground mt-1">{formatTime(m.created_at)}</div>
      </div>
    </div>
  );
}

function LiveItemView({ item }: { item: LiveItem }) {
  const { t } = useI18n();
  if (item.kind === "thinking") {
    return (
      <div className="flex gap-3">
        <div className="w-8 h-8 rounded-lg bg-secondary flex items-center justify-center shrink-0">
          <Bot className="w-4 h-4 text-muted-foreground" />
        </div>
        <div className="flex-1">
          <Badge variant="secondary" className="mb-1 text-[10px] bg-secondary text-muted-foreground border-0">
            {item.agent} · {t("chat.thinking")}
          </Badge>
          <div className="text-sm text-foreground whitespace-pre-wrap">{cleanRawToolCalls(item.text || "...")}</div>
        </div>
      </div>
    );
  }
  if (item.kind === "tool_call") {
    return (
      <div className="flex gap-3">
        <div className="w-8 h-8 rounded-lg bg-yellow-500/10 flex items-center justify-center shrink-0">
          <Wrench className="w-4 h-4 text-yellow-500" />
        </div>
        <div className="flex-1 min-w-0">
          <Badge className="mb-1 text-[10px] bg-yellow-500/10 text-yellow-500 border-0">
            {t("chat.toolCall")}: {item.name}
          </Badge>
          <pre className="text-xs bg-secondary/50 px-3 py-2 rounded-lg overflow-auto max-h-32 text-muted-foreground border border-border">
            {JSON.stringify(item.args, null, 2)}
          </pre>
        </div>
      </div>
    );
  }
  if (item.kind === "tool_result") {
    return (
      <div className="flex gap-3 opacity-70">
        <div className="w-8 h-8 rounded-lg bg-green-500/10 flex items-center justify-center shrink-0">
          <Wrench className="w-4 h-4 text-green-500" />
        </div>
        <div className="flex-1 min-w-0">
          <Badge className="mb-1 text-[10px] bg-green-500/10 text-green-500 border-0">
            {t("chat.toolResult")}: {item.name}
          </Badge>
          <pre className="text-xs bg-secondary/50 px-3 py-2 rounded-lg overflow-auto max-h-40 text-muted-foreground border border-border">
            {typeof item.result === "string" ? item.result : JSON.stringify(item.result, null, 2)}
          </pre>
        </div>
      </div>
    );
  }
  if (item.kind === "error") {
    return (
      <div className="flex gap-2 p-3 rounded-lg bg-red-500/10 border border-red-500/30 text-red-400 text-sm">
        <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
        <div>{item.text}</div>
      </div>
    );
  }
  return null;
}