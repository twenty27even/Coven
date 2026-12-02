use crate::state::AppState;
use coven_graph::{AgentNode, Graph};
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

#[tauri::command]
pub async fn get_graph(
    state: State<'_, Arc<AppState>>,
    graph_id: Option<String>,
) -> Result<String, String> {
    if let Some(id) = graph_id {
        let gid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
        let graphs = state.graphs.read().await;
        if let Some(g) = graphs.get(&gid) {
            return g.to_json().map_err(|e| e.to_string());
        }
    }
    // Граф не указан — переиспользуем уже существующий, иначе каждый новый чат
    // создавал бы ещё один «дефолтный» граф (они копились в базе).
    {
        let graphs = state.graphs.read().await;
        if let Some(g) = graphs.values().next() {
            return g.to_json().map_err(|e| e.to_string());
        }
    }
    // Совсем нет графов — создать дефолтный и сохранить
    let g = Graph::default_with_orchestrator();
    let json = g.to_json().map_err(|e| e.to_string())?;
    crate::db::upsert_graph(&state.db, g.id, &g.name, &json)
        .await
        .map_err(|e| e.to_string())?;
    state.graphs.write().await.insert(g.id, g);
    Ok(json)
}

#[tauri::command]
pub async fn save_graph(
    state: State<'_, Arc<AppState>>,
    graph_json: String,
) -> Result<(), String> {
    let g: Graph = serde_json::from_str(&graph_json).map_err(|e| e.to_string())?;
    let data = g.to_json().map_err(|e| e.to_string())?;
    crate::db::upsert_graph(&state.db, g.id, &g.name, &data)
        .await
        .map_err(|e| e.to_string())?;
    state.graphs.write().await.insert(g.id, g);
    Ok(())
}

#[tauri::command]
pub async fn add_agent(
    state: State<'_, Arc<AppState>>,
    graph_id: String,
    agent_json: String,
) -> Result<String, String> {
    let gid = Uuid::parse_str(&graph_id).map_err(|e| e.to_string())?;
    let node: AgentNode = serde_json::from_str(&agent_json).map_err(|e| e.to_string())?;
    let mut graphs = state.graphs.write().await;
    let g = graphs.get_mut(&gid).ok_or_else(|| "graph not found".to_string())?;
    let connect = node.used_by_orchestrator;
    g.add_agent(node, connect);
    let json = g.to_json().map_err(|e| e.to_string())?;
    let name = g.name.clone();
    drop(graphs);
    crate::db::upsert_graph(&state.db, gid, &name, &json)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json)
}

#[tauri::command]
pub async fn update_agent(
    state: State<'_, Arc<AppState>>,
    graph_id: String,
    agent_json: String,
) -> Result<String, String> {
    let gid = Uuid::parse_str(&graph_id).map_err(|e| e.to_string())?;
    let node: AgentNode = serde_json::from_str(&agent_json).map_err(|e| e.to_string())?;
    let mut graphs = state.graphs.write().await;
    let g = graphs.get_mut(&gid).ok_or_else(|| "graph not found".to_string())?;
    g.update_agent(node);
    let json = g.to_json().map_err(|e| e.to_string())?;
    let name = g.name.clone();
    drop(graphs);
    crate::db::upsert_graph(&state.db, gid, &name, &json)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json)
}

#[tauri::command]
pub async fn remove_agent(
    state: State<'_, Arc<AppState>>,
    graph_id: String,
    agent_id: String,
) -> Result<String, String> {
    let gid = Uuid::parse_str(&graph_id).map_err(|e| e.to_string())?;
    let aid = Uuid::parse_str(&agent_id).map_err(|e| e.to_string())?;
    let mut graphs = state.graphs.write().await;
    let g = graphs.get_mut(&gid).ok_or_else(|| "graph not found".to_string())?;
    g.remove_agent(aid);
    let json = g.to_json().map_err(|e| e.to_string())?;
    let name = g.name.clone();
    drop(graphs);
    crate::db::upsert_graph(&state.db, gid, &name, &json)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json)
}