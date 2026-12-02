import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";

// ---------- Types ----------
export interface ChatSummary {
  id: string;
  title: string;
  graph_id: string;
  project_id: string | null;
  mode: string;
  language: string;
}

export interface ProjectInfo {
  id: string;
  name: string;
  workspace_path: string;
  model_id: string | null;
  permission_mode: string;
  git_enabled: boolean;
  auto_check: boolean;
  run_command: string | null;
  check_command: string | null;
  instructions: string;
  git_available: boolean;
  chats_count: number;
}

export interface ProjectInput {
  name: string;
  workspace_path: string;
  model_id?: string | null;
  permission_mode?: string;
  git_enabled?: boolean;
  auto_check?: boolean;
  run_command?: string | null;
  check_command?: string | null;
  instructions?: string;
}

export interface CustomToolInfo {
  id: string;
  name: string;
  description: string;
  parameters_json: string;
  command: string;
  enabled: boolean;
}

export interface CustomToolInput {
  name: string;
  description: string;
  parameters_json?: string | null;
  command: string;
}

export interface MessageSummary {
  id: string;
  role: string;
  agent_id: string | null;
  content: string;
  tool_calls_json: string | null;
  created_at: string;
}

export interface ModelInfo {
  id: string;
  name: string;
  provider: string;
  model_id: string;
  enabled: boolean;
}

export interface AddModelInput {
  name: string;
  provider: string;
  base_url?: string;
  api_key?: string;
  model_id: string;
  capabilities_json?: string;
  params_json?: string;
}

export interface LessonInfo {
  id: string;
  context: string;
  mistake: string;
  correct_action: string;
  hits: number;
}

export interface FactInfo {
  id: string;
  agent_id: string | null;
  kind: string;
  content: string;
  importance: number;
}

export interface AppSettings {
  language: string;
  permission_mode: string;
  emergency_hotkey: string;
  default_workspace: string;
  default_model_id?: string | null;
  auto_subagents?: boolean;
  auto_review?: boolean;
}

export interface SkillInfo {
  id: string;
  name: string;
  description: string;
  instructions: string;
  auto_apply: boolean;
}

export interface AgentEventPayload {
  kind: "thinking" | "tool_call" | "tool_result" | "final" | "error";
  agent: string;
  content?: string;
  name?: string;
  args?: unknown;
  result?: unknown;
  message?: string;
}

export interface PermissionPrompt {
  id: string;
  action: string;
  payload: unknown;
  danger: string;
}

// ---------- Commands ----------
export const api = {
  // chat
  createChat: (title: string, graphId: string, language: string, projectId?: string | null) =>
    invoke<string>("create_chat", { title, graphId, language, projectId: projectId ?? null }),
  listChats: () => invoke<ChatSummary[]>("list_chats"),
  loadMessages: (chatId: string) =>
    invoke<MessageSummary[]>("load_chat_messages", { chatId }),
  sendMessage: (chatId: string, text: string) =>
    invoke<{ final_text: string }>("send_message", { chatId, text }),
  stopCurrent: (chatId: string) =>
    invoke<boolean>("stop_current", { chatId }),
  deleteChat: (chatId: string) =>
    invoke<void>("delete_chat", { chatId }),

  // graph
  getGraph: (graphId?: string) =>
    invoke<string>("get_graph", { graphId: graphId ?? null }),
  saveGraph: (graphJson: string) =>
    invoke<void>("save_graph", { graphJson }),
  addAgent: (graphId: string, agentJson: string) =>
    invoke<string>("add_agent", { graphId, agentJson }),
  updateAgent: (graphId: string, agentJson: string) =>
    invoke<string>("update_agent", { graphId, agentJson }),
  removeAgent: (graphId: string, agentId: string) =>
    invoke<string>("remove_agent", { graphId, agentId }),

  // models
  listModels: () => invoke<ModelInfo[]>("list_models"),  addModel: (input: AddModelInput) =>
    invoke<string>("add_model", { input }),
  updateModel: (modelId: string, input: AddModelInput) =>
    invoke<void>("update_model", { modelId, input }),
  deleteModel: (modelId: string) =>
    invoke<void>("delete_model", { modelId }),
  testModel: (modelId: string) =>
    invoke<string>("test_model", { modelId }),
  fetchLocalModels: (provider: string, baseUrl: string) =>
    invoke<string[]>("fetch_local_models", { provider, baseUrl }),
  autoSetupLmStudio: () => invoke<string | null>("auto_setup_lmstudio"),

  // projects
  listProjects: () => invoke<ProjectInfo[]>("list_projects"),
  createProject: (input: ProjectInput) => invoke<string>("create_project", { input }),
  updateProject: (projectId: string, input: ProjectInput) =>
    invoke<void>("update_project", { projectId, input }),
  deleteProject: (projectId: string) => invoke<void>("delete_project", { projectId }),
  gitAvailable: () => invoke<boolean>("git_available"),

  // custom tools
  listCustomTools: () => invoke<CustomToolInfo[]>("list_custom_tools"),
  addCustomTool: (input: CustomToolInput) => invoke<string>("add_custom_tool", { input }),
  deleteCustomTool: (toolId: string) => invoke<void>("delete_custom_tool", { toolId }),
  setCustomToolEnabled: (toolId: string, enabled: boolean) =>
    invoke<void>("set_custom_tool_enabled", { toolId, enabled }),
  testCustomTool: (toolId: string, argsJson?: string) =>
    invoke<string>("test_custom_tool", { toolId, argsJson: argsJson ?? null }),

  // memory
  listLessons: () => invoke<LessonInfo[]>("list_lessons"),
  forgetLesson: (lessonId: string) =>
    invoke<void>("forget_lesson", { lessonId }),
  listFacts: () => invoke<FactInfo[]>("list_facts"),

  // settings
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) =>
    invoke<void>("save_settings", { settings }),

  // skills
  listSkills: () => invoke<SkillInfo[]>("list_skills"),
  addSkill: (name: string, description: string, instructions: string, autoApply = true) =>
    invoke<string>("add_skill", { name, description, instructions, autoApply }),
  setSkillAutoApply: (skillId: string, autoApply: boolean) =>
    invoke<void>("set_skill_auto_apply", { skillId, autoApply }),
  deleteSkill: (skillId: string) => invoke<void>("delete_skill", { skillId }),

  // permission
  respondPermission: (id: string, decision: "approved" | "denied") =>
    invoke<boolean>("respond", { id, decision }),
};

// ---------- Events ----------
export const onAgentEvent = (cb: (p: AgentEventPayload) => void): Promise<UnlistenFn> =>
  listen<AgentEventPayload>("coven://agent-event", (e) => cb(e.payload));

export const onPermissionRequest = (cb: (p: PermissionPrompt) => void): Promise<UnlistenFn> =>
  listen<PermissionPrompt>("coven://permission-request", (e) => cb(e.payload));