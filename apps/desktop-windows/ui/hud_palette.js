/* TetherPane: live hardware telemetry HUD and Ctrl+K command palette.
 * Mounted from app.js with window.TetherHudPalette.mount({ ipc, state, navigate, toggleTheme, setLanguage, notify }).
 * All DOM is built with createElement/textContent; no markup is parsed from strings. */
(() => {
  "use strict";

  const LANGS = ["en", "vi", "fr", "de", "ja", "ko", "zh"];
  const LANGUAGE_NAMES = { en: "English", vi: "Tiếng Việt", fr: "Français", de: "Deutsch", ja: "日本語", ko: "한국어", zh: "中文" };
  const PAGES = ["connect", "chat", "acp", "lab", "assistant", "appearance"];
  const POLL_MS = 4000;
  const HISTORY = 20;
  const SVG_NS = "http://www.w3.org/2000/svg";
  const PRESSURES = ["healthy", "elevated", "critical"];
  const IS_MAC = /Mac|iPhone|iPad/i.test((navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "");
  const MOD = IS_MAC ? "⌘" : "Ctrl";

  // Every key carries [en, vi, fr, de, ja, ko, zh].
  const STRINGS = {
    hudLabel: ["Hardware telemetry", "Đo đạc phần cứng", "Télémétrie matérielle", "Hardware-Telemetrie", "ハードウェアテレメトリ", "하드웨어 원격 측정", "硬件遥测"],
    hudTitle: ["Live hardware", "Phần cứng trực tiếp", "Matériel en direct", "Live-Hardware", "ライブハードウェア", "실시간 하드웨어", "实时硬件"],
    cpu: ["CPU", "CPU", "CPU", "CPU", "CPU", "CPU", "CPU"],
    ram: ["RAM", "RAM", "RAM", "RAM", "RAM", "RAM", "内存"],
    commitShort: ["Commit", "Commit", "Commit", "Commit", "コミット", "커밋", "提交"],
    physicalRam: ["Physical RAM", "RAM vật lý", "RAM physique", "Physischer RAM", "物理メモリ", "물리 메모리", "物理内存"],
    commit: ["Page / Commit", "Bộ nhớ trang / Commit", "Pagination / Commit", "Auslagerung / Commit", "ページ / コミット", "페이지 / 커밋", "分页 / 提交"],
    disk: ["Disk", "Ổ đĩa", "Disque", "Datenträger", "ディスク", "디스크", "磁盘"],
    gpu: ["GPU", "GPU", "GPU", "GPU", "GPU", "GPU", "GPU"],
    uptime: ["Uptime", "Thời gian chạy", "Temps de fonctionnement", "Betriebszeit", "稼働時間", "가동 시간", "运行时间"],
    power: ["Power", "Nguồn", "Alimentation", "Stromversorgung", "電源", "전원", "电源"],
    ac: ["AC power", "Đang cắm sạc", "Secteur", "Netzbetrieb", "AC 電源", "AC 전원", "交流电源"],
    battery: ["Battery", "Pin", "Batterie", "Akku", "バッテリー", "배터리", "电池"],
    lan: ["LAN IPs", "IP mạng LAN", "IP du réseau local", "LAN-IPs", "LAN IP", "LAN IP", "局域网 IP"],
    processes: ["AI CLI & IDE processes", "Tiến trình AI CLI & IDE", "Processus CLI IA et IDE", "KI-CLI- & IDE-Prozesse", "AI CLI と IDE のプロセス", "AI CLI 및 IDE 프로세스", "AI CLI 与 IDE 进程"],
    noProcesses: ["No AI CLI or IDE process running", "Không có tiến trình AI CLI hay IDE nào", "Aucun processus CLI IA ou IDE actif", "Kein KI-CLI- oder IDE-Prozess aktiv", "実行中の AI CLI / IDE プロセスはありません", "실행 중인 AI CLI 또는 IDE 프로세스 없음", "没有正在运行的 AI CLI 或 IDE 进程"],
    free: ["free", "trống", "libre", "frei", "空き", "여유", "可用"],
    refreshNow: ["Check Commit & Refresh Now", "Cảnh báo Commit & Nạp lại Telemetry", "Vérifier le commit et actualiser", "Commit prüfen & jetzt aktualisieren", "コミットを確認して今すぐ更新", "커밋 확인 및 지금 새로 고침", "检查提交并立即刷新"],
    refreshed: ["Telemetry refreshed.", "Đã nạp lại telemetry.", "Télémétrie actualisée.", "Telemetrie aktualisiert.", "テレメトリを更新しました。", "원격 측정을 새로 고쳤습니다.", "遥测已刷新。"],
    unavailable: ["Telemetry unavailable on this server.", "Máy chủ này chưa hỗ trợ telemetry.", "Télémétrie indisponible sur ce serveur.", "Telemetrie auf diesem Server nicht verfügbar.", "このサーバーではテレメトリを利用できません。", "이 서버에서는 원격 측정을 사용할 수 없습니다.", "此服务器不支持遥测。"],
    waiting: ["Waiting for telemetry…", "Đang chờ telemetry…", "En attente de télémétrie…", "Warte auf Telemetrie…", "テレメトリを待機中…", "원격 측정 대기 중…", "正在等待遥测…"],
    commitWarning: ["Commit memory is under pressure: close heavy apps or raise the page file.", "Bộ nhớ commit đang căng: hãy đóng ứng dụng nặng hoặc tăng page file.", "La mémoire commit est sous pression : fermez les applications lourdes ou agrandissez le fichier d’échange.", "Commit-Speicher unter Druck: schwere Apps schließen oder Auslagerungsdatei vergrößern.", "コミットメモリが逼迫しています。重いアプリを閉じるかページファイルを増やしてください。", "커밋 메모리가 부족합니다. 무거운 앱을 닫거나 페이지 파일을 늘리세요.", "提交内存紧张：请关闭大型应用或增大页面文件。"],
    commitOk: ["Commit memory is healthy.", "Bộ nhớ commit ổn định.", "La mémoire commit est saine.", "Commit-Speicher ist in Ordnung.", "コミットメモリは正常です。", "커밋 메모리가 정상입니다.", "提交内存正常。"],
    healthy: ["Healthy", "Ổn định", "Sain", "Gesund", "正常", "정상", "正常"],
    elevated: ["Elevated", "Tăng cao", "Élevé", "Erhöht", "やや高い", "높음", "偏高"],
    critical: ["Critical", "Nguy cấp", "Critique", "Kritisch", "危険", "위험", "严重"],
    close: ["Close", "Đóng", "Fermer", "Schließen", "閉じる", "닫기", "关闭"],
    instances: ["instances", "phiên", "instances", "Instanzen", "個", "개", "个实例"],
    paletteLabel: ["Command palette", "Bảng lệnh", "Palette de commandes", "Befehlspalette", "コマンドパレット", "명령 팔레트", "命令面板"],
    paletteSearch: ["Type a command or search…", "Nhập lệnh hoặc tìm kiếm…", "Tapez une commande ou recherchez…", "Befehl eingeben oder suchen…", "コマンドを入力または検索…", "명령을 입력하거나 검색…", "输入命令或搜索…"],
    noResults: ["No matching commands", "Không có lệnh phù hợp", "Aucune commande correspondante", "Keine passenden Befehle", "一致するコマンドはありません", "일치하는 명령 없음", "没有匹配的命令"],
    paletteHint: ["↑↓ to move · Enter to run · Esc to close", "↑↓ để chọn · Enter để chạy · Esc để đóng", "↑↓ pour naviguer · Entrée pour exécuter · Échap pour fermer", "↑↓ bewegen · Enter ausführen · Esc schließen", "↑↓ で移動 · Enter で実行 · Esc で閉じる", "↑↓ 이동 · Enter 실행 · Esc 닫기", "↑↓ 移动 · Enter 执行 · Esc 关闭"],
    groupNavigation: ["Navigation", "Điều hướng", "Navigation", "Navigation", "ナビゲーション", "탐색", "导航"],
    groupAi: ["AI Actions", "Tác vụ AI", "Actions IA", "KI-Aktionen", "AI アクション", "AI 작업", "AI 操作"],
    groupModels: ["Models & CLI", "Mô hình & CLI", "Modèles et CLI", "Modelle & CLI", "モデルと CLI", "모델 및 CLI", "模型与 CLI"],
    groupSystem: ["System & HUD", "Hệ thống & HUD", "Système et HUD", "System & HUD", "システムと HUD", "시스템 및 HUD", "系统与 HUD"],
    groupLanguage: ["Language", "Ngôn ngữ", "Langue", "Sprache", "言語", "언어", "语言"],
    goConnect: ["Jump to Connect & Devices", "Đi tới Kết nối & Thiết bị", "Aller à Connexion et appareils", "Zu Verbinden & Geräte", "接続とデバイスへ移動", "연결 및 기기로 이동", "跳转到连接与设备"],
    goChat: ["Jump to Chat & Files", "Đi tới Trò chuyện & Tệp", "Aller à Discussion et fichiers", "Zu Chat & Dateien", "チャットとファイルへ移動", "채팅 및 파일로 이동", "跳转到聊天与文件"],
    goAcp: ["Jump to ACP Command Center", "Đi tới Trung tâm lệnh ACP", "Aller au centre de commande ACP", "Zur ACP-Kommandozentrale", "ACP コマンドセンターへ移動", "ACP 명령 센터로 이동", "跳转到 ACP 指挥中心"],
    goLab: ["Jump to AI Arena & Git Radar", "Đi tới Đấu trường AI & Git Radar", "Aller à l’arène IA et au radar Git", "Zu KI-Arena & Git-Radar", "AI アリーナと Git レーダーへ移動", "AI 아레나 및 Git 레이더로 이동", "跳转到 AI 竞技场与 Git 雷达"],
    goAssistant: ["Jump to Voice Assistant", "Đi tới Trợ lý giọng nói", "Aller à l’assistant vocal", "Zum Sprachassistenten", "音声アシスタントへ移動", "음성 비서로 이동", "跳转到语音助手"],
    goAppearance: ["Jump to Appearance", "Đi tới Giao diện", "Aller à Apparence", "Zu Darstellung", "外観へ移動", "모양으로 이동", "跳转到外观"],
    runWorkflow: ["Run Active ACP Workflow", "Chạy quy trình ACP hiện tại", "Exécuter le flux ACP actif", "Aktiven ACP-Workflow ausführen", "現在の ACP ワークフローを実行", "활성 ACP 워크플로 실행", "运行当前 ACP 工作流"],
    addStep: ["Add Step in ACP", "Thêm bước trong ACP", "Ajouter une étape dans ACP", "Schritt in ACP hinzufügen", "ACP にステップを追加", "ACP에 단계 추가", "在 ACP 中添加步骤"],
    resetWorkflow: ["Reset to 3-Step Workflow", "Đặt lại quy trình 3 bước", "Réinitialiser le flux en 3 étapes", "Auf 3-Schritt-Workflow zurücksetzen", "3 ステップのワークフローにリセット", "3단계 워크플로로 초기화", "重置为 3 步工作流"],
    openArena: ["Open AI Arena", "Mở Đấu trường AI", "Ouvrir l’arène IA", "KI-Arena öffnen", "AI アリーナを開く", "AI 아레나 열기", "打开 AI 竞技场"],
    scanRadar: ["Scan Live Git Radar", "Quét Git Radar trực tiếp", "Analyser le radar Git en direct", "Live-Git-Radar scannen", "ライブ Git レーダーをスキャン", "실시간 Git 레이더 스캔", "扫描实时 Git 雷达"],
    refreshCatalog: ["Refresh CLI / Model Catalog", "Làm mới danh mục CLI / mô hình", "Actualiser le catalogue CLI / modèles", "CLI-/Modellkatalog aktualisieren", "CLI / モデルカタログを更新", "CLI / 모델 카탈로그 새로 고침", "刷新 CLI / 模型目录"],
    catalogRefreshed: ["Model catalog refreshed: {n} models.", "Đã làm mới danh mục: {n} mô hình.", "Catalogue actualisé : {n} modèles.", "Modellkatalog aktualisiert: {n} Modelle.", "モデルカタログを更新しました: {n} 件。", "모델 카탈로그를 새로 고쳤습니다: {n}개.", "模型目录已刷新：{n} 个模型。"],
    catalogFailed: ["Model catalog unavailable.", "Danh mục mô hình không khả dụng.", "Catalogue de modèles indisponible.", "Modellkatalog nicht verfügbar.", "モデルカタログを利用できません。", "모델 카탈로그를 사용할 수 없습니다.", "模型目录不可用。"],
    actionUnavailable: ["This action is not available on this screen yet.", "Tác vụ này chưa khả dụng trên màn hình này.", "Cette action n’est pas encore disponible sur cet écran.", "Diese Aktion ist auf diesem Bildschirm noch nicht verfügbar.", "この画面ではまだこの操作を利用できません。", "이 화면에서는 아직 이 작업을 사용할 수 없습니다.", "此界面暂不支持该操作。"],
    toggleHud: ["Toggle Hardware HUD Drawer", "Bật/tắt ngăn HUD phần cứng", "Afficher/masquer le tiroir HUD matériel", "Hardware-HUD-Leiste umschalten", "ハードウェア HUD ドロワーを切り替え", "하드웨어 HUD 서랍 전환", "切换硬件 HUD 抽屉"],
    refreshTelemetry: ["Refresh Hardware Telemetry", "Nạp lại telemetry phần cứng", "Actualiser la télémétrie matérielle", "Hardware-Telemetrie aktualisieren", "ハードウェアテレメトリを更新", "하드웨어 원격 측정 새로 고침", "刷新硬件遥测"],
    toggleTheme: ["Switch Dark / Light Theme", "Chuyển giao diện Tối / Sáng", "Basculer thème sombre / clair", "Dunkles / helles Design wechseln", "ダーク / ライトテーマを切り替え", "다크 / 라이트 테마 전환", "切换深色 / 浅色主题"],
    showShortcuts: ["Show Keyboard Shortcuts", "Hiện phím tắt", "Afficher les raccourcis clavier", "Tastenkürzel anzeigen", "キーボードショートカットを表示", "단축키 보기", "显示键盘快捷键"],
    switchLanguage: ["Switch Language: {name}", "Đổi ngôn ngữ: {name}", "Changer de langue : {name}", "Sprache wechseln: {name}", "言語を切り替え: {name}", "언어 전환: {name}", "切换语言：{name}"],
    shortcutsTitle: ["Keyboard shortcuts", "Phím tắt", "Raccourcis clavier", "Tastenkürzel", "キーボードショートカット", "단축키", "键盘快捷键"],
    scOpenPalette: ["Open the command palette", "Mở bảng lệnh", "Ouvrir la palette de commandes", "Befehlspalette öffnen", "コマンドパレットを開く", "명령 팔레트 열기", "打开命令面板"],
    scJump: ["Jump to page 1–6", "Chuyển tới trang 1–6", "Aller à la page 1–6", "Zu Seite 1–6 springen", "ページ 1〜6 へ移動", "1–6 페이지로 이동", "跳转到第 1–6 页"],
    scTheme: ["Toggle dark / light theme", "Chuyển giao diện tối / sáng", "Basculer thème sombre / clair", "Dunkles / helles Design umschalten", "ダーク / ライトを切り替え", "다크 / 라이트 전환", "切换深色 / 浅色"],
    scShortcuts: ["Show this shortcut list", "Hiện danh sách phím tắt này", "Afficher cette liste de raccourcis", "Diese Kürzelliste anzeigen", "このショートカット一覧を表示", "이 단축키 목록 보기", "显示此快捷键列表"],
    scClose: ["Close dialog or drawer", "Đóng hộp thoại hoặc ngăn kéo", "Fermer la boîte de dialogue ou le tiroir", "Dialog oder Leiste schließen", "ダイアログやドロワーを閉じる", "대화 상자 또는 서랍 닫기", "关闭对话框或抽屉"],
    scNavigate: ["Move and run in the palette", "Di chuyển và chạy trong bảng lệnh", "Naviguer et exécuter dans la palette", "In der Palette bewegen und ausführen", "パレット内で移動して実行", "팔레트에서 이동 및 실행", "在面板中移动并执行"],
  };

  let bridge = null;
  let mounted = false;
  let lang = "en";
  let pollTimer = 0;
  let inFlight = null;
  let unsupported = false;
  let latest = null;
  let lastError = "";
  let history = [];
  let activeIndex = 0;
  let filtered = [];
  let langObserver = null;
  const cleanups = [];
  const ui = {};

  function t(key, vars) {
    const row = STRINGS[key];
    let text = row ? (row[LANGS.indexOf(lang)] || row[0]) : key;
    if (vars) for (const [name, value] of Object.entries(vars)) text = text.split("{" + name + "}").join(String(value));
    return text;
  }
  function el(tag, options, children) {
    const node = document.createElement(tag);
    const opts = options || {};
    if (opts.id) node.id = opts.id;
    if (opts.className) node.className = opts.className;
    if (opts.text !== undefined) node.textContent = String(opts.text);
    if (opts.attrs) for (const [name, value] of Object.entries(opts.attrs)) node.setAttribute(name, String(value));
    if (children) node.append(...children.filter(Boolean));
    return node;
  }
  function svg(tag, attrs) {
    const node = document.createElementNS(SVG_NS, tag);
    for (const [name, value] of Object.entries(attrs || {})) node.setAttribute(name, String(value));
    return node;
  }
  function listen(target, type, handler, options) {
    target.addEventListener(type, handler, options);
    cleanups.push(() => target.removeEventListener(type, handler, options));
  }
  function notify(text) {
    try { if (bridge && typeof bridge.notify === "function") bridge.notify(text); } catch (_) { /* notification is best effort */ }
  }
  function appState() {
    try { return (bridge && typeof bridge.state === "function" && bridge.state()) || {}; } catch (_) { return {}; }
  }
  function normalizeLang(value) {
    const code = String(value || "").toLowerCase().slice(0, 2);
    return LANGS.includes(code) ? code : "en";
  }
  // ---- Telemetry normalization (tolerates flat or nested field layouts) ----
  function pick(source, paths) {
    for (const path of paths) {
      const value = path.split(".").reduce((node, key) => (node == null ? undefined : node[key]), source);
      if (value !== undefined && value !== null && value !== "") return value;
    }
    return undefined;
  }
  function num(value) {
    if (typeof value === "number" && Number.isFinite(value)) return value;
    if (typeof value === "string" && value.trim() && Number.isFinite(Number(value))) return Number(value);
    return undefined;
  }
  function pickNum(source, paths) {
    for (const path of paths) {
      const value = num(pick(source, [path]));
      if (value !== undefined) return value;
    }
    return undefined;
  }
  function pressureOf(raw, ratio) {
    const text = String(raw || "").toLowerCase();
    if (/crit|high|severe/.test(text)) return "critical";
    if (/elev|warn|medium|moderate/.test(text)) return "elevated";
    if (/health|ok|normal|low/.test(text)) return "healthy";
    if (ratio === undefined) return "";
    return ratio >= 0.9 ? "critical" : ratio >= 0.8 ? "elevated" : "healthy";
  }
  function processList(raw) {
    if (!raw) return [];
    const rows = Array.isArray(raw) ? raw : Object.entries(raw).map(([name, value]) => (
      value && typeof value === "object" ? { name, ...value } : { name, count: value }));
    return rows.map(row => (typeof row === "string" ? { name: row } : row))
      .filter(row => row && typeof row.name === "string" && row.name.trim())
      .map(row => ({
        name: row.name.trim(),
        count: num(row.count ?? row.instances ?? row.pids?.length) ?? 1,
        mb: num(row.mb ?? row.memory_mb ?? row.rss_mb ?? row.working_set_mb ?? row.ram_mb),
      }));
  }
  function ipList(raw) {
    const rows = Array.isArray(raw) ? raw : (typeof raw === "string" ? raw.split(/[\s,]+/) : []);
    return rows.map(row => (typeof row === "string" ? row : row && (row.ip || row.address || row.addr)))
      .filter(value => typeof value === "string" && value.trim()).map(value => value.trim());
  }
  function normalize(raw) {
    const data = raw && typeof raw === "object" ? (raw.telemetry && typeof raw.telemetry === "object" ? raw.telemetry : raw) : {};
    const cpu = pickNum(data, ["cpu_percent", "cpu_pct", "cpu_usage", "cpu.percent", "cpu.usage_percent", "cpu.usage", "cpu"]);
    const ramTotal = pickNum(data, ["ram_total_mb", "memory_total_mb", "ram.total_mb", "memory.total_mb", "physical.total_mb"]);
    let ramUsed = pickNum(data, ["ram_used_mb", "memory_used_mb", "ram.used_mb", "memory.used_mb", "physical.used_mb"]);
    const ramAvail = pickNum(data, ["ram_free_mb", "ram_available_mb", "ram.free_mb", "ram.available_mb", "memory.available_mb"]);
    if (ramUsed === undefined && ramTotal !== undefined && ramAvail !== undefined) ramUsed = ramTotal - ramAvail;
    let ramPct = pickNum(data, ["ram_percent", "ram_pct", "memory_percent", "ram.percent", "memory.percent", "memory.load_percent"]);
    if (ramPct === undefined && ramUsed !== undefined && ramTotal) ramPct = (ramUsed / ramTotal) * 100;
    const commitLimit = pickNum(data, ["commit_limit_mb", "commit_total_mb", "commit.limit_mb", "commit.total_mb", "page.commit_limit_mb", "pagefile.limit_mb"]);
    let commitUsed = pickNum(data, ["commit_used_mb", "commit_mb", "commit.used_mb", "commit.charge_mb", "page.commit_used_mb", "pagefile.used_mb"]);
    let commitFree = pickNum(data, ["commit_free_mb", "commit_available_mb", "commit.free_mb", "commit.available_mb", "page.commit_free_mb"]);
    if (commitFree === undefined && commitLimit !== undefined && commitUsed !== undefined) commitFree = commitLimit - commitUsed;
    if (commitUsed === undefined && commitLimit !== undefined && commitFree !== undefined) commitUsed = commitLimit - commitFree;
    const commitRatio = commitLimit ? commitUsed / commitLimit : undefined;
    const ratios = [commitRatio, ramPct === undefined ? undefined : ramPct / 100].filter(value => value !== undefined && Number.isFinite(value));
    const ac = pick(data, ["on_ac", "ac_power", "ac_online", "ac_line", "power.on_ac", "power.ac", "power.ac_online", "battery.on_ac"]);
    return {
      cpu: cpu === undefined ? undefined : Math.max(0, Math.min(100, cpu)),
      ramUsed, ramTotal, ramPct,
      commitUsed, commitLimit, commitFree,
      diskFree: pickNum(data, ["disk_free_gb", "free_disk_gb", "disk.free_gb", "disks.0.free_gb"]),
      diskTotal: pickNum(data, ["disk_total_gb", "disk.total_gb", "disks.0.total_gb"]),
      gpu: pick(data, ["gpu_name", "gpu.name", "gpu"]),
      uptime: pickNum(data, ["uptime_secs", "uptime_s", "uptime_seconds", "uptime_sec", "uptime"]),
      ac: typeof ac === "boolean" ? ac : (typeof ac === "string" ? /^(1|true|on|ac|online|yes)$/i.test(ac) : undefined),
      battery: pickNum(data, ["battery_percent", "battery_pct", "power.battery_percent", "battery.percent", "battery"]),
      ips: ipList(pick(data, ["lan_ips", "ips", "ip_addresses", "network.lan_ips", "network.ips", "net.ips"])),
      processes: processList(pick(data, ["ai_processes", "processes", "cli_processes", "process_chips", "tools.processes"])),
      pressure: pressureOf(pick(data, ["pressure", "memory_pressure", "commit_pressure", "commit.pressure", "memory.pressure"]), ratios.length ? Math.max(...ratios) : undefined),
    };
  }
  function fmtMb(mb) {
    if (mb === undefined) return "—";
    return Math.abs(mb) >= 10240 ? (mb / 1024).toFixed(1) + " GB" : Math.round(mb).toLocaleString("en-US") + " MB";
  }
  function fmtCompactMb(mb) {
    if (mb === undefined) return "—";
    return Math.abs(mb) >= 1024 ? (mb / 1024).toFixed(1) + "G" : Math.round(mb) + "M";
  }
  const fmtPct = value => (value === undefined ? "—" : Math.round(value) + "%");
  const fmtGb = value => (value === undefined ? "—" : (value >= 100 ? Math.round(value) : value.toFixed(1)) + " GB");
  function fmtUptime(secs) {
    if (secs === undefined || secs < 0) return "—";
    const total = Math.floor(secs / 60);
    return Math.floor(total / 60) + "h " + (total % 60) + "m";
  }
  // ---- Styles (scoped to tp-* ids/classes; reuse app.css variables) ----
  const CSS = `
.tp-hud-wrap{display:inline-flex;align-items:center;gap:6px;flex:0 1 auto;min-width:0}
#tp-hud-pill,#tp-cmdk-btn{display:inline-flex;align-items:center;gap:6px;height:32px;padding:0 10px;border-radius:999px;font:600 11.5px/1 ui-monospace,"Cascadia Mono",Consolas,monospace;font-variant-numeric:tabular-nums;white-space:nowrap;background:color-mix(in srgb,var(--panel) 86%,transparent);border:1px solid var(--line)}
#tp-hud-pill{min-width:0;overflow:hidden}
#tp-hud-pill[aria-expanded=true]{border-color:var(--accent)}
#tp-cmdk-btn{padding:0 6px;color:var(--muted)}
#tp-cmdk-btn .tp-kbd{border:0;background:transparent;padding:0 2px}
.tp-kbd{display:inline-block;padding:1px 6px;border:1px solid var(--line);border-bottom-width:2px;border-radius:6px;font:600 11px/1.5 ui-monospace,"Cascadia Mono",Consolas,monospace;color:var(--muted);background:var(--card);white-space:nowrap}
.tp-dot{width:8px;height:8px;border-radius:50%;flex:none;background:var(--quiet)}
.pressure-healthy .tp-dot,.tp-dot.pressure-healthy{background:#34d399;box-shadow:0 0 8px #34d399aa}
.pressure-elevated .tp-dot,.tp-dot.pressure-elevated{background:#fbbf24;box-shadow:0 0 8px #fbbf24aa}
.pressure-critical .tp-dot,.tp-dot.pressure-critical{background:#f87171;box-shadow:0 0 9px #f87171cc;animation:tp-pulse 1.4s ease-in-out infinite}
@keyframes tp-pulse{50%{opacity:.45}}
.tp-spark{width:44px;height:14px;flex:none;color:var(--mint)}
.tp-metric b{font-weight:600;color:var(--muted);margin-right:3px}
#tp-hud-drawer{position:fixed;top:calc(var(--bar-height,60px) + 6px);right:12px;z-index:40;width:min(380px,calc(100vw - 24px));max-height:calc(100vh - var(--bar-height,60px) - 18px);overflow:auto;padding:14px;border-radius:15px;border:1px solid var(--line);background:color-mix(in srgb,var(--card) 84%,transparent);backdrop-filter:blur(16px) saturate(1.3);-webkit-backdrop-filter:blur(16px) saturate(1.3);box-shadow:var(--shadow);display:grid;gap:10px}
.tp-drawer-head{display:flex;align-items:center;justify-content:space-between;gap:8px}
.tp-drawer-head h2{margin:0;font-size:14px;display:flex;align-items:center;gap:8px}
.tp-row{display:grid;grid-template-columns:auto 1fr;gap:4px 12px;font-size:12.5px;align-items:baseline}
.tp-row small{color:var(--muted)}
.tp-row strong{justify-self:end;text-align:right;font:600 12px ui-monospace,"Cascadia Mono",Consolas,monospace;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}
.tp-bar{grid-column:1/-1;height:6px;border-radius:99px;background:var(--dot);overflow:hidden}
.tp-bar i{display:block;height:100%;border-radius:inherit;background:linear-gradient(90deg,var(--mint),var(--accent));transition:width .4s ease}
.tp-chips{display:flex;flex-wrap:wrap;gap:6px}
.tp-chip{display:inline-flex;gap:5px;align-items:center;padding:3px 9px;border-radius:999px;border:1px solid var(--mint-line);background:var(--mint-bg);color:var(--mint);font:600 11.5px ui-monospace,"Cascadia Mono",Consolas,monospace}
.tp-badge{padding:2px 8px;border-radius:999px;border:1px solid var(--line);font-size:11.5px}
.tp-note{font-size:12px;color:var(--muted);margin:0}
.tp-note.tp-warn{color:var(--danger)}
#tp-cmdk-dialog,#tp-shortcuts-dialog{padding:0;width:min(600px,calc(100vw - 28px));overflow:hidden}
#tp-shortcuts-dialog{padding:18px;width:min(480px,calc(100vw - 28px))}
#tp-cmdk-dialog[open]{display:flex;flex-direction:column;max-height:min(520px,calc(100vh - 60px))}
#tp-cmdk-input{width:100%;border:0;border-bottom:1px solid var(--line);border-radius:0;padding:15px 16px;font-size:15px;background:transparent;outline:none}
#tp-cmdk-list{list-style:none;margin:0;padding:6px;overflow:auto;flex:1 1 auto;min-height:0}
.tp-cmdk-group{padding:8px 10px 4px;font-size:11px;font-weight:700;letter-spacing:.06em;text-transform:uppercase;color:var(--quiet)}
.tp-cmdk-item{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:8px 10px;border-radius:9px;cursor:pointer;font-size:14px}
.tp-cmdk-item[aria-selected=true]{background:var(--blue-bg);outline:1px solid var(--blue-line)}
.tp-cmdk-empty{padding:18px;text-align:center;color:var(--muted)}
.tp-cmdk-foot{padding:8px 14px;border-top:1px solid var(--line);font-size:11.5px;color:var(--quiet)}
.tp-sc-list{display:grid;grid-template-columns:auto 1fr;gap:8px 14px;align-items:center;margin:0}
.tp-sc-list dt{display:flex;gap:4px;flex-wrap:wrap}
.tp-sc-list dd{margin:0;font-size:13.5px}
@media(max-width:1180px){.tp-metric-commit{display:none}}
@media(max-width:1030px){.tp-metric-ram{display:none}}
@media(max-width:860px){.tp-spark{display:none}#tp-hud-pill{padding:0 8px;gap:5px}}
@media(max-width:650px){.tp-hud-wrap{gap:3px}#tp-hud-pill,#tp-cmdk-btn{height:28px;padding:0 6px}.tp-metric-cpu b{display:none}}
@media(max-width:480px){#tp-cmdk-btn{display:none}}
@media(prefers-reduced-motion:reduce){.pressure-critical .tp-dot,.tp-dot.pressure-critical{animation:none}.tp-bar i{transition:none}}
`;
  // ---- HUD pill + drawer ----
  function buildHud() {
    const host = [".top-actions", ".top-right", "#topbar", ".topbar"].map(selector => document.querySelector(selector)).find(Boolean);
    if (!host) return;
    const anchor = host.querySelector("#theme-toggle, #theme, #language-menu, #lang");
    ui.wrap = el("span", { id: "tp-hud-wrap", className: "tp-hud-wrap" });
    ui.dot = el("span", { className: "tp-dot", attrs: { "aria-hidden": "true" } });
    ui.spark = svg("svg", { class: "tp-spark", viewBox: "0 0 44 14", preserveAspectRatio: "none", "aria-hidden": "true" });
    ui.sparkLine = svg("polyline", { fill: "none", stroke: "currentColor", "stroke-width": "1.5", "stroke-linejoin": "round", "stroke-linecap": "round", points: "" });
    ui.spark.append(ui.sparkLine);
    ui.cpu = el("span", { className: "tp-metric tp-metric-cpu" });
    ui.ram = el("span", { className: "tp-metric tp-metric-ram" });
    ui.commit = el("span", { className: "tp-metric tp-metric-commit" });
    ui.pill = el("button", { id: "tp-hud-pill", attrs: { type: "button", "aria-expanded": "false", "aria-controls": "tp-hud-drawer" } },
      [ui.dot, ui.spark, ui.cpu, ui.ram, ui.commit]);
    ui.cmdkBtn = el("button", { id: "tp-cmdk-btn", attrs: { type: "button", "aria-haspopup": "dialog", "aria-controls": "tp-cmdk-dialog", "aria-keyshortcuts": IS_MAC ? "Meta+K" : "Control+K" } },
      [el("span", { className: "tp-kbd", text: MOD === "⌘" ? "⌘K" : "Ctrl+K" })]);
    ui.wrap.append(ui.pill, ui.cmdkBtn);
    if (anchor && anchor.parentNode === host) host.insertBefore(ui.wrap, anchor); else host.prepend(ui.wrap);

    ui.drawer = el("section", { id: "tp-hud-drawer", attrs: { role: "dialog", "aria-modal": "false", "aria-labelledby": "tp-hud-title" } });
    ui.drawer.hidden = true;
    document.body.append(ui.drawer);
    listen(ui.pill, "click", () => toggleDrawer());
    listen(ui.cmdkBtn, "click", () => openPalette());
    listen(document, "pointerdown", event => {
      if (!ui.drawer || ui.drawer.hidden) return;
      if (!event.target.closest("#tp-hud-drawer, #tp-hud-pill")) toggleDrawer(false);
    });
  }
  function toggleDrawer(force) {
    if (!ui.drawer) return false;
    const open = force === undefined ? ui.drawer.hidden : Boolean(force);
    ui.drawer.hidden = !open;
    ui.pill.setAttribute("aria-expanded", String(open));
    if (open) { renderDrawer(); void refreshTelemetry(); }
    return open;
  }
  function setPressureClass(node, pressure) {
    for (const name of PRESSURES) node.classList.toggle("pressure-" + name, pressure === name);
  }
  function renderSpark() {
    if (!ui.sparkLine) return;
    const points = history.length === 1 ? [history[0], history[0]] : history;
    const step = points.length > 1 ? 44 / (points.length - 1) : 0;
    ui.sparkLine.setAttribute("points", points.map((value, index) => (index * step).toFixed(1) + "," + (13 - (value / 100) * 12).toFixed(1)).join(" "));
  }
  function metric(node, label, value) {
    node.replaceChildren(el("b", { text: label }), document.createTextNode(value));
  }
  function renderPill() {
    if (!ui.pill) return;
    const d = latest;
    setPressureClass(ui.pill, d ? d.pressure : "");
    metric(ui.cpu, t("cpu"), d ? fmtPct(d.cpu) : "—");
    metric(ui.ram, t("ram"), d ? fmtPct(d.ramPct) : "—");
    metric(ui.commit, t("commitShort"), d && d.commitFree !== undefined ? fmtCompactMb(d.commitFree) + " " + t("free") : "—");
    ui.ram.hidden = Boolean(d && d.ramPct === undefined);
    ui.commit.hidden = Boolean(d && d.commitFree === undefined);
    ui.spark.style.display = history.length ? "" : "none";
    renderSpark();
    const status = unsupported ? t("unavailable") : !d ? t("waiting")
      : [t("hudLabel"), t("cpu") + " " + fmtPct(d.cpu), t("ram") + " " + fmtPct(d.ramPct), d.pressure ? t(d.pressure) : ""].filter(Boolean).join(" · ");
    ui.pill.title = status;
    ui.pill.setAttribute("aria-label", status);
    ui.cmdkBtn.title = t("paletteLabel") + " (" + MOD + "+K)";
    ui.cmdkBtn.setAttribute("aria-label", ui.cmdkBtn.title);
  }
  function row(label, value, ratio) {
    const nodes = [el("small", { text: label }), el("strong", { text: value })];
    if (ratio !== undefined && Number.isFinite(ratio)) {
      const fill = el("i");
      fill.style.width = Math.max(0, Math.min(100, ratio * 100)).toFixed(1) + "%";
      nodes.push(el("span", { className: "tp-bar", attrs: { "aria-hidden": "true" } }, [fill]));
    }
    return nodes;
  }
  function renderDrawer() {
    if (!ui.drawer || ui.drawer.hidden) return;
    const d = latest;
    const dot = el("span", { className: "tp-dot" + (d && d.pressure ? " pressure-" + d.pressure : ""), attrs: { "aria-hidden": "true" } });
    const head = el("div", { className: "tp-drawer-head" }, [
      el("h2", { id: "tp-hud-title" }, [dot, document.createTextNode(t("hudTitle"))]),
      d && d.pressure ? el("span", { className: "tp-badge", text: t(d.pressure) }) : null,
      el("button", { text: "×", attrs: { type: "button", "aria-label": t("close") } }),
    ]);
    head.lastChild.addEventListener("click", () => toggleDrawer(false));
    const refresh = el("button", { className: "gradient", text: "↻ " + t("refreshNow"), attrs: { type: "button" } });
    refresh.addEventListener("click", async () => {
      const result = await refreshTelemetry();
      if (!result) { notify(unsupported ? t("unavailable") : lastError || t("unavailable")); return; }
      notify(t("refreshed") + " " + (result.pressure === "elevated" || result.pressure === "critical" ? t("commitWarning") : t("commitOk")));
    });
    if (!d) {
      ui.drawer.replaceChildren(head, el("p", { className: "tp-note", text: unsupported ? t("unavailable") : lastError || t("waiting") }), refresh);
      return;
    }
    const commitText = d.commitUsed === undefined && d.commitLimit === undefined ? "—"
      : fmtMb(d.commitUsed) + " / " + fmtMb(d.commitLimit) + (d.commitFree !== undefined ? " (" + fmtMb(d.commitFree) + " " + t("free") + ")" : "");
    const diskUsedRatio = d.diskTotal && d.diskFree !== undefined ? 1 - d.diskFree / d.diskTotal : undefined;
    const power = d.ac === true ? t("ac") : d.ac === false || d.battery !== undefined
      ? t("battery") + (d.battery !== undefined ? " " + Math.round(d.battery) + "%" : "") : "—";
    const grid = el("div", { className: "tp-row" }, [
      ...row(t("cpu"), fmtPct(d.cpu), d.cpu === undefined ? undefined : d.cpu / 100),
      ...row(t("physicalRam"), fmtMb(d.ramUsed) + " / " + fmtMb(d.ramTotal), d.ramPct === undefined ? undefined : d.ramPct / 100),
      ...row(t("commit"), commitText, d.commitLimit ? d.commitUsed / d.commitLimit : undefined),
      ...row(t("disk"), fmtGb(d.diskFree) + " " + t("free") + " / " + fmtGb(d.diskTotal), diskUsedRatio),
      ...row(t("gpu"), typeof d.gpu === "string" && d.gpu.trim() ? d.gpu.trim() : "—"),
      ...row(t("uptime"), fmtUptime(d.uptime)),
      ...row(t("power"), power),
      ...row(t("lan"), d.ips.length ? d.ips.join(", ") : "—"),
    ]);
    const chips = d.processes.length
      ? el("div", { className: "tp-chips" }, d.processes.map(proc => el("span", {
        className: "tp-chip", text: proc.name + " ×" + proc.count + (proc.mb !== undefined ? " · " + fmtMb(proc.mb) : ""),
        attrs: { title: proc.name + " · " + proc.count + " " + t("instances") + (proc.mb !== undefined ? " · " + fmtMb(proc.mb) : "") } })))
      : el("p", { className: "tp-note", text: t("noProcesses") });
    const warn = d.pressure === "elevated" || d.pressure === "critical" ? el("p", { className: "tp-note tp-warn", text: t("commitWarning") }) : null;
    ui.drawer.replaceChildren(...[head, grid, warn, el("small", { className: "tp-note", text: t("processes") }), chips, refresh].filter(Boolean));
  }
  // ---- Polling (visible-only, single in-flight request, graceful on older servers) ----
  function isMissingMethod(error) {
    return /unknown|not found|unsupported|no such|not implemented|method|open this screen/i.test(String(error && error.message || error || ""));
  }
  function refreshTelemetry() {
    if (!mounted || !bridge || typeof bridge.ipc !== "function") return Promise.resolve(null);
    if (inFlight) return inFlight;
    inFlight = (async () => {
      try {
        const raw = await bridge.ipc("system.telemetry", {});
        if (!mounted) return null;
        latest = normalize(raw);
        unsupported = false;
        lastError = "";
        if (latest.cpu !== undefined) history = history.concat(latest.cpu).slice(-HISTORY);
        return latest;
      } catch (error) {
        if (!mounted) return null;
        lastError = String(error && error.message || "");
        if (isMissingMethod(error)) { unsupported = true; stopPolling(); }
        return null;
      } finally {
        inFlight = null;
        if (mounted) { renderPill(); renderDrawer(); }
      }
    })();
    return inFlight;
  }
  function startPolling() {
    if (pollTimer || unsupported || !mounted || document.visibilityState === "hidden") return;
    void refreshTelemetry();
    pollTimer = setInterval(() => { void refreshTelemetry(); }, POLL_MS);
  }
  function stopPolling() {
    if (pollTimer) clearInterval(pollTimer);
    pollTimer = 0;
  }
  function onVisibility() {
    if (document.visibilityState === "hidden") stopPolling(); else startPolling();
  }
  // ---- Commands ----
  function go(pageId) {
    if (bridge && typeof bridge.navigate === "function") return bridge.navigate(pageId);
    const target = document.querySelector('[data-page="' + pageId + '"], [data-go="' + pageId + '"]');
    if (target) target.click();
  }
  function themeToggle() {
    if (bridge && typeof bridge.toggleTheme === "function") return bridge.toggleTheme();
    const button = document.getElementById("theme-toggle");
    if (button) button.click();
  }
  function bridgeAction(name) {
    const actions = bridge && bridge.actions;
    return actions && typeof actions[name] === "function" ? actions[name] : null;
  }
  // Prefer an explicit bridge action; otherwise open the page and press the matching on-page control.
  async function pageControl(pageId, actionName, selector, requireControl) {
    const action = bridgeAction(actionName);
    if (action) return action();
    await go(pageId);
    await new Promise(resolve => setTimeout(resolve, 60));
    const control = document.querySelector(selector);
    if (control && !control.disabled) { control.click(); return; }
    if (requireControl) notify(t("actionUnavailable"));
  }
  async function runWorkflow() {
    const action = bridgeAction("runWorkflow");
    if (action) return action();
    await go("acp");
    await new Promise(resolve => setTimeout(resolve, 60));
    const form = document.getElementById("workflow-form");
    const task = document.getElementById("workflow-task");
    if (!form || !task) { notify(t("actionUnavailable")); return; }
    if (!task.value.trim()) { task.focus(); return; }
    if (typeof form.requestSubmit === "function") form.requestSubmit(); else form.dispatchEvent(new Event("submit", { cancelable: true, bubbles: true }));
  }
  async function refreshCatalog() {
    const action = bridgeAction("refreshModels");
    if (action) return action();
    if (!bridge || typeof bridge.ipc !== "function") { notify(t("catalogFailed")); return; }
    try {
      const catalog = await bridge.ipc("model.catalog", {}, 75000);
      const groups = catalog && catalog.groups && typeof catalog.groups === "object" ? Object.values(catalog.groups) : [];
      const count = groups.reduce((sum, models) => sum + (Array.isArray(models) ? models.filter(model => model && typeof model.id === "string" && model.id.trim()).length : 0), 0);
      notify(groups.length ? t("catalogRefreshed", { n: count }) : t("catalogFailed"));
    } catch (_) { notify(t("catalogFailed")); }
  }
  function changeLanguage(code) {
    if (bridge && typeof bridge.setLanguage === "function") bridge.setLanguage(code);
    setLanguage(code);
  }
  function commands() {
    const nav = [["connect", "goConnect"], ["chat", "goChat"], ["acp", "goAcp"], ["lab", "goLab"], ["assistant", "goAssistant"], ["appearance", "goAppearance"]]
      .map(([pageId, key], index) => ({ id: "nav." + pageId, group: "groupNavigation", key, hint: "Alt+" + (index + 1), keywords: pageId, run: () => go(pageId) }));
    return nav.concat([
      { id: "ai.run", group: "groupAi", key: "runWorkflow", keywords: "acp run execute workflow", run: runWorkflow },
      { id: "ai.add-step", group: "groupAi", key: "addStep", keywords: "acp node step add", run: () => pageControl("acp", "addStep", "#add-node", true) },
      { id: "ai.reset", group: "groupAi", key: "resetWorkflow", keywords: "acp rollback reset", run: () => pageControl("acp", "resetWorkflow", "#workflow-rollback", true) },
      { id: "ai.arena", group: "groupAi", key: "openArena", keywords: "lab arena compare", run: () => (bridgeAction("openArena") || (() => go("lab")))() },
      { id: "ai.radar", group: "groupAi", key: "scanRadar", keywords: "lab git radar scan", run: () => pageControl("lab", "scanGitRadar", "#radar-scan, #git-radar-scan, [data-radar-scan]", false) },
      { id: "models.refresh", group: "groupModels", key: "refreshCatalog", keywords: "model cli catalog refresh", run: refreshCatalog },
      { id: "system.hud", group: "groupSystem", key: "toggleHud", keywords: "hud hardware telemetry drawer", run: () => toggleDrawer() },
      { id: "system.telemetry", group: "groupSystem", key: "refreshTelemetry", keywords: "hud telemetry commit refresh", run: () => refreshTelemetry() },
      { id: "system.theme", group: "groupSystem", key: "toggleTheme", hint: MOD + "+Shift+L", keywords: "theme dark light", run: themeToggle },
      { id: "system.shortcuts", group: "groupSystem", key: "showShortcuts", hint: "?", keywords: "keyboard shortcuts help", run: () => openShortcuts() },
    ], LANGS.map(code => ({
      id: "lang." + code, group: "groupLanguage", key: "switchLanguage", vars: { name: code.toUpperCase() + " · " + LANGUAGE_NAMES[code] },
      keywords: "language " + code + " " + LANGUAGE_NAMES[code], run: () => changeLanguage(code),
    })));
  }
  // ---- Search ----
  function fold(text) {
    return String(text || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "d").toLowerCase();
  }
  function score(haystack, query) {
    if (!query) return 1;
    const index = haystack.indexOf(query);
    if (index === 0) return 1000 - haystack.length;
    if (index > 0) return 700 - index - (/[\s/&·:]/.test(haystack[index - 1]) ? 0 : 50);
    let position = -1, gaps = 0;
    for (const char of query) {
      if (char === " ") continue;
      const next = haystack.indexOf(char, position + 1);
      if (next < 0) return 0;
      gaps += next - position - 1;
      position = next;
    }
    return Math.max(1, 300 - gaps);
  }
  function searchItems(query) {
    const needle = fold(query).trim().replace(/\s+/g, " ");
    return commands().map((command, order) => {
      const label = t(command.key, command.vars);
      const english = STRINGS[command.key][0].split("{name}").join(command.vars ? command.vars.name : "");
      const local = score(fold(label), needle);
      const extra = score(fold(t(command.group) + " " + command.keywords), needle);
      const best = Math.max(local ? local + 50 : 0, score(fold(english), needle), extra ? Math.max(1, extra - 100) : 0);
      return { id: command.id, label, group: t(command.group), groupKey: command.group, hint: command.hint || "", score: best, order, run: command.run };
    }).filter(item => item.score > 0)
      .sort((a, b) => (needle ? b.score - a.score : 0) || a.order - b.order);
  }
  // ---- Dialogs ----
  function showDialog(dialog) {
    if (dialog.open) return;
    try { if (typeof dialog.showModal === "function") { dialog.showModal(); return; } } catch (_) { /* fall through to attribute */ }
    dialog.setAttribute("open", "");
  }
  function hideDialog(dialog) {
    if (!dialog || !dialog.open) return;
    if (typeof dialog.close === "function") dialog.close(); else dialog.removeAttribute("open");
  }
  function buildDialogs() {
    ui.input = el("input", { id: "tp-cmdk-input", attrs: { type: "text", role: "combobox", "aria-expanded": "true", "aria-controls": "tp-cmdk-list", "aria-autocomplete": "list", autocomplete: "off", spellcheck: "false" } });
    ui.list = el("ul", { id: "tp-cmdk-list", attrs: { role: "listbox" } });
    ui.foot = el("div", { className: "tp-cmdk-foot" });
    ui.palette = el("dialog", { id: "tp-cmdk-dialog" }, [ui.input, ui.list, ui.foot]);
    ui.scTitle = el("h2", { id: "tp-shortcuts-title" });
    ui.scClose = el("button", { text: "×", attrs: { type: "button" } });
    ui.scList = el("dl", { className: "tp-sc-list" });
    ui.shortcuts = el("dialog", { id: "tp-shortcuts-dialog", attrs: { "aria-labelledby": "tp-shortcuts-title" } },
      [el("header", { className: "spread" }, [ui.scTitle, ui.scClose]), ui.scList]);
    document.body.append(ui.palette, ui.shortcuts);
    listen(ui.input, "input", () => { activeIndex = 0; renderList(); });
    listen(ui.input, "keydown", onPaletteKey);
    listen(ui.scClose, "click", () => hideDialog(ui.shortcuts));
    for (const dialog of [ui.palette, ui.shortcuts]) {
      listen(dialog, "click", event => { if (event.target === dialog) hideDialog(dialog); });
    }
    listen(ui.list, "click", event => {
      const option = event.target.closest(".tp-cmdk-item");
      if (option) execute(Number(option.dataset.index));
    });
    listen(ui.list, "mousemove", event => {
      const option = event.target.closest(".tp-cmdk-item");
      if (option && Number(option.dataset.index) !== activeIndex) { activeIndex = Number(option.dataset.index); highlight(); }
    });
  }
  function renderList() {
    const ranked = searchItems(ui.input.value);
    const groupOrder = [];
    for (const item of ranked) if (!groupOrder.includes(item.groupKey)) groupOrder.push(item.groupKey);
    filtered = groupOrder.flatMap(group => ranked.filter(item => item.groupKey === group));
    activeIndex = Math.min(activeIndex, Math.max(0, filtered.length - 1));
    const nodes = [];
    let group = "";
    filtered.forEach((item, index) => {
      if (item.groupKey !== group) {
        group = item.groupKey;
        nodes.push(el("li", { className: "tp-cmdk-group", text: item.group, attrs: { role: "presentation" } }));
      }
      const option = el("li", { id: "tp-cmdk-opt-" + index, className: "tp-cmdk-item", attrs: { role: "option", "aria-selected": "false" } },
        [el("span", { text: item.label }), item.hint ? el("span", { className: "tp-kbd", text: item.hint }) : null]);
      option.dataset.index = String(index);
      nodes.push(option);
    });
    if (!filtered.length) nodes.push(el("li", { className: "tp-cmdk-empty", text: t("noResults"), attrs: { role: "presentation" } }));
    ui.list.replaceChildren(...nodes);
    highlight();
  }
  function highlight() {
    let active = null;
    ui.list.querySelectorAll(".tp-cmdk-item").forEach(node => {
      const on = Number(node.dataset.index) === activeIndex;
      node.setAttribute("aria-selected", String(on));
      if (on) active = node;
    });
    if (active) { ui.input.setAttribute("aria-activedescendant", active.id); active.scrollIntoView({ block: "nearest" }); }
    else ui.input.removeAttribute("aria-activedescendant");
  }
  function onPaletteKey(event) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!filtered.length) return;
      activeIndex = (activeIndex + (event.key === "ArrowDown" ? 1 : -1) + filtered.length) % filtered.length;
      highlight();
    } else if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      execute(activeIndex);
    }
  }
  async function execute(index) {
    const item = filtered[index];
    if (!item) return;
    closePalette();
    try { await item.run(); } catch (error) { notify(String(error && error.message || error)); }
  }
  function openPalette(query) {
    if (!mounted || !ui.palette) return;
    hideDialog(ui.shortcuts);
    toggleDrawer(false);
    ui.input.value = typeof query === "string" ? query : "";
    ui.input.placeholder = t("paletteSearch");
    ui.input.setAttribute("aria-label", t("paletteLabel"));
    ui.palette.setAttribute("aria-label", t("paletteLabel"));
    ui.foot.textContent = t("paletteHint");
    activeIndex = 0;
    renderList();
    showDialog(ui.palette);
    ui.input.focus();
  }
  function closePalette() { hideDialog(ui.palette); }
  function renderShortcuts() {
    if (!ui.scList) return;
    const keys = (...combo) => el("dt", {}, combo.map(text => el("kbd", { className: "tp-kbd", text })));
    const rows = [
      [keys(MOD + "+K"), "scOpenPalette"],
      [keys("Alt+1", "…", "Alt+6"), "scJump"],
      [keys(MOD + "+Shift+L"), "scTheme"],
      [keys("?"), "scShortcuts"],
      [keys("↑", "↓", "Enter"), "scNavigate"],
      [keys("Esc"), "scClose"],
    ];
    ui.scTitle.textContent = t("shortcutsTitle");
    ui.scClose.setAttribute("aria-label", t("close"));
    ui.scList.replaceChildren(...rows.flatMap(([term, key]) => [term, el("dd", { text: t(key) })]));
  }
  function openShortcuts() {
    if (!mounted || !ui.shortcuts) return;
    closePalette();
    renderShortcuts();
    showDialog(ui.shortcuts);
    ui.scClose.focus();
  }

  // ---- Global keyboard ----
  function isTextTarget(target) {
    if (!target || target.nodeType !== 1) return false;
    if (target.isContentEditable) return true;
    const tag = target.tagName;
    if (tag === "TEXTAREA" || tag === "SELECT") return true;
    return tag === "INPUT" && !/^(checkbox|radio|button|submit|reset|range|color|file|image)$/i.test(target.type || "");
  }
  function onKeydown(event) {
    if (!mounted || !ui.palette) return;
    const mod = IS_MAC ? event.metaKey : event.ctrlKey;
    const ownDialogOpen = ui.palette.open || ui.shortcuts.open;
    const foreignDialog = document.querySelector("dialog[open]:not(#tp-cmdk-dialog):not(#tp-shortcuts-dialog)");
    if (mod && !event.shiftKey && !event.altKey && (event.code === "KeyK" || String(event.key).toLowerCase() === "k")) {
      if (foreignDialog) return;
      event.preventDefault();
      if (ui.palette.open) closePalette(); else openPalette();
      return;
    }
    if (event.key === "Escape") {
      if (ui.palette.open || ui.shortcuts.open) { event.preventDefault(); closePalette(); hideDialog(ui.shortcuts); return; }
      if (ui.drawer && !ui.drawer.hidden && !foreignDialog) { toggleDrawer(false); ui.pill.focus(); }
      return;
    }
    if (foreignDialog || ownDialogOpen || event.isComposing || isTextTarget(event.target)) return;
    if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey && /^Digit[1-6]$/.test(event.code)) {
      event.preventDefault();
      void go(PAGES[Number(event.code.slice(5)) - 1]);
    } else if (mod && event.shiftKey && !event.altKey && event.code === "KeyL") {
      event.preventDefault();
      themeToggle();
    } else if (event.key === "?" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      openShortcuts();
    }
  }
  // ---- Lifecycle ----
  function setLanguage(code) {
    lang = normalizeLang(code);
    if (!mounted) return lang;
    renderPill();
    renderDrawer();
    renderShortcuts();
    if (ui.palette && ui.palette.open) openPalette(ui.input.value);
    return lang;
  }
  function destroy() {
    stopPolling();
    mounted = false;
    while (cleanups.length) { try { cleanups.pop()(); } catch (_) { /* already detached */ } }
    if (langObserver) { langObserver.disconnect(); langObserver = null; }
    for (const node of [ui.wrap, ui.drawer, ui.palette, ui.shortcuts, ui.style]) if (node && node.parentNode) node.remove();
    for (const key of Object.keys(ui)) delete ui[key];
    inFlight = null;
    latest = null;
    history = [];
    unsupported = false;
  }
  function mount(options) {
    if (mounted) destroy();
    bridge = options || {};
    mounted = true;
    lang = normalizeLang(appState().lang || document.documentElement.lang);
    ui.style = el("style", { id: "tp-hud-style", text: CSS });
    document.head.append(ui.style);
    buildHud();
    buildDialogs();
    renderPill();
    renderShortcuts();
    listen(document, "keydown", onKeydown, true);
    listen(document, "visibilitychange", onVisibility);
    if (typeof MutationObserver === "function") {
      langObserver = new MutationObserver(() => {
        const next = normalizeLang(document.documentElement.lang);
        if (next !== lang) setLanguage(next);
      });
      langObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["lang"] });
    }
    startPolling();
    return window.TetherHudPalette;
  }

  window.TetherHudPalette = Object.freeze({
    mount,
    destroy,
    refreshTelemetry,
    openPalette,
    closePalette,
    openShortcuts,
    setLanguage,
    searchItems: query => searchItems(query).map(({ id, label, group, hint, score: rank }) => ({ id, label, group, hint, score: rank })),
    toggleDrawer,
    get telemetry() { return latest; },
    _strings: STRINGS,
    _languages: LANGS,
  });
})();
