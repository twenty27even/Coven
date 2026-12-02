//! Память агента:
//! - короткая (в чате)
//! - долгосрочная (факты, предпочтения)
//! - lessons — «учится на ошибках»

use anyhow::Result;
use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use uuid::Uuid;

pub struct Memory {
    pool: SqlitePool,
}

#[derive(Debug, Clone)]
pub struct Lesson {
    pub id: String,
    pub context: String,
    pub mistake: String,
    pub correct_action: String,
    pub hits: i64,
}

#[derive(Debug, Clone)]
pub struct Fact {
    pub id: String,
    pub agent_id: Option<String>,
    pub kind: String,
    pub content: String,
    pub embedding: Vec<f32>,
    pub importance: f64,
}

impl Memory {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(opts)
            .await?;
        let me = Self { pool };
        me.migrate().await?;
        Ok(me)
    }

    pub async fn open_in_memory() -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        let me = Self { pool };
        me.migrate().await?;
        Ok(me)
    }

    async fn migrate(&self) -> Result<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS lessons (
                id TEXT PRIMARY KEY,
                context TEXT NOT NULL,
                mistake TEXT NOT NULL,
                correct_action TEXT NOT NULL,
                hits INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS facts (
                id TEXT PRIMARY KEY,
                agent_id TEXT,
                kind TEXT NOT NULL,
                content TEXT NOT NULL,
                embedding BLOB,
                importance REAL NOT NULL DEFAULT 1.0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_facts_agent ON facts(agent_id);
            CREATE INDEX IF NOT EXISTS idx_facts_kind ON facts(kind);
            "#,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ---------- Lessons ----------

    pub async fn remember_error(
        &self,
        context: &str,
        mistake: &str,
        correct_action: &str,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO lessons (id, context, mistake, correct_action, hits, created_at) \
             VALUES (?, ?, ?, ?, 0, ?)",
        )
        .bind(&id)
        .bind(context)
        .bind(mistake)
        .bind(correct_action)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    pub async fn all_lessons(&self) -> Result<Vec<Lesson>> {
        let rows = sqlx::query(
            "SELECT id, context, mistake, correct_action, hits FROM lessons \
             ORDER BY hits DESC, created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Lesson {
                id: r.get("id"),
                context: r.get("context"),
                mistake: r.get("mistake"),
                correct_action: r.get("correct_action"),
                hits: r.get("hits"),
            })
            .collect())
    }

    pub async fn relevant_lessons(&self, query: &str, limit: i64) -> Result<Vec<Lesson>> {
        let q = format!("%{}%", query.to_lowercase());
        let rows = sqlx::query(
            "SELECT id, context, mistake, correct_action, hits FROM lessons \
             WHERE lower(context) LIKE ?1 OR lower(mistake) LIKE ?1 \
             ORDER BY hits DESC LIMIT ?2",
        )
        .bind(&q)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Lesson {
                id: r.get("id"),
                context: r.get("context"),
                mistake: r.get("mistake"),
                correct_action: r.get("correct_action"),
                hits: r.get("hits"),
            })
            .collect())
    }

    pub async fn bump_lesson_hit(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE lessons SET hits = hits + 1 WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn forget_lesson(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM lessons WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---------- Facts ----------

    pub async fn store_fact(
        &self,
        agent_id: Option<&str>,
        kind: &str,
        content: &str,
        embedding: Vec<f32>,
        importance: f64,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let emb_bytes: Vec<u8> = embedding.iter().flat_map(|f| f.to_le_bytes()).collect();
        sqlx::query(
            "INSERT INTO facts (id, agent_id, kind, content, embedding, importance, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(agent_id)
        .bind(kind)
        .bind(content)
        .bind(&emb_bytes)
        .bind(importance)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    pub async fn facts_for_agent(&self, agent_id: Option<&str>, limit: i64) -> Result<Vec<Fact>> {
        let rows = if let Some(aid) = agent_id {
            sqlx::query(
                "SELECT id, agent_id, kind, content, embedding, importance FROM facts \
                 WHERE agent_id = ? ORDER BY importance DESC, created_at DESC LIMIT ?",
            )
            .bind(aid)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                "SELECT id, agent_id, kind, content, embedding, importance FROM facts \
                 ORDER BY importance DESC, created_at DESC LIMIT ?",
            )
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
        };
        Ok(rows
            .into_iter()
            .map(|r| {
                let emb_blob: Option<Vec<u8>> = r.try_get("embedding").ok();
                let embedding = emb_blob
                    .map(|b| {
                        b.chunks_exact(4)
                            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                            .collect()
                    })
                    .unwrap_or_default();
                Fact {
                    id: r.get("id"),
                    agent_id: r.get("agent_id"),
                    kind: r.get("kind"),
                    content: r.get("content"),
                    embedding,
                    importance: r.get("importance"),
                }
            })
            .collect())
    }

    pub async fn recall(
        &self,
        agent_id: Option<&str>,
        query_embedding: &[f32],
        top_k: usize,
    ) -> Result<Vec<Fact>> {
        let all = self.facts_for_agent(agent_id, 1000).await?;
        if query_embedding.is_empty() {
            return Ok(all.into_iter().take(top_k).collect());
        }
        let mut scored: Vec<(f32, Fact)> = all
            .into_iter()
            .filter(|f| !f.embedding.is_empty() && f.embedding.len() == query_embedding.len())
            .map(|f| (cosine(&f.embedding, query_embedding), f))
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(scored.into_iter().take(top_k).map(|(_, f)| f).collect())
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na * nb) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lessons_roundtrip() {
        let m = Memory::open_in_memory().await.unwrap();
        let id = m.remember_error("file_read", "path not found", "check path first").await.unwrap();
        let all = m.all_lessons().await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, id);
        let rel = m.relevant_lessons("file", 10).await.unwrap();
        assert_eq!(rel.len(), 1);
        m.bump_lesson_hit(&id).await.unwrap();
        let all2 = m.all_lessons().await.unwrap();
        assert_eq!(all2[0].hits, 1);
        m.forget_lesson(&id).await.unwrap();
        assert_eq!(m.all_lessons().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn facts_roundtrip() {
        let m = Memory::open_in_memory().await.unwrap();
        m.store_fact(Some("a1"), "preference", "user likes dark theme", vec![1.0, 0.0, 0.0], 1.0).await.unwrap();
        m.store_fact(Some("a1"), "fact", "project is Rust", vec![0.9, 0.1, 0.0], 0.8).await.unwrap();
        let facts = m.facts_for_agent(Some("a1"), 10).await.unwrap();
        assert_eq!(facts.len(), 2);
        let recalled = m.recall(Some("a1"), &[1.0, 0.0, 0.0], 1).await.unwrap();
        assert_eq!(recalled.len(), 1);
        assert!(recalled[0].content.contains("dark theme"));
    }
}