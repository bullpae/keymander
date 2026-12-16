//! config.toml 변경 알림 — 데몬 스레드들이 각자 주기적으로 설정을 다시 읽던 것을 하나로 모은다.
//!
//! 예전엔 파일 감시(60초)·타이머(30초)·인덱스 리프레셔(1분)가 따로 설정 파일을 확인하느라 깨어났다.
//! 이제 설정 폴더를 OS 파일 감시로 지켜보다가 config.toml 이 바뀌면 등록된 콜백을 부른다.
//! 감시를 걸 수 없으면(폴더 없음·감시 실패) 60초마다 파일 시각·크기를 확인해 같은 콜백을 부른다.
//!
//! 콜백은 감시 스레드에서 불리므로 가볍게 — 채널에 신호만 보내고 실제 다시 읽기는 받는 스레드가 한다.
//! 한 번 저장에 이벤트가 여럿 올 수 있어 콜백이 연달아 불릴 수 있다. 같은 폴더의 daemon.log 쓰기는
//! 이름으로 걸러 콜백을 부르지 않는다 (그래서 콜백 안에서 로그를 남겨도 되돌이 알림이 생기지 않는다).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use kmd_core::Config;

type Callback = Box<dyn Fn() + Send + Sync>;

static CALLBACKS: Mutex<Vec<Callback>> = Mutex::new(Vec::new());
/// 감시자를 살려 둔다 — 떨어뜨리면 감시가 풀린다
static WATCHER: OnceLock<Mutex<Option<notify::RecommendedWatcher>>> = OnceLock::new();

/// 감시를 못 걸었을 때의 확인 간격
const FALLBACK_POLL: Duration = Duration::from_secs(60);

/// config.toml 이 바뀌면 `f` 를 부른다. [`start`] 전후 언제 등록해도 된다
pub(crate) fn on_change(f: impl Fn() + Send + Sync + 'static) {
    CALLBACKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Box::new(f));
}

/// config.toml 이 바뀌면 신호가 오는 채널. 받는 쪽은 신호를 모아 한 번만 다시 읽으면 된다
pub(crate) fn subscribe() -> std::sync::mpsc::Receiver<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = Mutex::new(tx);
    on_change(move || {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(());
    });
    rx
}

fn notify_all() {
    for f in CALLBACKS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        f();
    }
}

fn config_path() -> PathBuf {
    Config::default_config_dir().join(kmd_core::CONFIG_FILENAME)
}

fn stamp(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// 감시를 시작한다 — 데몬 시작 때 한 번
pub(crate) fn start() {
    use notify::{RecursiveMode, Watcher};
    let path = config_path();
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let dir = dir.to_path_buf();
    let name = name.to_os_string();
    let watched = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let relevant = match res {
            // 원자적 저장(임시 파일 → 이름 바꾸기)도 대상 이름으로 이벤트가 온다
            Ok(event) => {
                !matches!(event.kind, notify::EventKind::Access(_))
                    && event
                        .paths
                        .iter()
                        .any(|p| p.file_name() == Some(name.as_os_str()))
            }
            // 감시 오류(대기열 넘침 등) — 다시 읽어서 손해 볼 것 없다
            Err(_) => true,
        };
        if relevant {
            notify_all();
        }
    })
    .and_then(|mut w| w.watch(&dir, RecursiveMode::NonRecursive).map(|()| w));
    match watched {
        Ok(w) => {
            *WATCHER
                .get_or_init(|| Mutex::new(None))
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(w);
            tracing::info!("설정 파일 감시: {}", path.display());
        }
        Err(e) => {
            tracing::info!(
                "설정 파일 감시 실패 — {}초마다 확인: {e}",
                FALLBACK_POLL.as_secs()
            );
            std::thread::spawn(move || {
                let mut seen = stamp(&path);
                loop {
                    std::thread::sleep(FALLBACK_POLL);
                    let now = stamp(&path);
                    if now != seen {
                        seen = now;
                        notify_all();
                    }
                }
            });
        }
    }
}
