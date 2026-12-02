//! Проверки инструментов запуска программ и git на реальной системе.

use uuid::Uuid;

#[tokio::test]
async fn process_start_logs_and_stop() {
    let dir = std::env::temp_dir().join(format!("coven-proc-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    let started = coven_tools::proc_tools::start_process(
        Uuid::new_v4(),
        &dir,
        "Write-Output 'server ready'; Write-Output 'error: boom'",
    )
    .await
    .expect("start_process");
    let id = started["id"].as_str().expect("id").to_string();
    assert!(started["log_file"].as_str().unwrap().ends_with(".log"));

    // даём процессу дописать вывод
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;

    let logs = coven_tools::proc_tools::read_logs(&id, 100).await.expect("logs");
    let text = logs["log"].as_str().unwrap_or("");
    assert!(text.contains("server ready"), "лог не содержит вывода: {text}");
    assert!(logs["status"].is_object());
    assert!(
        coven_tools::proc_tools::has_error_markers(text),
        "эвристика не увидела ошибку в логе: {text}"
    );

    let stopped = coven_tools::proc_tools::stop_process(&id).await.expect("stop");
    assert_eq!(stopped["ok"], true);

    let missing = coven_tools::proc_tools::read_logs(&id, 10).await;
    // после остановки запись удалена — читать нечего
    assert!(missing.is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn clean_log_has_no_error_markers() {
    assert!(!coven_tools::proc_tools::has_error_markers("vite ready in 300 ms\nlistening on 5173"));
    assert!(coven_tools::proc_tools::has_error_markers("Error: cannot find module 'x'"));
}

#[test]
fn git_presence_is_detected() {
    let available = coven_tools::git_tools::git_available();
    println!("git available: {available}");
    // на машине разработчика git обычно есть; тест не падает, если его нет
}
