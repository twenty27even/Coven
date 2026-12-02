//! Проверка проектов: рабочая папка, привязка чатов, обновление и удаление.

use coven_app_lib::db;
use uuid::Uuid;

#[tokio::test]
async fn project_lifecycle_and_chat_binding() {
    let dir = std::env::temp_dir().join(format!("coven-db-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("test.db");

    let pool = db::open(&db_path).await.expect("open db");

    // проекта ещё нет
    assert!(db::list_projects(&pool).await.unwrap().is_empty());

    let project_id = db::insert_project(
        &pool,
        "Тестовый проект",
        dir.to_str().unwrap(),
        None,
        "ask",
        true,
        true,
        Some("npm run dev"),
        Some("npm run build"),
        "TypeScript strict",
    )
    .await
    .expect("insert project");

    let projects = db::list_projects(&pool).await.unwrap();
    assert_eq!(projects.len(), 1);
    let p = &projects[0];
    assert_eq!(p.name, "Тестовый проект");
    assert!(p.git_enabled);
    assert!(p.auto_check);
    assert_eq!(p.run_command.as_deref(), Some("npm run dev"));
    assert_eq!(p.check_command.as_deref(), Some("npm run build"));
    assert_eq!(p.instructions, "TypeScript strict");

    // чат привязывается к проекту
    let graph_id = Uuid::new_v4();
    let chat_id = db::create_chat(&pool, "Чат проекта", graph_id, "ru", Some(project_id))
        .await
        .expect("create chat");
    assert_eq!(
        db::chat_project(&pool, chat_id).await.unwrap(),
        Some(project_id)
    );

    let chats = db::list_chats(&pool).await.unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].project_id, Some(project_id));

    // у чата без проекта привязки нет
    let loose = db::create_chat(&pool, "Быстрый чат", graph_id, "ru", None)
        .await
        .unwrap();
    assert_eq!(db::chat_project(&pool, loose).await.unwrap(), None);

    // обновление настроек
    db::update_project(
        &pool,
        project_id,
        "Переименован",
        dir.to_str().unwrap(),
        None,
        "auto",
        false,
        false,
        None,
        None,
        "",
    )
    .await
    .expect("update");
    let p = db::get_project(&pool, project_id).await.unwrap().unwrap();
    assert_eq!(p.name, "Переименован");
    assert_eq!(p.permission_mode, "auto");
    assert!(!p.git_enabled);
    assert!(!p.auto_check);

    // удаление проекта не удаляет чаты, а отвязывает их
    db::delete_project(&pool, project_id).await.expect("delete");
    assert!(db::list_projects(&pool).await.unwrap().is_empty());
    assert_eq!(db::chat_project(&pool, chat_id).await.unwrap(), None);
    assert_eq!(db::list_chats(&pool).await.unwrap().len(), 2);

    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}
