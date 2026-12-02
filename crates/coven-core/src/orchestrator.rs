use crate::error::{CovenError, Result};
use crate::traits::{ModelAdapter, PermissionChecker, Tool, ToolContext};
use crate::types::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Событие, которое orchestrator отправляет в UI/Telegram.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    Thinking { agent: String, content: String },
    ToolCall { agent: String, name: String, args: serde_json::Value },
    ToolResult { agent: String, name: String, result: serde_json::Value },
    Final { agent: String, content: String },
    Error { agent: String, message: String },
}

pub struct SubAgent {
    pub name: String,
    pub system_prompt: String,
    pub model: Arc<dyn ModelAdapter>,
    pub tools: Vec<Arc<dyn Tool>>,
    pub can_delegate: bool,
}

pub struct Orchestrator {
    pub root_agent: String,
    pub root_model: Arc<dyn ModelAdapter>,
    pub root_system: String,
    pub root_tools: Vec<Arc<dyn Tool>>,
    pub subagents: HashMap<String, SubAgent>,
    pub permission_checker: Arc<dyn PermissionChecker>,
    pub workspace: PathBuf,
    pub max_steps: usize,
    /// Температура для кода: ниже — стабильнее и точнее. Чат можно поднять.
    pub temperature: f32,
    /// Сколько символов истории максимум отправлять модели. Локальные модели
    /// с контекстом 8–32k не должны получать бесконечно растущий лог.
    pub context_chars: usize,
}

impl Orchestrator {
    pub fn new(
        root_model: Arc<dyn ModelAdapter>,
        root_system: impl Into<String>,
        permission_checker: Arc<dyn PermissionChecker>,
        workspace: PathBuf,
    ) -> Self {
        Self {
            root_agent: "orchestrator".into(),
            root_model,
            root_system: root_system.into(),
            root_tools: Vec::new(),
            subagents: HashMap::new(),
            permission_checker,
            workspace,
            max_steps: 40,
            temperature: 0.25,
            context_chars: 96_000,
        }
    }

    /// Подогнать бюджет контекста под возможности модели (с запасом на ответ).
    pub fn with_context_size(mut self, context_tokens: usize) -> Self {
        let tokens = context_tokens.clamp(4_096, 262_144);
        // ~3 символа на токен; оставляем половину окна на ответ и инструменты.
        self.context_chars = (tokens * 3 / 2).max(24_000);
        self
    }

    pub fn add_tool(&mut self, t: Arc<dyn Tool>) { self.root_tools.push(t); }

    pub fn add_subagent(&mut self, name: impl Into<String>, agent: SubAgent) {
        self.subagents.insert(name.into(), agent);
    }

    /// Главный цикл. Возвращает финальный ответ.
    pub async fn run(
        &self,
        chat_id: Uuid,
        user_message: &str,
        events: Option<mpsc::UnboundedSender<AgentEvent>>,
        cancellation: CancellationToken,
    ) -> Result<String> {
        let mut messages = vec![Message::system(self.build_system_prompt())];
        messages.push(Message::user(user_message));

        // Собираем ToolSpec: реальные тулзы + виртуальные "делегируй агенту X"
        let mut specs: Vec<ToolSpec> = self.root_tools.iter().map(|t| t.spec()).collect();
        for (name, sa) in &self.subagents {
            specs.push(delegation_spec(name, &sa.system_prompt));
        }
        // Карта «имя инструмента делегирования → ключ субагента». Имена
        // субагентов могут быть русскими, а function name в API — только ASCII.
        let delegation_keys: HashMap<String, String> = self
            .subagents
            .keys()
            .map(|n| (delegate_tool_name(n), n.clone()))
            .collect();

        // Для "глупых" моделей — добавляем инструкцию про JSON-формат
        if !self.root_model.capabilities().native_tool_calls && !specs.is_empty() {
            let block = tools_as_prompt_block(&specs);
            messages[0].content.push_str(&block);
        }

        let mut step = 0;
        loop {
            if cancellation.is_cancelled() {
                return Err(CovenError::Cancelled);
            }
            step += 1;
            if step > self.max_steps {
                return Ok("⚠️ Достигнут лимит шагов. Останавливаюсь.".into());
            }

            let req = CompletionRequest {
                model: self.root_model.provider().into(),
                messages: compact_messages(&messages, self.context_chars),
                tools: specs.clone(),
                temperature: self.temperature,
                max_tokens: Some(self.root_model.capabilities().max_output_tokens.max(2048)),
                stream: false,
            };

            let resp = match self.root_model.complete(req).await {
                Ok(r) => r,
                Err(e) => {
                    let _ = events.as_ref().map(|tx| tx.send(AgentEvent::Error {
                        agent: self.root_agent.clone(),
                        message: e.to_string(),
                    }));
                    return Err(e);
                }
            };

            if let Some(tx) = &events {
                let _ = tx.send(AgentEvent::Thinking {
                    agent: self.root_agent.clone(),
                    content: resp.content.clone(),
                });
            }

            if resp.tool_calls.is_empty() {
                if let Some(tx) = &events {
                    let _ = tx.send(AgentEvent::Final {
                        agent: self.root_agent.clone(),
                        content: resp.content.clone(),
                    });
                }
                return Ok(resp.content);
            }

            messages.push(Message::assistant(resp.content.clone(), Some(resp.tool_calls.clone())));

            for call in &resp.tool_calls {
                if let Some(tx) = &events {
                    let _ = tx.send(AgentEvent::ToolCall {
                        agent: self.root_agent.clone(),
                        name: call.name.clone(),
                        args: call.arguments.clone(),
                    });
                }

                // Делегирование субагенту?
                if call.name.starts_with("delegate_to_") {
                    let Some(sub_name) = delegation_keys.get(&call.name).cloned() else {
                        let result = serde_json::json!({"error": format!("unknown subagent tool: {}", call.name)});
                        if let Some(tx) = &events {
                            let _ = tx.send(AgentEvent::ToolResult {
                                agent: self.root_agent.clone(),
                                name: call.name.clone(),
                                result: result.clone(),
                            });
                        }
                        messages.push(Message::tool(
                            serde_json::to_string(&result).unwrap_or_default(),
                            &call.id,
                            &call.name,
                        ));
                        continue;
                    };
                    let result = self
                        .run_subagent(chat_id, &sub_name, &call.arguments, events.clone(), cancellation.clone())
                        .await
                        .map(|s| serde_json::json!({"result": s}))
                        .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}));
                    if let Some(tx) = &events {
                        let _ = tx.send(AgentEvent::ToolResult {
                            agent: self.root_agent.clone(),
                            name: call.name.clone(),
                            result: result.clone(),
                        });
                    }
                    messages.push(Message::tool(
                        serde_json::to_string(&result).unwrap_or_default(),
                        &call.id,
                        &call.name,
                    ));
                    continue;
                }

                // Обычный инструмент
                let tool = self.root_tools.iter().find(|t| t.spec().name == call.name).cloned();
                let result = match tool {
                    Some(t) => {
                        let ctx = ToolContext {
                            chat_id,
                            agent_id: None,
                            workspace_dir: self.workspace.clone(),
                            permission_checker: self.permission_checker.clone(),
                            cancellation: cancellation.clone(),
                            events: events.clone(),
                        };
                        t.execute(call.arguments.clone(), &ctx).await
                            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
                    }
                    None => serde_json::json!({"error": format!("unknown tool: {}", call.name)}),
                };

                if let Some(tx) = &events {
                    let _ = tx.send(AgentEvent::ToolResult {
                        agent: self.root_agent.clone(),
                        name: call.name.clone(),
                        result: result.clone(),
                    });
                }

                messages.push(Message::tool(
                    truncate_text(&serde_json::to_string(&result).unwrap_or_default(), 12_000),
                    &call.id,
                    &call.name,
                ));
            }
        }
    }

    async fn run_subagent(
        &self,
        chat_id: Uuid,
        name: &str,
        args: &serde_json::Value,
        events: Option<mpsc::UnboundedSender<AgentEvent>>,
        cancellation: CancellationToken,
    ) -> Result<String> {
        let sa = self.subagents.get(name)
            .ok_or_else(|| CovenError::Config(format!("unknown subagent: {name}")))?;
        let task = args["task"].as_str().unwrap_or("").to_string();

        let mut messages = vec![Message::system(sa.system_prompt.clone())];
        messages.push(Message::user(task));
        let specs: Vec<ToolSpec> = sa.tools.iter().map(|t| t.spec()).collect();

        if !sa.model.capabilities().native_tool_calls && !specs.is_empty() {
            let block = tools_as_prompt_block(&specs);
            messages[0].content.push_str(&block);
        }

        let mut step = 0;
        loop {
            if cancellation.is_cancelled() { return Err(CovenError::Cancelled); }
            step += 1;
            if step > self.max_steps { return Ok("⚠️ Субагент: лимит шагов".into()); }

            let req = CompletionRequest {
                model: sa.model.provider().into(),
                messages: compact_messages(&messages, self.context_chars),
                tools: specs.clone(),
                temperature: self.temperature,
                max_tokens: Some(sa.model.capabilities().max_output_tokens.max(2048)),
                stream: false,
            };
            let resp = sa.model.complete(req).await?;

            if let Some(tx) = &events {
                let _ = tx.send(AgentEvent::Thinking {
                    agent: name.into(),
                    content: resp.content.clone(),
                });
            }

            if resp.tool_calls.is_empty() {
                return Ok(resp.content);
            }

            messages.push(Message::assistant(resp.content.clone(), Some(resp.tool_calls.clone())));

            for call in &resp.tool_calls {
                if let Some(tx) = &events {
                    let _ = tx.send(AgentEvent::ToolCall {
                        agent: name.into(),
                        name: call.name.clone(),
                        args: call.arguments.clone(),
                    });
                }
                let tool = sa.tools.iter().find(|t| t.spec().name == call.name).cloned();
                let result = match tool {
                    Some(t) => {
                        let ctx = ToolContext {
                            chat_id,
                            agent_id: None,
                            workspace_dir: self.workspace.clone(),
                            permission_checker: self.permission_checker.clone(),
                            cancellation: cancellation.clone(),
                            events: events.clone(),
                        };
                        t.execute(call.arguments.clone(), &ctx).await
                            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
                    }
                    None => serde_json::json!({"error": format!("unknown tool: {}", call.name)}),
                };
                if let Some(tx) = &events {
                    let _ = tx.send(AgentEvent::ToolResult {
                        agent: name.into(),
                        name: call.name.clone(),
                        result: result.clone(),
                    });
                }
                messages.push(Message::tool(
                    truncate_text(&serde_json::to_string(&result).unwrap_or_default(), 12_000),
                    &call.id,
                    &call.name,
                ));
            }
        }
    }

    fn build_system_prompt(&self) -> String {
        let mut s = self.root_system.clone();
        if !self.subagents.is_empty() {
            s.push_str("\n\n## Субагенты, которых ты можешь вызывать\n");
            s.push_str(
                "Для каждого есть инструмент `delegate_to_<имя>` с параметром `task`. \
                 Для сложных задач не делай всё сам: сначала вызови подходящего субагента \
                 (coder — реализация, reviewer — проверка кода, tester — тесты и запуск, \
                 researcher — изучение проекта), получи результат и только потом собирай финальный ответ.\n",
            );
            for (name, sa) in &self.subagents {
                s.push_str(&format!(
                    "- **{name}** (инструмент `{}`): {}\n",
                    delegate_tool_name(name),
                    first_line(&sa.system_prompt)
                ));
            }
        }
        s
    }
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").trim().to_string()
}

/// OpenAI-совместимые API разрешают в именах функций только ASCII
/// `[a-zA-Z0-9_-]`. Русские имена субагентов приводим к безопасному виду.
fn delegate_tool_name(name: &str) -> String {
    let mut out = String::from("delegate_to_");
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

fn delegation_spec(name: &str, description: &str) -> ToolSpec {
    ToolSpec {
        name: delegate_tool_name(name),
        description: format!(
            "Делегировать задачу субагенту «{name}». {} \
             Используй для сложных подзадач: субагент выполнит их в своём контексте и вернёт готовый результат.",
            first_line(description)
        ),
        parameters: serde_json::json!({
            "type":"object",
            "properties":{"task":{"type":"string","description":"Что сделать"}},
            "required":["task"]
        }),
    }
}

/// Ограничивает размер одного сообщения. Гигантские результаты инструментов
/// (листинг node_modules, полный лог сборки) вытесняют из контекста саму задачу.
fn truncate_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    format!("{cut}\n… (обрезано, всего {} символов)", text.chars().count())
}

/// Оставляет системный промпт, последние сообщения и целые «ходы» диалога.
/// Обрезаем по границе user-сообщения, чтобы не оставить tool-ответ без
/// соответствующего assistant/tool_calls — иначе OpenAI-совместимые серверы
/// отвечают ошибкой 400.
fn compact_messages(messages: &[Message], max_chars: usize) -> Vec<Message> {
    let total: usize = messages.iter().map(|m| m.content.chars().count()).sum();
    if total <= max_chars || messages.is_empty() {
        return messages.to_vec();
    }

    let system = messages[0].clone();
    let rest = &messages[1..];

    // Идём с конца и набираем сообщения, пока влезаем в бюджет.
    let mut keep_from = rest.len();
    let mut used = system.content.chars().count();
    for i in (0..rest.len()).rev() {
        let len = rest[i].content.chars().count();
        if used + len > max_chars && keep_from < rest.len() {
            break;
        }
        used += len;
        keep_from = i;
    }

    // Начало должно быть user-сообщением (или первым сообщением после system).
    while keep_from < rest.len() && rest[keep_from].role != Role::User {
        keep_from += 1;
    }
    if keep_from >= rest.len() {
        // Совсем не осталось user-сообщений — берём последние 8 сообщений как есть.
        keep_from = rest.len().saturating_sub(8);
    }

    let mut out = Vec::with_capacity(rest.len() - keep_from + 1);
    out.push(system);
    for m in &rest[keep_from..] {
        let mut m = m.clone();
        m.content = truncate_text(&m.content, 16_000);
        out.push(m);
    }
    out
}

fn tools_as_prompt_block(tools: &[ToolSpec]) -> String {
    let mut out = String::from(
        "\n\n## Доступные инструменты\n\
         Чтобы вызвать инструмент, верни ТОЛЬКО JSON-блок:\n\
         ```json\n{\"tool\": \"имя\", \"arguments\": { ... }}\n```\n\
         После результата — продолжай.\n\n",
    );
    for t in tools {
        out.push_str(&format!("### {}\n{}\nПараметры: {}\n\n",
            t.name, t.description, t.parameters));
    }
    out
}