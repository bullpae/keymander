//! 파일시스템 판정 규칙 중 **OS마다 다른 것**을 한 곳에 모은다.
//!
//! 예전에는 "숨김" 판정이 색인·본문 색인·폴더 검색·폴더 제안·TUI 드릴다운에
//! 각자 `name.starts_with('.')`로 흩어져 있었다. 그건 macOS·Linux의 규칙일 뿐이다.
//! Windows는 이름이 아니라 **숨김 속성**으로 숨긴다 — `desktop.ini`(거의 모든
//! 폴더에 있음), `Thumbs.db`, `NTUSER.DAT`, `AppData`가 검색 결과에 섞였다.

use std::path::Path;

/// Windows `FILE_ATTRIBUTE_HIDDEN`.
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;

/// 이름 규칙(모든 OS): `.`으로 시작하면 숨김.
pub fn is_hidden_name(name: &str) -> bool {
    name.len() > 1 && name.starts_with('.')
}

/// Windows 속성 규칙. 탐색기 기본값과 같은 기준 — 숨김 속성만 본다.
///
/// 시스템 속성(`0x4`)은 보지 않는다. 아이콘을 바꾼 사용자 폴더에 시스템 속성이
/// 붙는 경우가 있어, 그걸 숨김으로 보면 사용자 폴더가 통째로 빠진다. 보호된 OS
/// 파일(`desktop.ini` 등)은 숨김+시스템이라 숨김 속성만으로 걸러진다.
pub fn is_hidden_attr(attributes: u32) -> bool {
    attributes & FILE_ATTRIBUTE_HIDDEN != 0
}

/// 항목 메타데이터에 숨김 속성이 있는가 — Windows 전용, 다른 OS에선 항상 `false`.
///
/// 메타데이터는 클로저로 받아 Windows에서만 읽는다.
#[cfg(windows)]
fn has_hidden_attr<E>(metadata: impl FnOnce() -> Result<std::fs::Metadata, E>) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata().is_ok_and(|meta| is_hidden_attr(meta.file_attributes()))
}

#[cfg(not(windows))]
fn has_hidden_attr<E>(_metadata: impl FnOnce() -> Result<std::fs::Metadata, E>) -> bool {
    false
}

/// `std::fs::read_dir` 항목이 숨김인가.
///
/// Windows에서 `DirEntry::metadata()`는 디렉터리 열거가 이미 받아 둔 정보라
/// 추가 시스템 호출이 없다. 다른 OS에선 속성을 볼 일이 없으므로 부르지 않는다.
pub fn is_hidden_entry(entry: &std::fs::DirEntry) -> bool {
    is_hidden_name(&entry.file_name().to_string_lossy()) || has_hidden_attr(|| entry.metadata())
}

/// `walkdir` 항목이 숨김인가 — 규칙은 [`is_hidden_entry`]와 같다.
pub fn is_hidden_walk_entry(entry: &walkdir::DirEntry) -> bool {
    is_hidden_name(&entry.file_name().to_string_lossy()) || has_hidden_attr(|| entry.metadata())
}

/// 이 컴퓨터의 드라이브·외장 볼륨 루트 (홈은 포함하지 않는다).
///
/// - Windows: `C:\` ~ `Z:\` 중 존재하는 것. A·B는 플로피 자리라 조회가 멈출 수 있어 뺀다
/// - macOS: `/Volumes/*` — 단 부팅 디스크 별칭(`/Volumes/Macintosh HD -> /`)은 뺀다
/// - Linux: `/mnt/*`, `/media/*`
///
/// 예전엔 색인(`index/files.rs`)과 폴더 제안(`folder_suggest.rs`)에 두 벌이 있었고,
/// 부팅 디스크 필터는 폴더 제안 쪽에만 들어가 있었다(9dbe15c) — 색인에서
/// `scan_drives`를 켜면 macOS 시스템 디스크 전체를 훑었다.
pub fn volume_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();

    #[cfg(target_os = "windows")]
    for letter in 'C'..='Z' {
        let drive = std::path::PathBuf::from(format!("{letter}:\\"));
        if drive.is_dir() {
            roots.push(drive);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let parents: &[&str] = if cfg!(target_os = "macos") {
            &["/Volumes"]
        } else {
            &["/mnt", "/media"]
        };
        for parent in parents {
            let Ok(entries) = std::fs::read_dir(parent) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && !is_boot_volume_alias(&p) {
                    roots.push(p);
                }
            }
        }
    }

    roots
}

/// `/Volumes/Macintosh HD` 같은 **부팅 디스크 별칭**인가.
///
/// macOS는 부팅 볼륨을 `/Volumes/<이름> -> /` 심볼릭 링크로 둔다. 외장 디스크는
/// 실제 마운트 지점(디렉터리)이다. 이걸 외장 볼륨으로 보고 훑으면 시스템 디스크
/// 전체가 후보가 되어 `/private`(OS가 계속 파일을 쓰는 곳)를 "검색 범위에
/// 추가하라"고 제안했다(2026-10-07 실사례).
pub fn is_boot_volume_alias(p: &Path) -> bool {
    let is_link = std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    is_link || p.canonicalize().is_ok_and(|c| c == Path::new("/"))
}

/// `path`가 `root` 아래(또는 같은 곳)인가.
///
/// Windows 경로는 대소문자를 구분하지 않는데 `Path::starts_with`는 구분한다.
/// config에 `c:\users\me\work`로 적고 스캔 결과가 `C:\Users\Me\work`면 "범위 밖"이
/// 되어, 이미 검색 중인 폴더를 다시 추가하라고 제안하는 식의 오판이 생긴다.
/// 구성요소 단위로 비교하므로 `/`·`\` 혼용도 같은 경로로 본다.
///
/// macOS 기본 볼륨(APFS)도 대소문자와 **유니코드 정규화**를 구분하지 않는다 —
/// 파일 시스템은 한글 이름을 자모 분리형(NFD)으로 돌려주기도 하는데 사용자가
/// 입력한 경로는 완성형(NFC)이다. 구분하면 `:scope ~/documents`가 `~/Documents`와
/// 다른 폴더로 보여 같은 폴더가 두 번 인덱싱되고, 한글 폴더는 "범위 밖"으로 오판된다.
/// (대소문자를 구분하도록 포맷한 볼륨은 드물어 감수한다.)
pub fn path_within(path: &Path, root: &Path) -> bool {
    if cfg!(windows) || cfg!(target_os = "macos") {
        path_within_ignore_case(path, root)
    } else {
        path.starts_with(root)
    }
}

fn path_within_ignore_case(path: &Path, root: &Path) -> bool {
    let key = |c: std::path::Component<'_>| {
        crate::textenc::nfc(&c.as_os_str().to_string_lossy()).to_lowercase()
    };
    let mut p = path.components();
    for r in root.components() {
        match p.next() {
            Some(c) if key(c) == key(r) => {}
            _ => return false,
        }
    }
    true
}

/// 로그 파일이 이보다 크면 열 때 `.1` 로 밀어낸다 (한 세대만 보관)
pub const LOG_ROTATE_BYTES: u64 = 5 * 1024 * 1024;

/// 로그 파일을 이어 쓰기로 연다. 본인만 읽게(Unix 0600) 하고, 너무 크면 한 세대 밀어낸다.
///
/// 로그에는 실행한 프로그램 경로·색인 폴더 같은 것이 남는다. 데이터 폴더가 0755 인
/// 환경(Linux `~/.local/share`)에서 다른 계정이 읽지 못하게 파일 자체를 잠근다.
pub fn open_log_file(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_ROTATE_BYTES) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        let _ = std::fs::rename(path, old);
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(path)?;
    // 이미 있던 파일은 `mode` 가 적용되지 않는다 — 예전 버전이 0644 로 만든 로그를 고친다
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(file)
}

/// 원자적 파일 쓰기 — 고유 tmp에 쓰고 `sync_all` 후 rename.
///
/// - tmp 이름은 프로세스·스레드별로 고유하다. 고정 이름이면 데몬·데스크톱·TUI가
///   동시에 저장할 때 서로의 tmp를 덮어써 뒤섞인 내용이 rename될 수 있다.
/// - `private`이면 unix에서 0600으로 만든다 (인덱스 캐시처럼 경로 목록을 담는 파일).
/// - Rust의 `fs::rename`은 Windows에서도 기존 파일을 덮어쓴다(MOVEFILE_REPLACE_EXISTING).
///   교체 전 remove_file은 파일이 없는 순간을 만들어 원자성을 깨뜨린다 (2026-08-28 실측).
///
/// (예전엔 config와 인덱스 캐시가 각자 구현을 들고 있었고 캐시 쪽은 sync_all이 없었다.)
pub fn write_atomic(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;

    let tid = format!("{:?}", std::thread::current().id());
    let tid: String = tid.chars().filter(|c| c.is_alphanumeric()).collect();
    let tmp = path.with_extension(format!("tmp.{}.{tid}", std::process::id()));
    let _ = std::fs::remove_file(&tmp); // 같은 pid·스레드의 이전 크래시 잔여물

    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;

    let written = (|| -> std::io::Result<()> {
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
        f.sync_all()
    })();
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// `from` 을 `to` 로 옮기되 `to` 가 이미 있으면 덮지 않고 `AlreadyExists` — 하드 링크를 붙인 뒤
/// 원래 이름을 지워 "없을 때만" 을 원자적으로 지킨다. 하드 링크를 못 쓰는 파일 시스템(exFAT·일부 네트워크
/// 드라이브)이면 확인 뒤 rename 으로 물러선다 (그 사이 생긴 파일은 덮일 수 있다).
pub(crate) fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => {
            let _ = std::fs::remove_file(from);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            if to.exists() {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            std::fs::rename(from, to)
        }
    }
}

/// 다른 프로세스와 읽고-고치고-쓰기를 나누는 잠금 — OS 파일 잠금(flock/LockFileEx)이라 프로세스가
/// 죽거나 스레드가 끝나지 못해도 OS 가 풀어 준다. 잠금 파일은 지우지 않는다 — 지우면 다른 대기자가 연
/// 옛 파일과 새 파일이 따로 잠겨 둘이 함께 들어온다(예전 존재 기반 잠금은 Windows 에서 삭제 대기 중
/// Access denied 로 실패했다). 2초 안에 못 잡으면 오류. (타이머·입버릇 파일이 쓴다)
/// 이름은 `.flock` — 예전 판(`.lock`, 10초 지나면 지우고 다시 만듦)과 섞여도 서로를 지우지 않게.
pub(crate) struct FileLock(#[allow(dead_code)] std::fs::File);

impl FileLock {
    const WAIT: std::time::Duration = std::time::Duration::from_secs(2);

    pub(crate) fn acquire(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("폴더 만들기 실패: {e}"))?;
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| format!("잠금 실패: {e}"))?;
        let started = std::time::Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self(file)),
                Err(std::fs::TryLockError::WouldBlock) if started.elapsed() <= Self::WAIT => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(std::fs::TryLockError::WouldBlock) => {
                    return Err("파일이 잠겨 있습니다".to_string());
                }
                Err(std::fs::TryLockError::Error(e)) => return Err(format!("잠금 실패: {e}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 잠금은_잡은_동안만_막고_놓으면_풀린다() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.lock");
        let held = FileLock::acquire(&path).unwrap();
        let t = std::time::Instant::now();
        assert!(FileLock::acquire(&path).is_err());
        assert!(t.elapsed() >= FileLock::WAIT);
        drop(held);
        assert!(FileLock::acquire(&path).is_ok());
    }

    #[test]
    fn 로그_파일은_본인만_읽고_크면_한_세대_밀어낸다() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("app.log");
        drop(open_log_file(&path).unwrap());
        assert!(path.exists(), "폴더까지 만든다");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // 예전 버전이 0644 로 만든 파일도 고친다
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            drop(open_log_file(&path).unwrap());
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        let big = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        big.set_len(LOG_ROTATE_BYTES + 1).unwrap();
        drop(big);
        drop(open_log_file(&path).unwrap());
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0, "새 파일로 시작");
        assert!(dir.path().join("logs").join("app.log.1").exists());
    }

    #[test]
    fn 이름_규칙() {
        assert!(is_hidden_name(".git"));
        assert!(is_hidden_name(".DS_Store"));
        assert!(!is_hidden_name("."), "자기 자신은 숨김이 아니다");
        assert!(!is_hidden_name("notes.txt"));
        assert!(
            !is_hidden_name("desktop.ini"),
            "이름만으로는 Windows 숨김을 모른다"
        );
    }

    #[test]
    fn 속성_규칙() {
        assert!(is_hidden_attr(0x2)); // HIDDEN
        assert!(is_hidden_attr(0x2 | 0x4)); // HIDDEN | SYSTEM — desktop.ini
        assert!(
            !is_hidden_attr(0x4),
            "시스템만 붙은 사용자 폴더는 숨기지 않는다"
        );
        assert!(
            !is_hidden_attr(0x1 | 0x10),
            "읽기 전용 폴더(아이콘 바꾼 폴더)는 보인다"
        );
    }

    #[test]
    fn 대소문자_무시_포함_판정() {
        assert!(path_within_ignore_case(
            Path::new("C:/Users/Me/work/a.txt"),
            Path::new("c:/users/me/work")
        ));
        assert!(path_within_ignore_case(
            Path::new("/a/B"),
            Path::new("/a/b")
        ));
        assert!(
            !path_within_ignore_case(Path::new("/a/workspace"), Path::new("/a/work")),
            "접두 문자열이 아니라 구성요소 단위로 비교한다"
        );
        assert!(!path_within_ignore_case(Path::new("/a"), Path::new("/a/b")));
        // macOS가 돌려주는 자모 분리형(NFD) 한글 이름도 완성형(NFC) 입력과 같은 폴더
        assert!(path_within_ignore_case(
            Path::new("/Users/me/\u{1100}\u{1161}\u{11A8}/a.md"), // NFD "각"
            Path::new("/Users/me/\u{AC01}")                       // NFC "각"
        ));
    }

    #[test]
    fn 숨김_파일_실제_판정() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".hidden"), b"").unwrap();
        std::fs::write(dir.path().join("shown.txt"), b"").unwrap();
        let mut hidden: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(is_hidden_entry)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        hidden.sort();
        assert_eq!(hidden, vec![".hidden"]);
    }

    /// Windows CI에서 실제 숨김 속성을 붙여 본다 — 속성 경로는 다른 OS에서 돌지 않는다.
    #[cfg(windows)]
    #[test]
    fn 윈도우_숨김_속성_파일은_숨김이다() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("desktop.ini");
        std::fs::write(&ini, b"").unwrap();
        std::fs::write(dir.path().join("shown.txt"), b"").unwrap();
        let ok = std::process::Command::new("attrib")
            .arg("+h")
            .arg(&ini)
            .status()
            .unwrap()
            .success();
        assert!(ok, "attrib +h 실패");

        let hidden: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(is_hidden_entry)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(hidden, vec!["desktop.ini"]);

        let walk_hidden: Vec<String> = walkdir::WalkDir::new(dir.path())
            .min_depth(1)
            .into_iter()
            .flatten()
            .filter(is_hidden_walk_entry)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(walk_hidden, vec!["desktop.ini"]);
    }
}
