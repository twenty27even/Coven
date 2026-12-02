//! Граф агентов: узлы (агенты) + рёбра (кто кого может вызывать).
//! Сериализуется в JSON для React Flow на клиенте.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AgentRole {
    Orchestrator,
    Worker,
    Specialist,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentNode {
    pub id: Uuid,
    pub name: String,
    pub role: AgentRole,
    pub system_prompt: String,
    pub model_id: Option<Uuid>,
    pub tools: Vec<String>,
    pub skills: Vec<Uuid>,
    pub can_spawn_subagents: bool,
    pub used_by_orchestrator: bool,
    pub pos_x: f32,
    pub pos_y: f32,
    pub color: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub from: Uuid,
    pub to: Uuid,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Graph {
    pub id: Uuid,
    pub name: String,
    pub nodes: Vec<AgentNode>,
    pub edges: Vec<Edge>,
    pub version: u32,
}

impl Graph {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            nodes: Vec::new(),
            edges: Vec::new(),
            version: 1,
        }
    }

    pub fn default_with_orchestrator() -> Self {
        let mut g = Self::new("Новый граф");
        let orch = AgentNode {
            id: Uuid::new_v4(),
            name: "orchestrator".into(),
            role: AgentRole::Orchestrator,
            system_prompt: "Ты — главный оркестратор. Разбивай задачу на шаги, \
                            используй инструменты и субагентов. Отвечай кратко и по делу."
                .into(),
            model_id: None,
            tools: Vec::new(),
            skills: Vec::new(),
            can_spawn_subagents: true,
            used_by_orchestrator: false,
            pos_x: 0.0,
            pos_y: 0.0,
            color: Some("#7c3aed".into()),
            icon: Some("crown".into()),
        };
        g.nodes.push(orch);
        g
    }

    pub fn orchestrator(&self) -> Option<&AgentNode> {
        self.nodes.iter().find(|n| n.role == AgentRole::Orchestrator)
    }

    pub fn agent(&self, id: Uuid) -> Option<&AgentNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn agent_by_name(&self, name: &str) -> Option<&AgentNode> {
        self.nodes.iter().find(|n| n.name == name)
    }

    pub fn delegatable(&self) -> Vec<&AgentNode> {
        self.nodes
            .iter()
            .filter(|n| n.used_by_orchestrator && n.role != AgentRole::Orchestrator)
            .collect()
    }

    pub fn add_agent(&mut self, agent: AgentNode, connect_to_orchestrator: bool) {
        let orch_id = self.orchestrator().map(|o| o.id);
        let agent_id = agent.id;
        self.nodes.push(agent);
        if connect_to_orchestrator {
            if let Some(oid) = orch_id {
                self.edges.push(Edge { from: oid, to: agent_id, label: None });
            }
        }
        self.version += 1;
    }

    pub fn remove_agent(&mut self, id: Uuid) {
        self.nodes.retain(|n| n.id != id);
        self.edges.retain(|e| e.from != id && e.to != id);
        self.version += 1;
    }

    pub fn update_agent(&mut self, updated: AgentNode) {
        if let Some(pos) = self.nodes.iter().position(|n| n.id == updated.id) {
            self.nodes[pos] = updated;
            self.version += 1;
        }
    }

    pub fn find_by_delegation_name(&self, tool_name: &str) -> Option<&AgentNode> {
        let sub = tool_name.strip_prefix("delegate_to_")?;
        self.delegatable().into_iter().find(|n| n.name == sub)
    }

    pub fn to_json(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(s: &str) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(s)?)
    }

    pub fn by_name(&self) -> HashMap<String, &AgentNode> {
        self.nodes.iter().map(|n| (n.name.clone(), n)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_graph_has_orchestrator() {
        let g = Graph::default_with_orchestrator();
        assert_eq!(g.nodes.len(), 1);
        assert!(g.orchestrator().is_some());
        assert_eq!(g.delegatable().len(), 0);
    }

    #[test]
    fn add_and_remove_subagent() {
        let mut g = Graph::default_with_orchestrator();
        let sub = AgentNode {
            id: Uuid::new_v4(),
            name: "coder".into(),
            role: AgentRole::Worker,
            system_prompt: "Ты пишешь код".into(),
            model_id: None,
            tools: vec!["file_read".into(), "file_write".into()],
            skills: vec![],
            can_spawn_subagents: false,
            used_by_orchestrator: true,
            pos_x: 200.0,
            pos_y: 100.0,
            color: None,
            icon: None,
        };
        let sub_id = sub.id;
        g.add_agent(sub, true);
        assert_eq!(g.nodes.len(), 2);
        assert_eq!(g.delegatable().len(), 1);
        assert_eq!(g.edges.len(), 1);

        assert!(g.find_by_delegation_name("delegate_to_coder").is_some());
        assert!(g.find_by_delegation_name("delegate_to_unknown").is_none());

        g.remove_agent(sub_id);
        assert_eq!(g.nodes.len(), 1);
        assert_eq!(g.edges.len(), 0);
    }

    #[test]
    fn json_roundtrip() {
        let mut g = Graph::default_with_orchestrator();
        g.name = "test".into();
        let s = g.to_json().unwrap();
        let g2 = Graph::from_json(&s).unwrap();
        assert_eq!(g2.name, "test");
        assert_eq!(g2.nodes.len(), 1);
    }
}