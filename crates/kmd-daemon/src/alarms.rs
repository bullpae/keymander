//! 타이머·뽀모도로·리마인더를 울린다 (docs/23 N3·N4).
//!
//! 런처는 금방 닫히므로 시간은 항상 떠 있는 데몬이 잰다. 끝나는 시각은 파일(`kmd_core::notes::timers`)에
//! 있으므로 데몬을 다시 시작해도, 노트북이 잠들었다 깨도 늦게라도 울린다.
//! 알림은 `kmd-desktop --alert` 창이다 — OS 알림은 방해 금지 모드에 막힌다.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use chrono::Local;
use kmd_core::notes::timers::{plan_fired, DueWatch, Kind, Timer, ALERT_REMINDER};
use kmd_core::notes::{due_reminders, LoadCache, NoteStore};

use crate::server::{load_config, lower_indexer_thread_priority};

/// 타이머 파일 감시가 안 될 때(폴더 없음·감시 실패)만 쓰는 확인 간격 — 예전엔 늘 매초 확인했다
const FALLBACK_TICK: Duration = Duration::from_secs(1);
const REMINDER_SCAN: Duration = Duration::from_secs(30);
/// 리마인더가 한꺼번에 이보다 많으면 창 하나로 묶는다
const MAX_REMINDER_WINDOWS: usize = 3;

pub(crate) fn spawn(shutdown: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        lower_indexer_thread_priority();
        let mut store = store();
        let (tx, rx) = mpsc::channel::<Wake>();
        let mut watcher = watch_timers(&store, tx.clone());
        // 폴더·시간 설정이 바뀌면 깨운다 — 예전엔 30초마다 설정 파일 시각을 봤다
        let config_tx = std::sync::Mutex::new(tx.clone());
        crate::config_watch::on_change(move || {
            let _ = config_tx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send(Wake::Config);
        });
        let mut due = DueWatch::default();
        let mut notes = LoadCache::default();
        let mut last_scan = Instant::now() - REMINDER_SCAN;
        loop {
            // 다음 타이머 끝·리마인더 확인 중 이른 쪽까지 잔다. 런처가 타이머를 걸면(timers.json 변경)
            // 감시가 바로 깨운다 — 예전엔 이걸 알려고 매초 깨어나 파일 시각을 봤다
            let now_ms = Local::now().timestamp_millis();
            let mut wait = REMINDER_SCAN.saturating_sub(last_scan.elapsed());
            match due.next_due_ms() {
                Some(next) => {
                    wait = wait.min(Duration::from_millis(
                        next.saturating_sub(now_ms).max(0) as u64
                    ))
                }
                // 파일을 아직 읽지 않았다(시작·방금 울림) — 바로 읽는다
                None if !due.is_loaded() => wait = Duration::ZERO,
                None => {}
            }
            if watcher.is_none() {
                wait = wait.min(FALLBACK_TICK);
            }
            let mut config_changed = false;
            // 한 번 저장에 이벤트가 여럿 온다 — 몰린 것은 한 번에 처리
            let mut next = rx.recv_timeout(wait).ok();
            while let Some(wake) = next {
                config_changed |= wake == Wake::Config;
                next = rx.try_recv().ok();
            }
            if shutdown.load(Ordering::Relaxed) {
                return;
            }
            if config_changed {
                store = self::store();
                watcher = watch_timers(&store, tx.clone());
                due.reset();
            }
            let now = Local::now();
            // 하는 일은 timers.json stat 한 번이다 — 바뀌었을 때만 읽는다
            match due.take_due(&store.timers(), now.timestamp_millis()) {
                Ok(due) => {
                    for timer in due {
                        fire(&store, &timer);
                    }
                }
                Err(e) => tracing::warn!("타이머 확인 실패: {e}"),
            }
            if last_scan.elapsed() >= REMINDER_SCAN {
                last_scan = Instant::now();
                // 수정 시각이 거친 파일 시스템·놓친 감시 이벤트도 30초 안에는 본다
                due.reset();
                scan_reminders(&store, &mut notes);
            }
        }
    });
}

/// timers.json 이 든 폴더를 감시해, 그 파일이 바뀌면 깨운다. 감시를 못 걸면 `None` — 매초 확인으로 돌아간다
/// 타이머 스레드를 깨우는 이유
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wake {
    Timers,
    Config,
}

fn watch_timers(store: &NoteStore, tx: mpsc::Sender<Wake>) -> Option<notify::RecommendedWatcher> {
    use notify::{RecursiveMode, Watcher};
    let timers = store.timers();
    let file = timers.path().to_path_buf();
    let dir = file.parent()?.to_path_buf();
    let name = file.file_name()?.to_os_string();
    // 캐시 폴더의 timers.json 은 우리 폴더라 없으면 만든다(감시하려면 있어야 한다).
    // 메모 폴더 안 `.timers.json` 이면 사용자 폴더라 만들지 않는다 — 없으면 매초 확인으로
    if name == "timers.json" {
        let _ = std::fs::create_dir_all(&dir);
    }
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else {
            // 감시 오류(대기열 넘침 등) — 확인해서 손해 볼 것 없다
            let _ = tx.send(Wake::Timers);
            return;
        };
        // 원자적 쓰기(임시 파일 → 이름 바꾸기)도 대상 이름으로 이벤트가 온다
        if event
            .paths
            .iter()
            .any(|p| p.file_name() == Some(name.as_os_str()))
        {
            let _ = tx.send(Wake::Timers);
        }
    })
    .ok()?;
    match watcher.watch(&dir, RecursiveMode::NonRecursive) {
        Ok(()) => Some(watcher),
        Err(e) => {
            tracing::info!("타이머 파일 감시 실패 — 매초 확인: {e}");
            None
        }
    }
}

fn store() -> NoteStore {
    NoteStore::from_config(&load_config().notes)
}

fn fire(store: &NoteStore, timer: &Timer) {
    let now = Local::now();
    let now_ms = now.timestamp_millis();
    let fired = plan_fired(timer, now_ms, store.break_secs());
    // 라벨은 사용자가 적은 글이라 로그에 남기지 않는다
    tracing::info!("타이머 끝 ({})", timer.kind.alert());
    show_alert(&fired.title, &fired.body, timer.kind.alert());
    let timers = store.timers();
    if fired.count_focus {
        if let Err(e) = timers.count_focus(&now.format("%Y-%m-%d").to_string()) {
            tracing::warn!("집중 횟수 저장 실패: {e}");
        }
        if let Some(id) = &timer.note {
            if let Err(e) = store.add_pomodoro(id) {
                tracing::warn!("할 일에 뽀모도로 기록 실패: {e}");
            }
        }
    }
    if let Some(secs) = fired.start_break {
        if let Err(e) = timers.add(Kind::Break, "", secs, None, now_ms) {
            tracing::warn!("휴식 타이머 실패: {e}");
        }
    }
}

fn scan_reminders(store: &NoteStore, cache: &mut LoadCache) {
    // 메모 폴더가 없으면(드라이브 빠짐) 조용히 넘어간다 — 다시 연결되면 울린다.
    // 30초마다 메모 전체가 든 캐시 파일을 파싱하지 않도록 지난 결과를 메모리에 둔다
    let Ok(notes) = store.load_cached(cache) else {
        return;
    };
    let now = Local::now();
    let due = due_reminders(&notes, now.naive_local());
    let keys: Vec<String> = due.iter().map(|(k, _)| k.clone()).collect();
    let claimed = match store
        .timers()
        .claim_reminders(&keys, now.timestamp_millis())
    {
        Ok(claimed) => claimed,
        Err(e) => {
            tracing::warn!("리마인더 기록 실패: {e}");
            return;
        }
    };
    let titles: Vec<&str> = due
        .iter()
        .filter(|(k, _)| claimed.contains(k))
        .map(|(_, title)| title.as_str())
        .collect();
    if titles.len() > MAX_REMINDER_WINDOWS {
        show_alert(
            &format!("할 일 {}개", titles.len()),
            &titles.join(" · "),
            ALERT_REMINDER,
        );
    } else {
        for title in titles {
            show_alert(title, "할 일 시간이 됐습니다", ALERT_REMINDER);
        }
    }
}

fn show_alert(title: &str, body: &str, kind: &str) {
    use kmd_core::process::HideConsole;
    let exe = crate::keybind::resolve_launch_cmd("kmd-desktop");
    match std::process::Command::new(&exe)
        .arg(kmd_core::notes::ALERT_ARG)
        .arg(title)
        .arg(body)
        .arg(kind)
        .hide_console()
        .spawn()
    {
        Ok(child) => kmd_core::process::reap(child),
        Err(e) => tracing::error!("알림 창 실행 실패: {exe} — {e}"),
    }
}
