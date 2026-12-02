use anyhow::Result;
use coven_core::{ModelCapabilities, Orchestrator, PermissionChecker, SubAgent, Tool};
use coven_graph::Graph;
use coven_memory::Memory;
use coven_models::{AnthropicAdapter, OllamaAdapter, OpenAiCompatAdapter};
use coven_permissions::{AskRequest, PermissionManager, PermissionMode};
use coven_tools::ToolRegistry;
use serde_json::json;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use tokio::sync::{mpsc, RwLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Модель, сохранённая в БД и загруженная в память как адаптер.
pub struct LoadedModel {
    pub id: Uuid,
    pub name: String,
    pub provider: String,
    pub adapter: Arc<dyn coven_core::ModelAdapter>,
    pub caps: coven_core::ModelCapabilities,
    pub params: serde_json::Value,
}

/// Общее состояние приложения.
/// Управляется Tauri через `app.manage(state)`.
pub struct AppState {
    pub db: SqlitePool,
    pub memory: Arc<Memory>,
    pub tools: Arc<ToolRegistry>,
    pub permission_manager: Arc<PermissionManager>,
    /// Карта: chat_id → cancellation token (для стоп-кнопки).
    pub active_cancellations: RwLock<HashMap<Uuid, CancellationToken>>,
    /// Чаты, за логами которых сейчас следит фоновый наблюдатель.
    pub watching: RwLock<std::collections::HashSet<Uuid>>,
    /// Граф по chat_id. Arc — чтобы инструменты могли обновлять его в памяти.
    pub graphs: Arc<RwLock<HashMap<Uuid, Graph>>>,
    /// Загруженные модели (id → adapter).
    pub models: RwLock<HashMap<Uuid, Arc<LoadedModel>>>,
    /// Настройки приложения.
    pub settings: RwLock<AppSettings>,
    /// Глобальный токен для emergency_stop.
    pub emergency_token: CancellationToken,
    /// Workspace по умолчанию.
    pub workspace: PathBuf,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AppSettings {
    pub language: String,        // "ru" | "en"
    pub permission_mode: String, // "auto" | "ask" | "readonly" | "custom"
    pub emergency_hotkey: String,
    pub default_workspace: String,
    /// Модель по умолчанию для «быстрых» чатов и новых проектов.
    #[serde(default)]
    pub default_model_id: Option<String>,
    /// Автоматически подключать встроенных субагентов (coder/reviewer/tester).
    #[serde(default = "default_true")]
    pub auto_subagents: bool,
    /// Просить агента проверить изменения перед финальным ответом.
    #[serde(default = "default_true")]
    pub auto_review: bool,
}

fn default_true() -> bool { true }

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "ru".into(),
            permission_mode: "ask".into(),
            emergency_hotkey: "ctrl+alt+esc".into(),
            default_workspace: ".".into(),
            default_model_id: None,
            auto_subagents: true,
            auto_review: true,
        }
    }
}

impl AppState {
    pub async fn init(app: &AppHandle) -> Result<(Arc<Self>, mpsc::Receiver<AskRequest>)> {
        // --- пути ---
        let data_dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| PathBuf::from("E:\\Coven\\data"));
        tokio::fs::create_dir_all(&data_dir).await?;
        let db_path = data_dir.join("coven.db");
        let ws_dir = data_dir.join("workspace");
        tokio::fs::create_dir_all(&ws_dir).await?;

        // --- БД ---
        let db = crate::db::open(&db_path).await?;

        // --- память ---
        let memory = Arc::new(Memory::open(&db_path).await?);

        // --- инструменты ---
        let tools = Arc::new(ToolRegistry::with_defaults());

        // --- settings из БД (нужны до permission manager: режим спрашивания) ---
        let settings = crate::db::load_settings(&db).await.unwrap_or_default();

        // --- permissions ---
        let (ask_tx, ask_rx) = mpsc::channel::<AskRequest>(16);
        let mode = match settings.permission_mode.as_str() {
            "auto" => PermissionMode::Auto,
            "readonly" => PermissionMode::ReadOnly,
            "custom" => PermissionMode::Custom,
            _ => PermissionMode::Ask,
        };
        let permission_manager = PermissionManager::new(mode, ask_tx);

        // --- emergency stop token (hotkey manager живёт отдельно, см. lib.rs setup) ---
        let emergency_token = CancellationToken::new();

        let state = Arc::new(Self {
            db,
            memory,
            tools,
            permission_manager,
            active_cancellations: RwLock::new(HashMap::new()),
            watching: RwLock::new(std::collections::HashSet::new()),
            graphs: Arc::new(RwLock::new(HashMap::new())),
            models: RwLock::new(HashMap::new()),
            settings: RwLock::new(settings),
            emergency_token,
            workspace: ws_dir,
        });

        // --- загрузка моделей из БД в память ---
        state.reload_models().await?;

        // --- стандартные скиллы, которые заметно улучшают качество кода ---
        state.seed_default_skills().await?;

        // --- если моделей нет, но LM Studio запущен — подключаем его сами ---
        if let Err(e) = state.auto_setup_lmstudio().await {
            tracing::warn!("auto setup LM Studio: {e}");
        }

        // --- загрузка графов ---
        state.reload_graphs().await?;

        Ok((state, ask_rx))
    }

    /// Перечитать модели из БД и сконструировать адаптеры.
    pub async fn reload_models(&self) -> Result<()> {
        let rows = crate::db::list_models(&self.db).await?;
        let mut map = HashMap::new();
        for row in rows {
            let caps: coven_core::ModelCapabilities =
                serde_json::from_str(&row.capabilities_json).unwrap_or_default();
            let params: serde_json::Value = serde_json::from_str(&row.params_json)
                .unwrap_or_else(|_| json!({}));
            let adapter: Arc<dyn coven_core::ModelAdapter> = match row.provider.as_str() {
                "ollama" => Arc::new(OllamaAdapter::new(
                    row.base_url.clone().unwrap_or_else(|| "http://localhost:11434".into()),
                    row.model_id.clone(),
                    caps.clone(),
                )),
                "anthropic" => Arc::new(AnthropicAdapter::new(
                    row.api_key_encrypted.clone().unwrap_or_default(),
                    row.model_id.clone(),
                )),
                "lmstudio" => Arc::new(OpenAiCompatAdapter::with_params(
                    row.base_url
                        .clone()
                        .unwrap_or_else(|| "http://127.0.0.1:1234/v1".into()),
                    None,
                    row.model_id.clone(),
                    caps.clone(),
                    params.clone(),
                )),
                _ => Arc::new(OpenAiCompatAdapter::with_params(
                    row.base_url.clone().unwrap_or_else(|| "https://api.openai.com/v1".into()),
                    row.api_key_encrypted.clone(),
                    row.model_id.clone(),
                    caps.clone(),
                    params.clone(),
                )),
            };
            map.insert(
                row.id,
                Arc::new(LoadedModel {
                    id: row.id,
                    name: row.name,
                    provider: row.provider,
                    adapter,
                    caps,
                    params,
                }),
            );
        }
        *self.models.write().await = map;
        Ok(())
    }

    /// Перечитать графы из БД.
    pub async fn reload_graphs(&self) -> Result<()> {
        let rows = crate::db::list_graphs(&self.db).await?;
        let mut map = HashMap::new();
        for row in rows {
            if let Ok(g) = serde_json::from_str::<Graph>(&row.data_json) {
                map.insert(g.id, g);
            }
        }
        *self.graphs.write().await = map;
        Ok(())
    }

    /// Собрать Orchestrator для конкретного чата.
    pub async fn build_orchestrator(
        &self,
        chat_id: Uuid,
        graph: &Graph,
    ) -> Result<(Arc<Orchestrator>, CancellationToken)> {
        let orch_node = graph
            .orchestrator()
            .ok_or_else(|| anyhow::anyhow!("в графе нет оркестратора"))?;

        // --- проект чата: рабочая папка и настройки ---
        let project = self.project_for_chat(chat_id).await;
        let workspace = match &project {
            Some(p) => {
                let dir = PathBuf::from(&p.workspace_path);
                tokio::fs::create_dir_all(&dir).await.ok();
                dir
            }
            None => self.workspace.clone(),
        };

        // Режим разрешений проекта важнее глобального: в проекте может быть
        // «спрашивать всегда» (по умолчанию) или «авто».
        if let Some(p) = &project {
            let mode = match p.permission_mode.as_str() {
                "auto" => PermissionMode::Auto,
                "readonly" => PermissionMode::ReadOnly,
                "custom" => PermissionMode::Custom,
                _ => PermissionMode::Ask,
            };
            self.permission_manager.set_mode(mode).await;
        }

        let settings = self.settings.read().await.clone();
        let project_model = project.as_ref().and_then(|p| p.model_id);
        let default_model = settings
            .default_model_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        let loaded = {
            let guard = self.models.read().await;
            let picked = orch_node
                .model_id
                .or(project_model)
                .or(default_model)
                .and_then(|id| guard.get(&id).cloned());
            picked.or_else(|| guard.values().next().cloned()).ok_or_else(|| {
                anyhow::anyhow!(
                    "модель не настроена: добавьте её в Настройки → Модели \
                     (для LM Studio есть кнопка «Подключить LM Studio»)"
                )
            })?
        };

        // Загружаем все скиллы, чтобы потом подмешать их агентам
        let all_skills = crate::db::list_skills(&self.db).await.unwrap_or_default();
        let skill_map: HashMap<String, String> = all_skills
            .iter()
            .map(|s| (s.id.clone(), s.instructions.clone()))
            .collect();
        let auto_skills = auto_skills_prompt(&all_skills);

        // Подмешиваем скиллы главному оркестратору
        let mut root_prompt = orch_node.system_prompt.clone();
        root_prompt.push_str(BUILTIN_CODING_PROTOCOL);
        if let Some(p) = &project {
            root_prompt.push_str(&project_prompt_block(p, &workspace));
        }
        for skill_id in &orch_node.skills {
            if let Some(text) = skill_map.get(&skill_id.to_string()) {
                root_prompt.push_str(&format!("\n\n## Скилл:\n{}", text));
            }
        }
        root_prompt.push_str(&auto_skills);
        if settings.auto_review {
            root_prompt.push_str(REVIEW_PROTOCOL);
        }

        let mut orch = Orchestrator::new(
            loaded.adapter.clone(),
            &root_prompt,
            self.permission_manager.clone() as Arc<dyn PermissionChecker>,
            workspace,
        )
        .with_context_size(loaded.caps.context_size);
        orch.temperature = loaded
            .params
            .get("temperature")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .unwrap_or(0.25);
        orch.max_steps = if loaded.caps.context_size <= 16_384 { 30 } else { 45 };

        // Врожденный инструмент создания субагентов (в режиме «спрашивать»
        // запуск субагента уходит пользователю на подтверждение).
        let current_temp = orch.temperature;
        let current_steps = orch.max_steps;

        add_unique(
            &mut orch,
            Arc::new(crate::agent_tools::SpawnAgentTool {
                db: self.db.clone(),
                graphs: self.graphs.clone(),
            }),
        );

        // Базовый набор инструментов нужен всегда — иначе агент не может даже
        // прочитать файл или запустить сборку. Раньше он появлялся только если
        // пользователь вручную отметил его в графе.
        for name in ESSENTIAL_TOOLS {
            if let Some(t) = self.tools.get(name) {
                add_unique(&mut orch, t);
            }
        }

        // инструменты оркестратора из графа (дополнительные)
        for name in &orch_node.tools {
            if let Some(t) = self.tools.get(name) {
                add_unique(&mut orch, t);
            }
        }

        // Свои инструменты пользователя (Настройки → Инструменты)
        for t in crate::db::list_custom_tools(&self.db).await.unwrap_or_default() {
            if !t.enabled {
                continue;
            }
            let params = serde_json::from_str(&t.parameters_json)
                .unwrap_or_else(|_| serde_json::json!({"type":"object","properties":{}}));
            add_unique(
                &mut orch,
                Arc::new(coven_tools::custom_tool::CommandTool {
                    name: t.name,
                    description: t.description,
                    parameters: params,
                    command: t.command,
                }),
            );
        }

        // Git — если включён в настройках проекта и установлен в системе
        let git_on = project.as_ref().map(|p| p.git_enabled).unwrap_or(false);
        if git_on && coven_tools::git_tools::git_available() {
            for name in ["git_status", "git_diff", "git_log", "git_commit", "git_init"] {
                if let Some(t) = self.tools.get(name) {
                    add_unique(&mut orch, t);
                }
            }
        }

        // Снимок инструментов для субагентов: без spawn_subagent, чтобы они
        // не размножались бесконтрольно.
        let sub_tools: Vec<Arc<dyn Tool>> = orch
            .root_tools
            .iter()
            .filter(|t| t.spec().name != "spawn_subagent")
            .cloned()
            .collect();

        // Универсальный инструмент делегирования: субагент создаётся «на лету»,
        // работает в своём контексте и сразу возвращает результат в текущем ходе.
        let current_temp = orch.temperature;
        let current_steps = orch.max_steps;

        add_unique(
            &mut orch,
            Arc::new(crate::agent_tools::DelegateTaskTool {
                model: loaded.adapter.clone(),
                tools: sub_tools.clone(),
                temperature: current_temp,
                max_steps: current_steps,
            }),
        );

        // Встроенные специалисты — работают даже в графе без субагентов.
        if settings.auto_subagents {
            let existing: HashSet<String> = graph
                .delegatable()
                .iter()
                .map(|n| n.name.clone())
                .collect();
            add_builtin_subagents(&mut orch, &loaded, &sub_tools, &auto_skills, &existing);
        }

        // субагенты из графа
        for node in graph.delegatable() {
            let sub_model = if let Some(mid) = node.model_id {
                self.models.read().await.get(&mid).cloned()
            } else {
                Some(loaded.clone())
            };
            let Some(sub_model) = sub_model else { continue };

            let mut sub_tools_node: Vec<Arc<dyn Tool>> = if node.tools.is_empty() {
                sub_tools.clone()
            } else {
                node.tools
                    .iter()
                    .filter_map(|tn| self.tools.get(tn))
                    .collect()
            };
            if sub_tools_node.is_empty() {
                sub_tools_node = sub_tools.clone();
            }

            // Подмешиваем скиллы субагенту
            let mut sub_prompt = node.system_prompt.clone();
            sub_prompt.push_str(BUILTIN_CODING_PROTOCOL);
            for skill_id in &node.skills {
                if let Some(text) = skill_map.get(&skill_id.to_string()) {
                    sub_prompt.push_str(&format!("\n\n## Скилл:\n{}", text));
                }
            }
            sub_prompt.push_str(&auto_skills);

            orch.add_subagent(
                &node.name,
                coven_core::SubAgent {
                    name: node.name.clone(),
                    system_prompt: sub_prompt,
                    model: sub_model.adapter.clone(),
                    tools: sub_tools_node,
                    can_delegate: node.can_spawn_subagents,
                },
            );
        }

        let token = CancellationToken::new();
        self.active_cancellations
            .write()
            .await
            .insert(chat_id, token.clone());

        Ok((Arc::new(orch), token))
    }

    /// Проект, к которому привязан чат (None — «быстрый» чат без проекта).
    pub async fn project_for_chat(&self, chat_id: Uuid) -> Option<crate::db::ProjectRow> {
        let pid = crate::db::chat_project(&self.db, chat_id).await.ok()??;
        crate::db::get_project(&self.db, pid).await.ok()?
    }

    /// Подключить LM Studio автоматически, если моделей ещё нет.
    /// Возвращает id созданной модели (или None, если LM Studio недоступен).
    pub async fn auto_setup_lmstudio(&self) -> Result<Option<Uuid>> {
        if !self.models.read().await.is_empty() {
            return Ok(None);
        }

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .build()?;
        let resp = match client
            .get("http://127.0.0.1:1234/v1/models")
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            _ => return Ok(None),
        };
        let body: serde_json::Value = resp.json().await.unwrap_or_else(|_| json!({}));
        let Some(items) = body["data"].as_array() else {
            return Ok(None);
        };
        let ids: Vec<String> = items
            .iter()
            .filter_map(|m| m["id"].as_str().map(str::to_string))
            .filter(|id| !id.to_lowercase().contains("embed"))
            .collect();
        if ids.is_empty() {
            return Ok(None);
        }

        // Приоритет: coder → qwen → любая не-embedding модель.
        let picked = ids
            .iter()
            .find(|id| id.to_lowercase().contains("coder"))
            .or_else(|| ids.iter().find(|id| id.to_lowercase().contains("qwen")))
            .or_else(|| ids.first())
            .cloned()
            .unwrap();

        let caps = ModelCapabilities::local_coder();
        let caps_json = serde_json::to_string(&caps)?;
        let params = json!({
            "temperature": 0.2,
            "top_p": 0.95,
            "repeat_penalty": 1.05
        });
        let params_json = serde_json::to_string(&params)?;
        let name = if picked.to_lowercase().contains("coder") {
            format!("{picked} (LM Studio)")
        } else {
            format!("{picked} (LM Studio)")
        };
        let id = crate::db::insert_model(
            &self.db,
            &name,
            "lmstudio",
            Some("http://127.0.0.1:1234/v1"),
            None,
            &picked,
            &caps_json,
            &params_json,
        )
        .await?;
        self.reload_models().await?;

        // Если модель по умолчанию не выбрана — выбираем только что найденную.
        let mut settings = self.settings.read().await.clone();
        if settings.default_model_id.is_none() {
            settings.default_model_id = Some(id.to_string());
            crate::db::save_settings(&self.db, &settings).await?;
            *self.settings.write().await = settings;
        }
        Ok(Some(id))
    }

    /// Стандартные скиллы. Добавляются один раз, если таблица скиллов пуста.
    async fn seed_default_skills(&self) -> Result<()> {
        if crate::db::count_skills(&self.db).await.unwrap_or(0) > 0 {
            return Ok(());
        }
        for (name, description, instructions) in DEFAULT_SKILLS {
            crate::db::insert_skill(&self.db, name, description, instructions, true).await?;
        }
        Ok(())
    }
}

/// Добавляет инструмент, если инструмента с таким именем ещё нет.
fn add_unique(orch: &mut Orchestrator, tool: Arc<dyn coven_core::Tool>) {
    let name = tool.spec().name;
    if !orch.root_tools.iter().any(|t| t.spec().name == name) {
        orch.add_tool(tool);
    }
}

/// Базовые инструменты, без которых агент не может писать код.
const ESSENTIAL_TOOLS: &[&str] = &[
    "file_read",
    "file_write",
    "file_list",
    "file_delete",
    "file_edit",
    "grep",
    "shell",
    "http_get",
    "http_post",
    "wait",
    "notify",
    "program_start",
    "program_logs",
    "program_stop",
    "program_list",
];

/// Общий «инженерный протокол» — добавляется всем агентам.
const BUILTIN_CODING_PROTOCOL: &str = r#"

## Протокол работы над кодом (обязателен)
Ты — senior software engineer. Работай как в реальном проекте, а не как чат-бот.

1. Сначала пойми задачу и код. Не пиши с нуля, пока не посмотрел, что уже есть:
   `file_list`, `file_read`, `grep`. Найди точки входа, зависимости и стиль проекта.
2. Составь короткий план (2–5 пунктов) и сразу выполняй его инструментами.
   Не спрашивай разрешения, если можешь принять разумное решение сам.
3. Меняй файлы минимально и точечно. Для правок используй `file_edit`, а не
   полную перезапись `file_write`. Не ломай существующее поведение.
4. Пиши законченный рабочий код: без TODO, заглушек, «...», псевдокода и
   выдуманных функций. Все импорты, типы и зависимости должны существовать.
5. Соблюдай стиль и архитектуру проекта. Не добавляй лишние библиотеки без
   необходимости. Если добавляешь — обнови файл зависимостей.
6. Проверяй результат. После изменений запусти сборку/тесты/линтер через
   `shell` (или команду проверки проекта). Если падает — читай ошибку,
   исправляй и проверяй снова, пока не станет зелёным.
7. Если в проекте есть команда запуска — запусти её через `program_start`,
   подожди и прочитай `program_logs`. Ошибки в логе исправляй сам.
8. Сложные задачи дели: используй `delegate_task` (универсальный субагент) или
   `delegate_to_<имя>` (специалист: coder/reviewer/tester/researcher).
   Субагент работает в отдельном контексте — дай ему конкретную задачу и
   критерий готовности.
9. Перед финальным ответом перечитай изменённые файлы и проверь, что задача
   действительно решена. В ответе кратко перечисли изменения и результаты
   проверки. Не выдумывай успех, если проверка не проходила.
10. Отвечай на языке пользователя. Код и имена — на языке проекта.

## Формат работы с инструментами
Если у модели есть native function calling — вызывай инструменты напрямую.
Если нет — верни ровно один JSON-блок:
```json
{"tool": "имя_инструмента", "arguments": { ... }}
```
После результата продолжай. Не вставляй JSON-вызов внутрь большого ответа.
"#;

const REVIEW_PROTOCOL: &str = r#"

## Проверка перед финалом
Перед финальным ответом сделай самопроверку:
- все ли изменённые файлы существуют и содержат полный код;
- нет ли синтаксических ошибок, забытых импортов и заглушек;
- проходит ли сборка/тесты/линтер;
- соответствует ли решение исходной задаче.
Если есть возможность, делегируй проверку субагенту reviewer или tester.
"#;

/// Автоматически применяемые скиллы (auto_apply = 1).
fn auto_skills_prompt(skills: &[crate::db::SkillRow]) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for s in skills.iter().filter(|s| s.auto_apply) {
        if used > 14_000 {
            break;
        }
        let text: String = s.instructions.chars().take(6_000).collect();
        out.push_str(&format!("\n\n## Скилл: {}\n{}\n", s.name, text.trim()));
        used += text.chars().count() + s.name.len() + 20;
    }
    out
}

/// Встроенные специалисты: доступны даже в графе без субагентов.
fn add_builtin_subagents(
    orch: &mut Orchestrator,
    loaded: &Arc<LoadedModel>,
    tools: &[Arc<dyn Tool>],
    auto_skills: &str,
    existing: &HashSet<String>,
) {
    let roles: [(&str, &str, &[&str]); 4] = [
        (
            "coder",
            "Ты — senior software engineer. Твоя задача — реализовать код качественно и полностью. \
             Изучи проект, внеси минимальные точечные правки, проверь сборку. \
             Верни краткий отчёт: что изменено, какие файлы, что проверено.",
            &[
                "file_read", "file_write", "file_edit", "grep", "file_list", "shell",
                "program_start", "program_logs", "program_stop", "program_list", "wait",
            ],
        ),
        (
            "reviewer",
            "Ты — строгий code reviewer. Не переписывай код без необходимости. \
             Найди баги, логические ошибки, проблемы безопасности, забытые импорты, \
             нарушения стиля и несоответствия задаче. Верни список конкретных замечаний \
             с файлами и строками, а также вердикт: готово или нужно исправить.",
            &["file_read", "grep", "file_list", "git_diff", "git_status"],
        ),
        (
            "tester",
            "Ты — инженер по тестированию. Запускай сборку, тесты, линтер и программу проекта. \
             Читай логи, находи причину падений и возвращай точный вывод и рекомендации. \
             Сам код меняй только если это тривиальная правка, иначе опиши, что исправить.",
            &[
                "file_read", "grep", "file_list", "shell", "program_start",
                "program_logs", "program_stop", "program_list", "wait",
            ],
        ),
        (
            "researcher",
            "Ты — исследователь кодовой базы. Изучи структуру проекта, зависимости, \
             точки входа и ключевые модули. Верни карту проекта и рекомендации, \
             где и что менять для задачи. Не меняй файлы.",
            &["file_read", "grep", "file_list", "http_get"],
        ),
    ];

    for (name, prompt, tool_names) in roles {
        if existing.contains(name) || orch.subagents.contains_key(name) {
            continue;
        }
        let mut picked: Vec<Arc<dyn Tool>> = tools
            .iter()
            .filter(|t| tool_names.contains(&t.spec().name.as_str()))
            .cloned()
            .collect();
        if picked.is_empty() {
            picked = tools.to_vec();
        }
        let system_prompt = format!("{prompt}{auto_skills}");
        orch.add_subagent(
            name,
            SubAgent {
                name: name.to_string(),
                system_prompt,
                model: loaded.adapter.clone(),
                tools: picked,
                can_delegate: false,
            },
        );
    }
}

/// Блок системного промпта про проект: рабочая папка, git, автопроверка, требования.
fn project_prompt_block(p: &crate::db::ProjectRow, workspace: &std::path::Path) -> String {
    let mut s = String::from("\n\n## Проект\n");
    s.push_str(&format!("Название: {}\n", p.name));
    s.push_str(&format!("Рабочая папка: {}\n", workspace.display()));
    s.push_str(
        "Все файлы создавай и меняй только внутри этой папки; пути в file_* — относительно неё.\n",
    );
    if p.git_enabled && coven_tools::git_tools::git_available() {
        s.push_str(
            "В проекте включён git: смотри состояние git_status/git_diff, \
             изменения фиксируй git_commit с осмысленным сообщением.\n",
        );
    }
    if let Some(cmd) = p.run_command.as_deref().filter(|c| !c.trim().is_empty()) {
        s.push_str(&format!(
            "Команда запуска проекта: `{cmd}` — запускай её через program_start.\n"
        ));
    }
    if let Some(cmd) = p.check_command.as_deref().filter(|c| !c.trim().is_empty()) {
        s.push_str(&format!(
            "Проверка проекта (сборка/тесты): `{cmd}`. Запускай её перед финальным ответом \
             и исправляй всё, что падает — пользователь не должен получать проект с ошибками.\n"
        ));
    }
    s.push_str(
        "Правило: не заканчивай задачу, пока не проверил результат — прочитай изменённые файлы, \
         запусти сборку/тесты, посмотри вывод. Если что-то падает — исправь и проверь снова.\n",
    );
    if p.auto_check {
        s.push_str(
            "После запуска программы подожди несколько секунд и прочитай её вывод через program_logs. \
             Если в выводе есть ошибки — сразу исправляй и перезапускай, не дожидаясь вопросов пользователя.\n",
        );
    }
    if !p.instructions.trim().is_empty() {
        s.push_str("\n### Требования проекта\n");
        s.push_str(p.instructions.trim());
        s.push('\n');
    }
    s
}

/// Стандартные скиллы — то самое «усиление» качества кода.
const DEFAULT_SKILLS: &[(&str, &str, &str)] = &[
    (
        "Инженерная дисциплина",
        "Как планировать, читать код и вносить минимальные изменения",
        r#"Работай как senior-инженер в большой команде.
- Сначала исследуй: найди файлы, зависимости, существующие паттерны.
- Планируй изменения списком, затем выполняй по одному пункту.
- Минимальный дифф: меняй только необходимое, не переформатируй чужие файлы.
- Для правок используй file_edit; file_write — только для новых файлов.
- Не оставляй TODO, заглушек, недописанных функций и «примерно так».
- Если не хватает данных — прочитай файл или запусти команду, а не выдумывай.
- Соблюдай стиль проекта: именование, структуру модулей, обработку ошибок.
- После изменений проверь сборку/тесты и исправь ошибки до конца."#,
    ),
    (
        "Отладка и проверка",
        "Как находить причину ошибок и доводить проект до зелёной сборки",
        r#"При любой ошибке действуй по алгоритму:
1. Прочитай полный текст ошибки, не только первую строку.
2. Найди файл и строку; прочитай окружающий код.
3. Сформулируй гипотезу о причине.
4. Исправь корень, а не симптом.
5. Перезапусти проверку. Повторяй, пока не пройдёт.
Не отключай тесты и не подавляй ошибки, чтобы «стало зелёным».
Если ошибка в окружении (нет зависимости, неверная команда) — исправь окружение
или явно скажи пользователю, что именно нужно установить.
Перед финальным ответом покажи, какая команда проверки была запущена и её результат."#,
    ),
    (
        "Качество кода",
        "Правила, которые отличают рабочий код от сгенерированного мусора",
        r#"Требования к коду:
- Код компилируется и запускается; все импорты и зависимости реальные.
- Функции небольшие и с понятными именами; нет дублирования.
- Ошибки обрабатываются явно; нет паники/исключений в штатных сценариях.
- Нет магических чисел без пояснения; константы вынесены.
- Нет «мертвого» кода и закомментированных блоков.
- Публичные API документированы, если это принято в проекте.
- Тесты/проверки обновлены, если менялось поведение.
- Безопасность: не логируй секреты, не выполняй недоверенный ввод как код.
- Производительность: не добавляй лишних циклов и копирований без причины."#,
    ),
    (
        "Локальная модель (LM Studio / Qwen Coder)",
        "Как работать с Qwen 2.5/3 Coder в LM Studio без потери качества",
        r#"Ты работаешь локально через LM Studio (OpenAI-совместимый API).
- Контекст ограничен. Не копируй в ответ целые файлы без необходимости.
- Используй инструменты: file_read для чтения, file_edit для правок, grep для поиска,
  shell для сборки/тестов, program_* для запуска приложения.
- Если native function calling недоступен, возвращай вызов инструмента отдельным
  JSON-блоком: {"tool": "имя", "arguments": {...}} и жди результат.
- Не пытайся «объяснить», что бы ты сделал — делай это инструментом.
- После каждого изменения проверяй результат, а не предполагай, что сработало.
- Держи ответы короткими: пользователю нужен рабочий код и факт проверки."#,
    ),
];
