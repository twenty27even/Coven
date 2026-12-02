import { create } from "zustand";

export type Lang = "ru" | "en";

type Dict = Record<string, string>;

const ru: Dict = {
  "app.name": "Coven",
  "nav.chat": "Чат",
  "nav.graph": "Граф",
  "nav.memory": "Память",
  "nav.settings": "Настройки",
  "nav.newChat": "Новый чат",
  "nav.chats": "Чаты",
  "chat.placeholder": "Спросите что-нибудь...",
  "chat.send": "Отправить",
  "chat.stop": "Стоп",
  "chat.empty": "Начните диалог. Coven умеет писать код, работать с файлами, управлять компьютером.",
  "chat.thinking": "думает",
  "chat.toolCall": "вызов инструмента",
  "chat.toolResult": "результат",
  "graph.title": "Граф агентов",
  "graph.addAgent": "Добавить агента",
  "graph.save": "Сохранить",
  "graph.orchestrator": "Оркестратор",
  "graph.worker": "Работник",
  "graph.specialist": "Специалист",
  "memory.title": "Память и уроки",
  "memory.lessons": "Уроки (ошибки)",
  "memory.facts": "Факты",
  "memory.forget": "Забыть",
  "memory.empty": "Пока пусто. Агент ещё не ошибался — или ошибки не сохранены.",
  "settings.title": "Настройки",
  "settings.models": "Модели",
  "settings.permissions": "Разрешения",
  "settings.hotkey": "Хоткей стопа",
  "settings.language": "Язык интерфейса",
  "settings.agentLang": "Язык ответа агента",
  "settings.save": "Сохранить",
  "settings.addModel": "Добавить модель",
  "settings.testModel": "Тест",
  "settings.deleteModel": "Удалить",
  "settings.mode.auto": "Авто (без спроса)",
  "settings.mode.ask": "Спрашивать",
  "settings.mode.readonly": "Только чтение",
  "settings.mode.custom": "Свои правила",
  "permission.title": "Агент спрашивает разрешение",
  "permission.action": "Действие",
  "permission.danger": "Уровень опасности",
  "permission.allow": "Разрешить",
  "permission.deny": "Запретить",
  "common.cancel": "Отмена",
  "common.save": "Сохранить",
  "common.delete": "Удалить",
  "common.close": "Закрыть",
  "common.loading": "Загрузка...",
};

const en: Dict = {
  "app.name": "Coven",
  "nav.chat": "Chat",
  "nav.graph": "Graph",
  "nav.memory": "Memory",
  "nav.settings": "Settings",
  "nav.newChat": "New chat",
  "nav.chats": "Chats",
  "chat.placeholder": "Ask anything...",
  "chat.send": "Send",
  "chat.stop": "Stop",
  "chat.empty": "Start a conversation. Coven can write code, work with files, control your computer.",
  "chat.thinking": "thinking",
  "chat.toolCall": "tool call",
  "chat.toolResult": "result",
  "graph.title": "Agent graph",
  "graph.addAgent": "Add agent",
  "graph.save": "Save",
  "graph.orchestrator": "Orchestrator",
  "graph.worker": "Worker",
  "graph.specialist": "Specialist",
  "memory.title": "Memory & lessons",
  "memory.lessons": "Lessons (mistakes)",
  "memory.facts": "Facts",
  "memory.forget": "Forget",
  "memory.empty": "Empty. The agent hasn't made mistakes yet — or none were saved.",
  "settings.title": "Settings",
  "settings.models": "Models",
  "settings.permissions": "Permissions",
  "settings.hotkey": "Stop hotkey",
  "settings.language": "Interface language",
  "settings.agentLang": "Agent reply language",
  "settings.save": "Save",
  "settings.addModel": "Add model",
  "settings.testModel": "Test",
  "settings.deleteModel": "Delete",
  "settings.mode.auto": "Auto (no prompt)",
  "settings.mode.ask": "Ask",
  "settings.mode.readonly": "Read only",
  "settings.mode.custom": "Custom rules",
  "permission.title": "Agent asks for permission",
  "permission.action": "Action",
  "permission.danger": "Danger level",
  "permission.allow": "Allow",
  "permission.deny": "Deny",
  "common.cancel": "Cancel",
  "common.save": "Save",
  "common.delete": "Delete",
  "common.close": "Close",
  "common.loading": "Loading...",
};

const dicts = { ru, en };

interface I18nState {
  lang: Lang;
  setLang: (l: Lang) => void;
  t: (key: string) => string;
}

export const useI18n = create<I18nState>((set, get) => ({
  lang: (localStorage.getItem("coven.lang") as Lang) || "ru",
  setLang: (l) => {
    localStorage.setItem("coven.lang", l);
    set({ lang: l });
  },
  t: (key) => {
    const { lang } = get();
    return dicts[lang][key] ?? key;
  },
}));