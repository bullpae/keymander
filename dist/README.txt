============================================================
  keymander (kmd) — Portable Edition
  키보드 하나로 모든 것을 지휘한다
============================================================

이 폴더를 원하는 위치에 두고 바로 사용하세요.
설치가 필요 없습니다. 모든 데이터는 kmd-data/ 안에 저장됩니다.

------------------------------------------------------------
  포함된 파일
------------------------------------------------------------

  kmd(.exe)           CLI / TUI 런처
  kmd-desktop(.exe)   데스크탑 GUI 오버레이 (Spotlight 스타일)
  kmd-daemon(.exe)    백그라운드 데몬 (핫키, 키 바인딩, IPC)
                      키 바인딩·핫키는 Windows/macOS 전용 — Linux는 kanata 사용
  kmd-data/           설정·DB·캐시 저장 (포터블 모드)
  README.txt          이 파일

------------------------------------------------------------
  빠른 시작
------------------------------------------------------------

1. TUI 모드 (터미널)
   > kmd
   검색어 입력 → 화살표로 선택 → Enter 실행

2. Desktop 모드 (GUI 오버레이)
   > kmd-desktop
   검색창이 화면 중앙에 나타남 → 검색 → Enter 실행 → 자동 닫힘

3. 데몬 모드 (백그라운드 서비스)
   > kmd-daemon start       데몬 시작 (키 바인딩 + IPC 서버)
   > kmd-daemon status      상태 확인
   > kmd-daemon stop        데몬 종료
   > kmd-daemon install     부팅 시 자동 시작 등록
   > kmd-daemon uninstall   자동 시작 해제

------------------------------------------------------------
  글로벌 핫키 설정 (권장)
------------------------------------------------------------

  ** Windows — AutoHotkey **
  !Space::Run "C:\path\to\keymander\kmd-desktop"

  ** Windows — PowerToys **
  Keyboard Manager → Remap Shortcut → Alt+Space → kmd-desktop

  ** 데몬 사용 시 (Windows/macOS) **
  kmd-data/config.toml 의 [keybindings] global_hotkey = "alt+space" 가
  들어 있어 kmd-daemon start 만 실행하면 Alt+Space 로 등록됨.
  Linux 데몬은 키 훅이 없어 핫키를 등록하지 못합니다 — 데스크톱 환경의
  단축키 설정에서 kmd-desktop 을 직접 연결하세요.

  ** 관리자 권한 창에서는 단축키가 동작하지 않습니다 (Windows) **
  "관리자: PowerShell" 처럼 관리자 권한으로 실행한 창이 앞에 있는 동안은
  Windows 가 키 입력을 일반 권한 프로그램에 보여 주지 않아 런처 단축키·
  한영 전환·레이어가 쉽니다. 다른 창으로 옮기면 바로 돌아옵니다.

  ** 부팅 시 자동 시작 **
  winget으로 설치한 경우 데몬을 처음 실행하면 자동 시작이 등록됩니다.
  끄려면 kmd-daemon uninstall (한 번 끄면 다시 켜지지 않음)
  USB 포터블로 쓸 때는 직접 등록: kmd-daemon install
  (Windows: 레지스트리 HKCU Run, macOS: LaunchAgent, Linux: systemd)

  ** 업그레이드 (winget) **
  kmd upgrade
  데몬과 런처를 멈추고 → winget으로 업그레이드하고 → 데몬을 다시 띄웁니다.
  (winget upgrade만 실행하면 실행 중인 파일이 잠겨 있어 실패하거나 데몬이 꺼진 채로 남습니다)

  ** 설정·이력 위치 (winget) **
  v0.16.12부터 winget 설치본은 설정과 이력을 %APPDATA%\kmd 에 둡니다.
  (winget은 업그레이드 때 설치 폴더를 통째로 지웁니다 — 그 안에 두면 매번 사라집니다)
  처음 실행할 때 이 폴더의 config.default.toml(키맵 프리셋)이 설정으로 복사됩니다.

------------------------------------------------------------
  주요 명령어
------------------------------------------------------------

  검색창에서:
    @g query          Google 검색
    @yt query         YouTube 검색
    @gh query         GitHub 검색
    @ai query         AI (Perplexity) 질문
    @ll query         여러 LLM 동시 비교
    @sp 문장          맞춤법 검사
    @tr text          번역 (자동 감지)
    :emoji fire       이모지 검색
    :set              설정 열기
    :help             전체 명령어 보기
    !command          셸 명령 실행

  CLI에서:
    kmd search "query"       검색
    kmd launch "Firefox"     실행
    kmd index --rebuild      인덱스 재빌드
    kmd config edit          설정 편집
    kmd keymap init vim-nav  Vim 키맵 프리셋 설치

------------------------------------------------------------
  설정 변경
------------------------------------------------------------

  방법 1: kmd-data/config.toml 직접 편집
  방법 2: kmd-desktop 에서 :set 입력
  방법 3: kmd (TUI) 에서 F2 키
  방법 4: kmd config set general.theme "nord"

  (소스에서 번들을 만들 때) Windows/macOS 키맵이 섞이지 않도록
  저장소의 dist/config.shared.toml + dist/config.keymap.<os>.toml 을
  합쳐 kmd-data/config.toml 을 만듭니다. 자세한 내용은 dist/CONFIG.md 참고.

------------------------------------------------------------
  커스텀 키 매핑 설정
------------------------------------------------------------

  config.toml 에서 키 바인딩을 자유롭게 설정할 수 있습니다.

  프로필 이름은 세 가지로만 읽힙니다:
    "vim-nav" (기본)  내장 nav·마우스 레이어 위에 적은 키만 덮어씀
    "minimal"         내장 레이어 없음. 직접 적은 것만 쓰고, CapsLock 을
                      정의하지 않았으면 CapsLock→Esc 가 더해짐
    "none"            키맵 전체 끔 (global_hotkey 는 그대로 등록)
  그 밖의 이름(예: "custom")은 vim-nav 로 취급되어 내장 레이어가 섞입니다.
  어느 프로필이든 Shift+Space→한영 콤보는 자동으로 더해집니다.

  1. 처음부터 직접 짜려면 active_profile = "minimal"
  2. [launcher.keymap.remaps], [launcher.keymap.layers.이름] 등 정의
  3. kmd daemon restart (또는 kmd-daemon stop → kmd-daemon start)

  예) Alt+H/J/K/L 방향키, CapsLock→Escape, Shift+Space→한영:

    [launcher.keymap]
    active_profile = "minimal"

    [launcher.keymap.remaps]
    CapsLock = "Escape"

    [launcher.keymap.layers.nav]
    trigger = "LAlt"
    tap_action = "Escape"

    [launcher.keymap.layers.nav.mappings]
    H = "Left"
    J = "Down"
    K = "Up"
    L = "Right"

    [[launcher.keymap.combos]]
    trigger = "Shift+Space"
    action = "Hangul"

  자세한 형식은 config.toml 의 주석을 참고하세요.

------------------------------------------------------------
  포터블 모드 안내
------------------------------------------------------------

  kmd-data/ 폴더가 실행 파일 옆에 있으면 자동으로
  포터블 모드로 동작합니다.

  - 설정: kmd-data/config.toml
  - DB:   kmd-data/kmd.db
  - 캐시: kmd-data/index.bin, index.json

  이 폴더를 USB 등에 복사하면 설정·기록을 함께 이동 가능.

  포터블 모드를 끄려면: kmd portable disable
  (kmd-data/ 삭제 후 시스템 경로 사용)

------------------------------------------------------------
  자세한 정보
------------------------------------------------------------

  GitHub: https://github.com/bullpae/keymander
  License: MIT

============================================================
