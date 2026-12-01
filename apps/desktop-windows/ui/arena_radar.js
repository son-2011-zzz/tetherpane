/* TetherPane Mission Lab: AI Arena, Git & Workspace Radar, Smart Blueprints & History.
   Mounted by app.js on #lab via window.TetherArenaRadar.mount(bridge). All untrusted text
   (model output, git subjects, authors, file paths, template names) is rendered with textContent. */
(() => {
  "use strict";
  const LANGS = ["en","vi","fr","de","ja","ko","zh"];
  const LOCALES = {en:"en-US",vi:"vi-VN",fr:"fr-FR",de:"de-DE",ja:"ja-JP",ko:"ko-KR",zh:"zh-CN"};
  const LANGUAGE_NAMES = {en:"English",vi:"Tiếng Việt",fr:"Français",de:"Deutsch",ja:"日本語",ko:"한국어",zh:"简体中文"};
  // key|en|vi|fr|de|ja|ko|zh
  const TABLE = `
title|Mission Lab|Phòng thí nghiệm nhiệm vụ|Labo de mission|Missionslabor|ミッションラボ|미션 랩|任务实验室
subtitle|Race real models, scan your repo and launch ACP blueprints.|Cho các mô hình thật đua nhau, quét kho mã và chạy blueprint ACP.|Faites s’affronter de vrais modèles, analysez votre dépôt et lancez des blueprints ACP.|Lassen Sie echte Modelle gegeneinander antreten, scannen Sie Ihr Repo und starten Sie ACP-Blueprints.|実モデルを競わせ、リポジトリをスキャンし、ACP ブループリントを起動します。|실제 모델을 경쟁시키고, 저장소를 스캔하고, ACP 블루프린트를 실행하세요.|让真实模型同台竞技、扫描仓库并启动 ACP 蓝图。
tabArena|AI Arena|Đấu trường AI|Arène IA|KI-Arena|AI アリーナ|AI 아레나|AI 竞技场
tabRadar|Git & Workspace Radar|Radar Git & Workspace|Radar Git & espace de travail|Git- & Workspace-Radar|Git & ワークスペース レーダー|Git & 워크스페이스 레이더|Git 与工作区雷达
tabBlueprints|Smart Blueprints & History|Blueprint thông minh & Lịch sử|Blueprints intelligents & historique|Smarte Blueprints & Verlauf|スマート ブループリント & 履歴|스마트 블루프린트 & 기록|智能蓝图与历史
contestants|Contestants|Thí sinh|Concurrents|Teilnehmer|出場モデル|참가 모델|参赛模型
contestantsHint|Only models detected on this PC are listed.|Chỉ hiển thị các mô hình được phát hiện trên máy này.|Seuls les modèles détectés sur ce PC sont listés.|Nur auf diesem PC erkannte Modelle werden angezeigt.|この PC で検出されたモデルのみ表示されます。|이 PC에서 감지된 모델만 표시됩니다.|仅列出在此电脑上检测到的模型。
noModels|No real CLI or model detected yet.|Chưa phát hiện CLI/model thật nào.|Aucun CLI ni modèle réel détecté pour l’instant.|Noch keine echte CLI und kein Modell erkannt.|実際の CLI やモデルはまだ検出されていません。|아직 실제 CLI나 모델이 감지되지 않았습니다.|尚未检测到任何真实的 CLI 或模型。
noModelsHint|Install or sign in to a coding CLI, or start a local model server, then rescan.|Hãy cài đặt hoặc đăng nhập một CLI lập trình, hoặc bật máy chủ mô hình cục bộ, rồi quét lại.|Installez un CLI de code ou connectez-vous, ou démarrez un serveur de modèles local, puis relancez l’analyse.|Installieren Sie eine Coding-CLI oder melden Sie sich an, oder starten Sie einen lokalen Modellserver, und scannen Sie dann erneut.|コーディング CLI をインストールまたはサインインするか、ローカル モデル サーバーを起動してから再スキャンしてください。|코딩 CLI를 설치하거나 로그인하거나 로컬 모델 서버를 시작한 다음 다시 스캔하세요.|请安装或登录编码 CLI，或启动本地模型服务器，然后重新扫描。
rescan|Rescan models|Quét lại mô hình|Réanalyser les modèles|Modelle neu scannen|モデルを再スキャン|모델 다시 스캔|重新扫描模型
selected|{n} selected|Đã chọn {n}|{n} sélectionné(s)|{n} ausgewählt|{n} 件選択|{n}개 선택됨|已选 {n} 个
prompt|Battle prompt|Đề bài thi đấu|Consigne du duel|Battle-Prompt|対戦プロンプト|대결 프롬프트|对战提示词
promptPh|Describe the task every contestant should solve…|Mô tả nhiệm vụ mà mọi thí sinh cần giải…|Décrivez la tâche que chaque concurrent doit résoudre…|Beschreiben Sie die Aufgabe, die jeder Teilnehmer lösen soll…|すべての出場モデルが解くタスクを入力…|모든 참가 모델이 해결할 작업을 설명하세요…|描述每个参赛模型需要完成的任务…
judge|AI judge|Giám khảo AI|Juge IA|KI-Schiedsrichter|AI 審査員|AI 심사위원|AI 评委
judgeNone|None|Không|Aucun|Keiner|なし|없음|无
judgeAuto|Auto|Tự động|Auto|Automatisch|自動|자동|自动
run|Launch Battle|Đấu song song|Lancer le duel|Battle starten|対戦開始|대결 시작|开始对战
running|Racing…|Đang đua…|Course en cours…|Rennen läuft…|対戦中…|경주 중…|比拼中…
needPrompt|Enter a prompt first.|Hãy nhập đề bài trước.|Saisissez d’abord une consigne.|Geben Sie zuerst einen Prompt ein.|先にプロンプトを入力してください。|먼저 프롬프트를 입력하세요.|请先输入提示词。
needModels|Pick at least {n} contestants.|Hãy chọn ít nhất {n} thí sinh.|Choisissez au moins {n} concurrent(s).|Wählen Sie mindestens {n} Teilnehmer.|出場モデルを {n} 件以上選んでください。|참가 모델을 {n}개 이상 선택하세요.|请至少选择 {n} 个参赛模型。
gridEmpty|Results race in here side by side.|Kết quả sẽ hiển thị song song tại đây.|Les résultats s’affichent ici côte à côte.|Die Ergebnisse erscheinen hier nebeneinander.|結果はここに並んで表示されます。|결과가 여기에 나란히 표시됩니다.|结果将在此并排显示。
elapsed|Elapsed|Đã chạy|Écoulé|Vergangen|経過|경과|已用时
wall|Wall time|Tổng thời gian|Temps total|Gesamtzeit|総時間|전체 시간|总耗时
duration|Model time|Thời gian mô hình|Temps du modèle|Modellzeit|モデル時間|모델 시간|模型耗时
tokens|Tokens|Token|Jetons|Tokens|トークン|토큰|Token
speed|Speed|Tốc độ|Vitesse|Tempo|速度|속도|速度
fastest|Fastest|Nhanh nhất|Le plus rapide|Am schnellsten|最速|가장 빠름|最快
winner|Winner|Chiến thắng|Gagnant|Gewinner|勝者|우승|胜者
failed|Failed|Thất bại|Échec|Fehlgeschlagen|失敗|실패|失败
noOutput|No output.|Không có đầu ra.|Aucune sortie.|Keine Ausgabe.|出力なし。|출력이 없습니다.|无输出。
copy|Copy|Sao chép|Copier|Kopieren|コピー|복사|复制
copied|Copied to clipboard.|Đã sao chép vào bộ nhớ tạm.|Copié dans le presse-papiers.|In die Zwischenablage kopiert.|クリップボードにコピーしました。|클립보드에 복사했습니다.|已复制到剪贴板。
toChat|Send to Chat|Ném sang Chat|Envoyer au chat|An Chat senden|チャットへ送る|채팅으로 보내기|发送到聊天
verdict|Judge verdict|Phán quyết của giám khảo|Verdict du juge|Urteil des Schiedsrichters|審査結果|심사 결과|评委裁决
history|Battle history|Lịch sử thi đấu|Historique des duels|Battle-Verlauf|対戦履歴|대결 기록|对战历史
historyEmpty|No battles yet.|Chưa có trận đấu nào.|Aucun duel pour l’instant.|Noch keine Battles.|まだ対戦はありません。|아직 대결이 없습니다.|暂无对战。
clear|Clear|Xóa|Effacer|Leeren|消去|지우기|清除
cleared|History cleared.|Đã xóa lịch sử.|Historique effacé.|Verlauf gelöscht.|履歴を消去しました。|기록을 지웠습니다.|历史已清除。
refresh|Refresh|Làm mới|Actualiser|Aktualisieren|更新|새로 고침|刷新
loading|Loading…|Đang tải…|Chargement…|Wird geladen…|読み込み中…|불러오는 중…|加载中…
unavailable|This feature is not available in the installed backend yet.|Phiên bản backend hiện tại chưa hỗ trợ tính năng này.|Cette fonctionnalité n’est pas encore disponible dans le moteur installé.|Diese Funktion ist in der installierten Engine noch nicht verfügbar.|インストール済みのエンジンではこの機能はまだ利用できません。|설치된 엔진에서는 아직 이 기능을 사용할 수 없습니다.|已安装的后端暂不支持此功能。
errorPrefix|Error|Lỗi|Erreur|Fehler|エラー|오류|错误
scanning|Scanning repository…|Đang quét kho mã…|Analyse du dépôt…|Repository wird gescannt…|リポジトリをスキャン中…|저장소 스캔 중…|正在扫描仓库…
noRepo|No Git repository found in this workspace.|Không tìm thấy kho Git trong workspace này.|Aucun dépôt Git trouvé dans cet espace de travail.|In diesem Workspace wurde kein Git-Repository gefunden.|このワークスペースに Git リポジトリが見つかりません。|이 워크스페이스에서 Git 저장소를 찾을 수 없습니다.|此工作区中未找到 Git 仓库。
defaultWorkspace|Default workspace|Workspace mặc định|Espace de travail par défaut|Standard-Workspace|既定のワークスペース|기본 워크스페이스|默认工作区
branch|Branch|Nhánh|Branche|Branch|ブランチ|브랜치|分支
detached|Detached HEAD|HEAD tách rời|HEAD détachée|Losgelöster HEAD|デタッチされた HEAD|분리된 HEAD|游离 HEAD
sync|Ahead / behind|Đi trước / đi sau|En avance / en retard|Voraus / zurück|先行 / 遅れ|앞섬 / 뒤처짐|领先 / 落后
noUpstream|No upstream branch|Chưa có nhánh upstream|Aucune branche amont|Kein Upstream-Branch|上流ブランチなし|업스트림 브랜치 없음|无上游分支
modified|Modified|Đã sửa|Modifiés|Geändert|変更|수정됨|已修改
untracked|Untracked|Chưa theo dõi|Non suivis|Nicht verfolgt|未追跡|추적 안 됨|未跟踪
added|Added|Đã thêm|Ajoutés|Hinzugefügt|追加|추가됨|已添加
deleted|Deleted|Đã xóa|Supprimés|Gelöscht|削除|삭제됨|已删除
renamed|Renamed|Đổi tên|Renommés|Umbenannt|名前変更|이름 변경됨|已重命名
lines|Lines changed|Dòng thay đổi|Lignes modifiées|Geänderte Zeilen|変更行数|변경된 줄|变更行数
techStack|Tech stack|Công nghệ|Pile technique|Tech-Stack|技術スタック|기술 스택|技术栈
dirtyFiles|Changed files|Tệp đã thay đổi|Fichiers modifiés|Geänderte Dateien|変更されたファイル|변경된 파일|已更改文件
cleanTree|Working tree is clean.|Cây làm việc sạch sẽ.|L’arbre de travail est propre.|Der Arbeitsbaum ist sauber.|作業ツリーはクリーンです。|작업 트리가 깨끗합니다.|工作区干净。
file|File|Tệp|Fichier|Datei|ファイル|파일|文件
status|Status|Trạng thái|Statut|Status|状態|상태|状态
changes|Changes|Thay đổi|Modifications|Änderungen|変更量|변경|变更
commits|Last 10 commits|10 commit gần nhất|10 derniers commits|Letzte 10 Commits|直近 10 件のコミット|최근 커밋 10개|最近 10 次提交
noCommits|No commits yet.|Chưa có commit nào.|Aucun commit pour l’instant.|Noch keine Commits.|まだコミットはありません。|아직 커밋이 없습니다.|暂无提交。
sendChat|Analyze diff with Chat AI|Phân tích Diff bằng Chat AI|Analyser le diff avec le chat IA|Diff mit Chat-KI analysieren|チャット AI で差分を分析|채팅 AI로 Diff 분석|用聊天 AI 分析 Diff
sendAcp|Create diff review pipeline in ACP|Tạo Pipeline Review Diff trong ACP|Créer un pipeline de revue du diff dans ACP|Diff-Review-Pipeline in ACP erstellen|ACP で差分レビュー パイプラインを作成|ACP에서 Diff 리뷰 파이프라인 만들기|在 ACP 中创建 Diff 审查流水线
noDiff|There is no diff to analyze.|Không có diff nào để phân tích.|Aucun diff à analyser.|Kein Diff zum Analysieren vorhanden.|分析する差分がありません。|분석할 Diff가 없습니다.|没有可分析的 Diff。
pipelineName|Diff Review Pipeline|Pipeline Review Diff|Pipeline de revue du diff|Diff-Review-Pipeline|差分レビュー パイプライン|Diff 리뷰 파이프라인|Diff 审查流水线
step1|1. Map the changes|1. Tóm tắt thay đổi|1. Cartographier les changements|1. Änderungen erfassen|1. 変更を把握|1. 변경 사항 파악|1. 梳理变更
step2|2. Hunt bugs & risks|2. Tìm lỗi & rủi ro|2. Traquer bugs et risques|2. Fehler & Risiken finden|2. バグとリスクを探す|2. 버그와 위험 찾기|2. 排查缺陷与风险
step3|3. Review verdict|3. Kết luận review|3. Verdict de revue|3. Review-Urteil|3. レビュー結論|3. 리뷰 결론|3. 审查结论
loaded|Loaded into ACP.|Đã nạp vào ACP.|Chargé dans ACP.|In ACP geladen.|ACP に読み込みました。|ACP에 불러왔습니다.|已载入 ACP。
blueprints|Blueprint gallery|Thư viện blueprint|Galerie de blueprints|Blueprint-Galerie|ブループリント ギャラリー|블루프린트 갤러리|蓝图库
blueprintsEmpty|No blueprints match your installed models yet.|Chưa có blueprint nào phù hợp với các mô hình đã cài.|Aucun blueprint ne correspond encore à vos modèles installés.|Noch keine Blueprints passend zu Ihren installierten Modellen.|インストール済みモデルに合うブループリントはまだありません。|설치된 모델에 맞는 블루프린트가 아직 없습니다.|暂无与已安装模型匹配的蓝图。
loadAcp|Load into ACP|Nạp vào ACP|Charger dans ACP|In ACP laden|ACP に読み込む|ACP에 불러오기|载入 ACP
stepsCount|{n} steps|{n} bước|{n} étapes|{n} Schritte|{n} ステップ|{n}단계|{n} 个步骤
runHistory|ACP run history|Lịch sử chạy ACP|Historique des exécutions ACP|ACP-Ausführungsverlauf|ACP 実行履歴|ACP 실행 기록|ACP 运行历史
runHistoryEmpty|No ACP runs yet.|Chưa có lần chạy ACP nào.|Aucune exécution ACP pour l’instant.|Noch keine ACP-Ausführungen.|まだ ACP の実行はありません。|아직 ACP 실행 기록이 없습니다.|暂无 ACP 运行记录。
exportMd|Copy Markdown|Sao chép Markdown|Copier en Markdown|Als Markdown kopieren|Markdown をコピー|Markdown 복사|复制 Markdown
started|Started|Bắt đầu|Début|Gestartet|開始|시작|开始
task|Task|Nhiệm vụ|Tâche|Aufgabe|タスク|작업|任务
output|Output|Đầu ra|Sortie|Ausgabe|出力|출력|输出
`;
  const I18N = Object.fromEntries(LANGS.map(code => [code,{}]));
  for (const line of TABLE.trim().split("\n")) {
    const [key,...values] = line.split("|");
    LANGS.forEach((code,index) => { I18N[code][key.trim()] = (values[index] ?? "").trim(); });
  }

  const TABS = [["arena","tabArena"],["radar","tabRadar"],["blueprints","tabBlueprints"]];
  const BAD_ID = /^(auto|_custom|_mixed|undefined|null)$/i;
  const MISSING = /^(?:unknown|unsupported|unrecognized) (?:IPC |assistant )?(?:method|action)\b|^method (?:not found|not implemented)\b/i;
  const FILE_STATES = [["untracked",/^\?\?|untracked/i],["added",/^A|added|new/i],["deleted",/^D|deleted|removed/i],["renamed",/^R|renamed|moved/i]];
  let bridge = null;
  let host = null;
  let lang = "en";
  let activeTab = "arena";
  let raceTimer = 0;
  const data = {
    models:[],selected:new Set(),touched:false,catalogRaw:undefined,judge:"none",arena:null,arenaError:"",
    history:null,historyError:"",radar:null,radarError:"",templates:null,templatesError:"",runs:null,runsError:""
  };
  const busy = {arena:false,history:false,radar:false,bp:false};
  const loaded = {radar:false,bp:false};

  const STYLE = `
.tp-lab{--lab-glow:color-mix(in srgb,var(--accent) 42%,transparent);--lab-mint-glow:color-mix(in srgb,var(--mint) 28%,transparent);display:grid;gap:1rem;padding:1.25rem 1.5rem 2.5rem;max-height:100%;overflow:auto;align-content:start}
.tp-lab-hero{position:relative;display:grid;gap:.3rem;padding:1.1rem 1.3rem;border:1px solid var(--line);border-radius:16px;overflow:hidden;background:linear-gradient(135deg,color-mix(in srgb,var(--accent) 14%,var(--card)),var(--card) 48%,color-mix(in srgb,var(--mint) 12%,var(--card)))}
.tp-lab-hero::after{content:"";position:absolute;inset:0;pointer-events:none;background:repeating-linear-gradient(0deg,transparent 0 3px,color-mix(in srgb,var(--text) 3%,transparent) 3px 4px)}
.tp-lab-tabs{display:flex;gap:.45rem;flex-wrap:wrap}
.tp-lab-tabs button{border-radius:999px}
.tp-lab-tabs button[aria-selected=true]{background:var(--accent);color:var(--ink);border-color:var(--accent);box-shadow:0 0 18px var(--lab-glow)}
.tp-lab-panel{display:grid;gap:1rem;min-width:0}
.tp-lab-card{display:grid;gap:.7rem;min-width:0;padding:1rem;border:1px solid var(--line);border-radius:14px;background:var(--card)}
.tp-lab-head{display:flex;align-items:center;justify-content:space-between;gap:.6rem;flex-wrap:wrap}
.tp-lab-head>div:first-child{display:grid;gap:.15rem}
.tp-lab-row{display:flex;gap:.5rem;flex-wrap:wrap;align-items:center;min-width:0}
.tp-lab-mono{font-family:ui-monospace,"Cascadia Code",Consolas,monospace}
.tp-lab-pill{display:inline-flex;align-items:center;gap:.45rem;margin:0;padding:.38rem .75rem;border:1px solid var(--line);border-radius:999px;background:var(--panel);font:600 .82rem/1.2 ui-monospace,"Cascadia Code",Consolas,monospace;cursor:pointer}
.tp-lab-pill:has(input:checked){border-color:var(--accent);box-shadow:0 0 0 1px var(--accent) inset,0 0 14px var(--lab-glow)}
.tp-lab-chip{display:inline-block;max-width:100%;padding:.14rem .55rem;border:1px solid var(--blue-line);border-radius:999px;background:var(--blue-bg);font-size:.76rem;font-weight:600;overflow-wrap:anywhere}
.tp-lab-form{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:.6rem;align-items:end}
.tp-lab-form label{margin:0}
.tp-lab-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(290px,1fr));gap:.8rem}
.tp-lab-racer{position:relative;display:grid;gap:.6rem;align-content:start;min-width:0;padding:.9rem;border:1px solid var(--line);border-radius:14px;background:var(--panel);transition:box-shadow .3s,border-color .3s}
.tp-lab-racer.is-racing{border-color:var(--mint-line)}
.tp-lab-racer.is-fastest{border-color:var(--mint-line);box-shadow:0 0 22px var(--lab-mint-glow)}
.tp-lab-racer.is-winner{border-color:var(--accent);box-shadow:0 0 0 1px var(--accent) inset,0 0 28px var(--lab-glow)}
.tp-lab-racer.is-failed{border-color:var(--danger)}
.tp-lab-pulse{display:inline-block;width:.6rem;height:.6rem;border-radius:50%;background:var(--mint);animation:tp-lab-pulse 1.2s infinite}
@keyframes tp-lab-pulse{0%{box-shadow:0 0 0 0 color-mix(in srgb,var(--mint) 70%,transparent)}100%{box-shadow:0 0 0 .7rem transparent}}
.tp-lab-scan{height:3px;border-radius:3px;background:linear-gradient(90deg,transparent,var(--mint),transparent) no-repeat;background-size:40% 100%;animation:tp-lab-scan 1.4s linear infinite}
@keyframes tp-lab-scan{from{background-position:-40% 0}to{background-position:140% 0}}
.tp-lab-scanning{display:grid;gap:.4rem}
.tp-lab-stats{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:.4rem}
.tp-lab-stat{min-width:0;padding:.35rem .5rem;border:1px solid var(--line);border-radius:10px;background:var(--card)}
.tp-lab-stat small{display:block;font-size:.68rem;letter-spacing:.06em;text-transform:uppercase}
.tp-lab-stat b{font:700 .92rem ui-monospace,"Cascadia Code",Consolas,monospace;overflow-wrap:anywhere}
.tp-lab-out{max-height:22rem;margin:0;padding:.65rem;overflow:auto;border:1px solid var(--line);border-radius:10px;background:var(--card);white-space:pre-wrap;overflow-wrap:anywhere;font:.82rem/1.5 ui-monospace,"Cascadia Code",Consolas,monospace}
.tp-lab-badge{padding:.12rem .5rem;border-radius:999px;font-size:.7rem;font-weight:700;letter-spacing:.05em;text-transform:uppercase}
.tp-lab-badge.fast{border:1px solid var(--mint-line);background:var(--mint-bg);color:var(--mint)}
.tp-lab-badge.win{background:var(--accent);color:var(--ink);box-shadow:0 0 12px var(--lab-glow)}
.tp-lab-badge.fail{border:1px solid var(--danger);color:var(--danger)}
.tp-lab-hud{display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:.6rem}
.tp-lab-tile{display:grid;gap:.2rem;align-content:start;padding:.7rem .8rem}
.tp-lab-tile p{margin:0;font-size:.8rem}
.tp-lab-big{font:700 1.45rem/1.2 ui-monospace,"Cascadia Code",Consolas,monospace;letter-spacing:-.02em;overflow-wrap:anywhere}
.tp-lab-wide{grid-column:1/-1}
.tp-lab-split{display:grid;grid-template-columns:minmax(0,3fr) minmax(0,2fr);gap:1rem}
.tp-lab-table{width:100%;border-collapse:collapse;font-size:.85rem}
.tp-lab-table th,.tp-lab-table td{padding:.4rem .5rem;border-bottom:1px solid var(--line);text-align:left;vertical-align:top}
.tp-lab-table th{color:var(--quiet);font-size:.72rem;letter-spacing:.06em;text-transform:uppercase}
.tp-lab-table td:first-child{font-family:ui-monospace,"Cascadia Code",Consolas,monospace;overflow-wrap:anywhere}
.tp-lab-plus{color:var(--mint)}
.tp-lab-minus{color:var(--danger)}
.tp-lab-state-untracked,.tp-lab-state-added{border-color:var(--mint-line);background:var(--mint-bg)}
.tp-lab-state-deleted{border-color:var(--danger);background:transparent;color:var(--danger)}
.tp-lab-timeline{display:grid;gap:.6rem;margin:0;padding:0 0 0 1.1rem;border-left:2px solid var(--line);list-style:none}
.tp-lab-timeline li{position:relative;display:grid;gap:.15rem;min-width:0}
.tp-lab-timeline li::before{content:"";position:absolute;left:-1.55rem;top:.42rem;width:.62rem;height:.62rem;border-radius:50%;background:var(--accent);box-shadow:0 0 10px var(--lab-glow)}
.tp-lab-history{display:grid;gap:.45rem}
.tp-lab-hrow{display:grid;grid-template-columns:auto minmax(0,1fr) auto;gap:.7rem;align-items:center;width:100%;padding:.55rem .75rem;border:1px solid var(--line);border-radius:10px;background:var(--panel);font-weight:500;text-align:left}
.tp-lab-hrow>span{display:grid;gap:.25rem;min-width:0}
.tp-lab-empty{padding:.9rem;border:1px dashed var(--line);border-radius:12px;text-align:center}
.tp-lab-error{color:var(--danger)}
.tp-lab-primary{border-color:var(--accent);background:var(--accent);color:var(--ink)}
.tp-lab-primary:hover:not(:disabled){background:var(--accent-hover)}
.tp-lab-ok{color:var(--mint)}
.tp-lab-bad{color:var(--danger)}
@media (max-width:900px){.tp-lab-split,.tp-lab-form{grid-template-columns:1fr}.tp-lab-stats{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media (prefers-reduced-motion:reduce){.tp-lab-pulse,.tp-lab-scan{animation:none}}
`;

  function t(key,vars) {
    let text = I18N[lang]?.[key] || I18N.en[key] || key;
    for (const [name,value] of Object.entries(vars || {})) text = text.split("{" + name + "}").join(String(value));
    return text;
  }
  function el(tag,cls,text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }
  function label(tag,cls,key) {
    const node = el(tag,cls,t(key));
    node.dataset.i18n = key;
    return node;
  }
  function button(id,key,onClick,cls = "") {
    const node = label("button",cls,key);
    node.type = "button";
    if (id) node.id = id;
    node.addEventListener("click",event => {
      event.preventDefault();
      Promise.resolve().then(() => onClick(event)).catch(error => notify(describeError(error)));
    });
    return node;
  }
  const $ = id => host?.querySelector("#" + id) || null;
  const list = (value,...keys) => Array.isArray(value) ? value : keys.map(key => value?.[key]).find(Array.isArray) || [];
  function str(...values) {
    for (const value of values) {
      if (typeof value === "string" && value.trim()) return value.trim();
      if (typeof value === "number" && Number.isFinite(value)) return String(value);
    }
    return "";
  }
  function textOf(...values) {
    for (const value of values) if (typeof value === "string" && value.trim()) return value;
    return "";
  }
  function num(...values) {
    for (const value of values) {
      if (value === null || value === undefined || value === "" || typeof value === "boolean") continue;
      const n = Number(value);
      if (Number.isFinite(n)) return n;
    }
    return null;
  }
  function st() {
    try { return bridge?.state?.() || {}; } catch { return {}; }
  }
  const clip = (text,max) => text.length > max ? text.slice(0,max - 1) + "…" : text;
  function describeError(error) {
    const message = String(error?.message || error || "").trim();
    return MISSING.test(message) ? t("unavailable") : t("errorPrefix") + ": " + (message || "?");
  }
  function notify(message) {
    try { bridge?.notify?.(message); } catch { /* host toast unavailable */ }
  }
  async function call(method,params) {
    if (typeof bridge?.ipc !== "function") throw new Error("unknown method " + method);
    return bridge.ipc(method,params);
  }
  async function copy(text) {
    try { await bridge.copyText(String(text)); notify(t("copied")); } catch (error) { notify(describeError(error)); }
  }
  async function toChat(text,autoSend = false) {
    try { await bridge.openChatWithPrompt(text,autoSend); } catch (error) { notify(describeError(error)); }
  }
  async function loadGraph(graph) {
    try { await bridge.loadAcpGraph(JSON.parse(JSON.stringify(graph))); notify(t("loaded")); } catch (error) { notify(describeError(error)); }
  }
  function fmtMs(ms) {
    if (ms === null || ms === undefined) return "—";
    return ms >= 1000 ? (ms / 1000).toFixed(ms >= 10000 ? 1 : 2) + " s" : Math.round(ms) + " ms";
  }
  const fmtNum = value => value === null || value === undefined ? "—" : Number(value).toLocaleString(LOCALES[lang]);
  function fmtTime(value) {
    if (value === null || value === undefined || value === "") return "";
    const n = typeof value === "number" ? value : /^\d+(\.\d+)?$/.test(String(value)) ? Number(value) : NaN;
    const date = Number.isFinite(n) ? new Date(n < 1e12 ? n * 1000 : n) : new Date(String(value));
    if (Number.isNaN(date.getTime())) return String(value);
    return new Intl.DateTimeFormat(LOCALES[lang],{dateStyle:"medium",timeStyle:"short"}).format(date);
  }
  function fence(text,info = "") {
    const body = String(text).replace(/\s+$/,"");
    const longest = Math.max(2,...(body.match(/`+/g) || []).map(run => run.length));
    const mark = "`".repeat(Math.max(3,longest + 1));
    return mark + info + "\n" + body + "\n" + mark;
  }
  function uid() {
    const raw = globalThis.crypto?.randomUUID?.() || Date.now().toString(36) + Math.random().toString(36).slice(2);
    return "lab-" + raw.replace(/-/g,"").slice(0,12);
  }
  const replyIn = () => "Reply in " + LANGUAGE_NAMES[lang] + ".";
  const emptyNote = (text,error = false) => el("p","tp-lab-empty" + (error ? " tp-lab-error" : ""),text);
  function card(...children) { const node = el("div","tp-lab-card"); node.append(...children); return node; }
  function row(...children) { const node = el("div","tp-lab-row"); node.append(...children); return node; }
  function box(id,cls) { const node = el("div",cls); node.id = id; return node; }
  function head(title,...tools) {
    const node = el("div","tp-lab-head");
    node.append(title,row(...tools));
    return node;
  }
  function titled(key,hintKey,hintId) {
    const node = el("div");
    node.append(label("h2","",key));
    if (hintKey) node.append(label("small","",hintKey));
    if (hintId) node.append(box(hintId,"tp-lab-mono"));
    return node;
  }
  function panel(id) {
    const node = el("section","tp-lab-panel");
    node.id = "tp-tab-" + id;
    node.setAttribute("role","tabpanel");
    node.setAttribute("aria-labelledby","tp-tabbtn-" + id);
    return node;
  }
  function scanLine(key) {
    const node = el("div","tp-lab-scanning tp-lab-wide");
    node.append(el("div","tp-lab-scan"),el("small","",t(key)));
    return node;
  }
  function injectStyle() {
    if (document.getElementById("tp-lab-style")) return;
    const style = el("style","",STYLE);
    style.id = "tp-lab-style";
    document.head.append(style);
  }

  // ---- Real model catalog (no hardcoded model IDs: everything comes from discovery) ----
  function normalizeCatalog(raw) {
    const items = Array.isArray(raw) ? raw : raw?.groups && typeof raw.groups === "object"
      ? Object.entries(raw.groups).flatMap(([group,models]) => list(models).map(model => ({...model,group:model?.group || group})))
      : list(raw,"models","items");
    const seen = new Set();
    const out = [];
    for (const model of items) {
      const id = typeof model?.id === "string" ? model.id.trim() : "";
      if (!id || BAD_ID.test(id)) continue;
      if (model.reachable === false || model.installed === false || model.available === false) continue;
      const agent = str(model.agent,model.group,model.provider);
      const provider = str(model.provider,model.group,model.agent);
      const key = agent + "|" + provider + "|" + id;
      if (seen.has(key)) continue;
      seen.add(key);
      const name = str(model.label);
      out.push({key,id,agent,provider,label:name && !/^(undefined|null)$/i.test(name) ? name : id,isDefault:model.is_default === true});
    }
    return out;
  }
  const modelTag = model => (model?.agent ? model.agent + " · " : "") + (model?.id || model?.model || "—");
  function pickDefaults(models) {
    const ordered = [...models].sort((a,b) => Number(b.isDefault) - Number(a.isDefault));
    const picks = [];
    const agents = new Set();
    for (const model of ordered) {
      if (picks.length < 3 && !agents.has(model.agent)) { picks.push(model.key); agents.add(model.agent); }
    }
    for (const model of ordered) if (picks.length < 2 && !picks.includes(model.key)) picks.push(model.key);
    return picks;
  }
  function syncModels(raw) {
    if (raw !== undefined) data.catalogRaw = raw;
    const next = normalizeCatalog(data.catalogRaw ?? st().modelCatalog);
    const keys = new Set(next.map(model => model.key));
    const kept = [...data.selected].filter(key => keys.has(key));
    data.models = next;
    data.selected = new Set(kept.length || data.touched ? kept : pickDefaults(next));
    if (data.judge.startsWith("m:") && !keys.has(data.judge.slice(2))) data.judge = "none";
    renderContestants();
    renderJudge();
  }
  async function rescanModels() {
    const btn = $("tp-arena-rescan");
    if (btn) btn.disabled = true;
    try {
      const raw = await call("model.catalog",{refresh:true});
      syncModels((raw?.groups || Array.isArray(raw)) ? raw : undefined);
    } catch (error) {
      notify(describeError(error));
      syncModels();
    } finally {
      if (btn) btn.disabled = false;
    }
  }
  function preferredModels(count) {
    const chosen = data.models.filter(model => data.selected.has(model.key));
    const pool = chosen.length ? chosen : pickDefaults(data.models).map(key => data.models.find(model => model.key === key));
    return pool.filter(Boolean).slice(0,count);
  }

  // ---- Shell & tabs ----
  function build() {
    stopRace();
    const wrap = el("div","tp-lab");
    const hero = el("header","tp-lab-hero");
    hero.append(label("h1","","title"),label("p","","subtitle"));
    const tabs = el("nav","tp-lab-tabs");
    tabs.setAttribute("role","tablist");
    for (const [id,key] of TABS) {
      const tab = button("tp-tabbtn-" + id,key,() => selectTab(id));
      tab.dataset.tab = id;
      tab.setAttribute("role","tab");
      tab.setAttribute("aria-controls","tp-tab-" + id);
      tabs.append(tab);
    }
    wrap.append(hero,tabs,buildArena(),buildRadar(),buildBlueprints());
    host.replaceChildren(wrap);
    selectTab(activeTab,false);
  }
  function selectTab(id,load = true) {
    activeTab = TABS.some(([key]) => key === id) ? id : "arena";
    host.querySelectorAll("[data-tab]").forEach(tab => tab.setAttribute("aria-selected",String(tab.dataset.tab === activeTab)));
    for (const [key] of TABS) {
      const node = $("tp-tab-" + key);
      if (node) node.hidden = key !== activeTab;
    }
    if (load) void loadActive(false);
  }
  async function loadActive(force) {
    if (activeTab === "arena") return loadArenaHistory(force);
    if (activeTab === "radar" && (force || !loaded.radar)) return refreshRadar();
    if (activeTab === "blueprints" && (force || !loaded.bp)) return refreshBlueprints();
  }

  // ---- Sub-tab 1: AI Arena ----
  function buildArena() {
    const node = panel("arena");
    const pills = box("tp-arena-models","tp-lab-row");
    const count = box("tp-arena-count","tp-lab-chip");
    const picker = card(head(titled("contestants","contestantsHint"),count,button("tp-arena-rescan","rescan",rescanModels)),pills);
    const promptLabel = el("label");
    const prompt = el("textarea");
    prompt.id = "tp-arena-prompt";
    prompt.rows = 4;
    prompt.dataset.i18nPh = "promptPh";
    prompt.placeholder = t("promptPh");
    prompt.addEventListener("keydown",event => {
      if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) { event.preventDefault(); void runArena(); }
    });
    promptLabel.append(label("span","","prompt"),prompt);
    const judgeLabel = el("label");
    const judge = el("select");
    judge.id = "tp-arena-judge";
    judge.addEventListener("change",() => { data.judge = judge.value; });
    judgeLabel.append(label("span","","judge"),judge);
    const controls = el("div","tp-lab-form");
    controls.append(judgeLabel,button("tp-arena-run","run",() => runArena(),"tp-lab-primary"));
    const form = card(promptLabel,controls);
    const grid = box("tp-arena-grid","tp-lab-grid");
    grid.setAttribute("aria-live","polite");
    const verdict = box("tp-arena-judge-box","tp-lab-card");
    verdict.hidden = true;
    const history = card(head(titled("history"),button("tp-arena-history-refresh","refresh",() => loadArenaHistory(true)),
      button("tp-arena-clear","clear",clearArena)),box("tp-arena-history","tp-lab-history"));
    node.append(picker,form,grid,verdict,history);
    return node;
  }
  function renderContestants() {
    const pills = $("tp-arena-models");
    if (!pills) return;
    pills.replaceChildren();
    if (!data.models.length) {
      const note = el("div","tp-lab-empty tp-lab-wide");
      note.append(el("strong","",t("noModels")),el("p","",t("noModelsHint")));
      pills.append(note);
    }
    for (const model of data.models) {
      const pill = el("label","tp-lab-pill");
      pill.title = model.label;
      const check = el("input");
      check.type = "checkbox";
      check.checked = data.selected.has(model.key);
      check.disabled = busy.arena;
      check.addEventListener("change",() => {
        data.touched = true;
        if (check.checked) data.selected.add(model.key); else data.selected.delete(model.key);
        renderCount();
      });
      pill.append(check,el("span","",modelTag(model)));
      pills.append(pill);
    }
    renderCount();
  }
  function renderCount() {
    const count = $("tp-arena-count");
    if (count) count.textContent = t("selected",{n:data.selected.size});
    const run = $("tp-arena-run");
    if (run) {
      run.dataset.i18n = busy.arena ? "running" : "run";
      run.textContent = t(run.dataset.i18n);
      run.disabled = busy.arena || !data.models.length;
    }
    const prompt = $("tp-arena-prompt");
    if (prompt) prompt.readOnly = busy.arena;
  }
  function renderJudge() {
    const select = $("tp-arena-judge");
    if (!select) return;
    select.replaceChildren(new Option(t("judgeNone"),"none"),new Option(t("judgeAuto"),"auto"),
      ...data.models.map(model => new Option(modelTag(model),"m:" + model.key)));
    if (![...select.options].some(option => option.value === data.judge)) data.judge = "none";
    select.value = data.judge;
    select.disabled = busy.arena;
  }
  const contestantSpec = model => ({agent:model.agent,provider:model.provider,model:model.id});
  function judgeParam() {
    if (data.judge === "auto") return "auto";
    if (!data.judge.startsWith("m:")) return null;
    const model = data.models.find(item => item.key === data.judge.slice(2));
    return model ? contestantSpec(model) : null;
  }
  async function runArena(options = {}) {
    if (busy.arena || !host) return null;
    const promptBox = $("tp-arena-prompt");
    if (typeof options.prompt === "string" && promptBox) promptBox.value = options.prompt;
    if (Array.isArray(options.contestants)) {
      const wanted = new Set(options.contestants.map(item => typeof item === "string" ? item : item?.key || item?.model || item?.id));
      data.selected = new Set(data.models.filter(model => wanted.has(model.key) || wanted.has(model.id)).map(model => model.key));
      data.touched = true;
      renderContestants();
    }
    const prompt = String(options.prompt ?? promptBox?.value ?? "").trim();
    const chosen = data.models.filter(model => data.selected.has(model.key));
    const min = Math.max(1,Math.min(2,data.models.length));
    if (!prompt) { notify(t("needPrompt")); promptBox?.focus(); return null; }
    if (chosen.length < min) { notify(t("needModels",{n:min})); return null; }
    const judge = judgeParam();
    busy.arena = true;
    data.arenaError = "";
    renderContestants();
    renderJudge();
    renderRace(chosen);
    const started = performance.now();
    try {
      const res = await call("arena.run",{prompt,contestants:chosen.map(contestantSpec),judge,workdir:st().workspacePath || ""});
      data.arena = normalizeArena(res,chosen,performance.now() - started,prompt,Date.now());
      void loadArenaHistory(true);
    } catch (error) {
      data.arena = null;
      data.arenaError = describeError(error);
      notify(data.arenaError);
    } finally {
      busy.arena = false;
      stopRace();
      renderContestants();
      renderJudge();
      renderArenaResult();
    }
    return data.arena;
  }
  function stopRace() {
    if (raceTimer) clearInterval(raceTimer);
    raceTimer = 0;
  }
  function renderRace(chosen) {
    const grid = $("tp-arena-grid");
    const verdict = $("tp-arena-judge-box");
    verdict.hidden = true;
    verdict.replaceChildren();
    grid.replaceChildren();
    for (const model of chosen) {
      const racer = el("article","tp-lab-racer is-racing");
      const live = row(el("span","tp-lab-pulse"),el("b","tp-lab-mono tp-lab-elapsed","0.0 s"));
      live.title = t("elapsed");
      const top = el("div","tp-lab-head");
      top.append(el("strong","tp-lab-mono",modelTag(model)),live);
      racer.append(top,el("div","tp-lab-scan"),label("small","","running"));
      grid.append(racer);
    }
    stopRace();
    const start = performance.now();
    raceTimer = setInterval(() => {
      const text = ((performance.now() - start) / 1000).toFixed(1) + " s";
      grid.querySelectorAll(".tp-lab-elapsed").forEach(node => { node.textContent = text; });
    },100);
  }
  function resolveIndex(ref,results) {
    if (ref === null || ref === undefined || ref === "") return -1;
    if (typeof ref === "number") return Number.isInteger(ref) && ref >= 0 && ref < results.length ? ref : -1;
    const value = (typeof ref === "object" ? str(ref.key,ref.model,ref.id) : String(ref)).trim().toLowerCase();
    if (/^\d+$/.test(value)) return Number(value) < results.length ? Number(value) : -1;
    return results.findIndex(item => [item.model,item.agent + " · " + item.model,item.agent + "|" + item.provider + "|" + item.model,item.id]
      .some(candidate => candidate && String(candidate).toLowerCase() === value));
  }
  function normalizeArena(res,chosen,clientMs,prompt,created) {
    const results = list(res,"results","contestants","entries","runs").map((item,index) => {
      const fallback = chosen[index] || {};
      const error = str(item?.error,item?.err);
      const wall = num(item?.wall_ms,item?.elapsed_ms);
      const duration = num(item?.duration_ms,item?.model_ms);
      const tokens = num(item?.tokens,item?.total_tokens,item?.usage?.total_tokens,item?.output_tokens);
      const basis = duration || wall;
      return {
        id:str(item?.id),agent:str(item?.agent,item?.ide,fallback.agent),provider:str(item?.provider,fallback.provider),
        model:str(item?.model,item?.model_id,fallback.id),output:textOf(item?.output,item?.text,item?.content,item?.response),
        error,ok:item?.ok !== false && !error,rank:item?.rank,wall,duration,tokens,
        tps:num(item?.tokens_per_sec,item?.tps) ?? (tokens !== null && basis > 0 ? tokens / (basis / 1000) : null)
      };
    });
    let fastest = resolveIndex(res?.fastest ?? res?.fastest_index,results);
    if (fastest < 0) {
      let best = Infinity;
      results.forEach((item,index) => {
        const time = item.wall ?? item.duration;
        if (item.ok && time !== null && time < best) { best = time; fastest = index; }
      });
    }
    const rawJudge = res?.judge && typeof res.judge === "object" ? res.judge : res?.verdict ? {verdict:res.verdict} : null;
    const winnerModel = rawJudge?.winner_model ?? res?.winner_model;
    const winnerId = res?.verdict?.winner_id ?? rawJudge?.winner_id;
    let winner = results.findIndex(item => item.ok && (
      (winnerModel && item.model === winnerModel) || (winnerId && item.id === winnerId)
    ));
    if (winner < 0) winner = resolveIndex(rawJudge?.winner ?? rawJudge?.winner_index ?? res?.winner ?? res?.winner_index,results);
    if (winner < 0) winner = results.findIndex(item => item.ok && item.rank === 1);
    const scores = Array.isArray(rawJudge?.scores) ? rawJudge.scores.map(item => [str(item?.model,item?.name,item?.id),num(item?.score)])
      : Object.entries(rawJudge?.scores && typeof rawJudge.scores === "object" ? rawJudge.scores : {}).map(([name,score]) => [name,num(score)]);
    return {
      id:str(res?.id),prompt:str(res?.prompt,prompt),created:res?.created_at ?? res?.ts ?? res?.started_at ?? res?.time ?? created,
      results,fastest,winner,wallMs:num(res?.wall_ms) ?? clientMs,
      judge:rawJudge ? {
        agent:str(rawJudge.agent),model:str(rawJudge.model),error:str(rawJudge.error),
        verdict:textOf(rawJudge.verdict,rawJudge.output,rawJudge.text,rawJudge.reasoning,rawJudge.summary,typeof res?.verdict === "string" ? res.verdict : ""),
        scores:scores.filter(([name,score]) => name && score !== null)
      } : null
    };
  }
  function chatFromResult(item,prompt) {
    return "[Arena · " + modelTag(item) + "]\n\n" + t("task") + ":\n" + fence(prompt || "—") + "\n\n" + t("output") + ":\n" + fence(item.output || item.error || "") + "\n";
  }
  function stat(key,value) {
    const node = el("div","tp-lab-stat");
    node.append(el("small","",t(key)),el("b","",value));
    return node;
  }
  function resultCard(item,fastest,winner,prompt) {
    const racer = el("article","tp-lab-racer" + (fastest ? " is-fastest" : "") + (winner ? " is-winner" : "") + (item.ok ? "" : " is-failed"));
    const badges = el("div","tp-lab-row");
    if (winner) badges.append(el("span","tp-lab-badge win","🏆 " + t("winner")));
    if (fastest) badges.append(el("span","tp-lab-badge fast","⚡ " + t("fastest")));
    if (!item.ok) badges.append(el("span","tp-lab-badge fail",t("failed")));
    const top = el("div","tp-lab-head");
    top.append(el("strong","tp-lab-mono",modelTag(item)),badges);
    const stats = el("div","tp-lab-stats");
    stats.append(stat("wall",fmtMs(item.wall)),stat("duration",fmtMs(item.duration)),stat("tokens",fmtNum(item.tokens)),
      stat("speed",item.tps === null ? "—" : item.tps.toFixed(1) + " tok/s"));
    const out = el("pre","tp-lab-out" + (item.ok ? "" : " tp-lab-error"),item.ok ? item.output || t("noOutput") : item.error || t("failed"));
    const text = item.output || item.error || "";
    const copyBtn = button("","copy",() => copy(text));
    const chatBtn = button("","toChat",() => toChat(chatFromResult(item,prompt)));
    copyBtn.disabled = chatBtn.disabled = !text;
    racer.append(top,stats,out,row(copyBtn,chatBtn));
    return racer;
  }
  function renderArenaResult() {
    const grid = $("tp-arena-grid");
    const verdict = $("tp-arena-judge-box");
    if (!grid || busy.arena) return;
    grid.replaceChildren();
    verdict.replaceChildren();
    verdict.hidden = true;
    const result = data.arena;
    if (data.arenaError) { grid.append(emptyNote(data.arenaError,true)); return; }
    if (!result?.results.length) { grid.append(emptyNote(t("gridEmpty"))); return; }
    result.results.forEach((item,index) => grid.append(resultCard(item,index === result.fastest,index === result.winner,result.prompt)));
    if (!result.judge) return;
    const judge = result.judge;
    verdict.hidden = false;
    const title = el("h2","","⚖ " + t("verdict"));
    verdict.append(head(title,el("span","tp-lab-chip tp-lab-mono",judge.model ? modelTag({agent:judge.agent,id:judge.model}) : t("judgeAuto"))));
    if (result.winner >= 0) verdict.append(row(el("span","tp-lab-badge win","🏆 " + t("winner")),el("strong","tp-lab-mono",modelTag(result.results[result.winner]))));
    if (judge.scores.length) verdict.append(row(...judge.scores.map(([name,score]) => el("span","tp-lab-chip tp-lab-mono",name + " · " + score))));
    verdict.append(el("pre","tp-lab-out" + (judge.error && !judge.verdict ? " tp-lab-error" : ""),judge.verdict || judge.error || t("noOutput")));
    const text = judge.verdict || judge.error || "";
    const copyBtn = button("","copy",() => copy(text));
    const chatBtn = button("","toChat",() => toChat("[Arena · " + t("verdict") + "]\n\n" + t("task") + ":\n" + fence(result.prompt || "—") + "\n\n" + fence(text) + "\n"));
    copyBtn.disabled = chatBtn.disabled = !text;
    verdict.append(row(copyBtn,chatBtn));
  }
  async function loadArenaHistory(force) {
    if (busy.history || (!force && data.history)) return;
    busy.history = true;
    try {
      const res = await call("arena.list",{limit:10});
      data.history = list(res,"items","battles","runs","history").map(item => normalizeArena(item,[],null,"",undefined));
      data.historyError = "";
    } catch (error) {
      data.history = [];
      data.historyError = describeError(error);
    } finally {
      busy.history = false;
      renderArenaHistory();
    }
  }
  function renderArenaHistory() {
    const target = $("tp-arena-history");
    if (!target) return;
    target.replaceChildren();
    if (data.historyError) return target.append(emptyNote(data.historyError,true));
    if (!data.history) return target.append(emptyNote(t("loading")));
    if (!data.history.length) return target.append(emptyNote(t("historyEmpty")));
    for (const entry of data.history) {
      const item = el("button","tp-lab-hrow");
      item.type = "button";
      const middle = el("span");
      const chips = el("span","tp-lab-row");
      entry.results.forEach((result,index) => chips.append(el("span","tp-lab-chip tp-lab-mono",(index === entry.winner ? "🏆 " : "") + modelTag(result))));
      middle.append(el("strong","",clip(entry.prompt || "—",160)),chips);
      item.append(el("small","tp-lab-mono",fmtTime(entry.created)),middle,el("span","","›"));
      item.disabled = !entry.results.length;
      item.addEventListener("click",() => {
        if (busy.arena) return;
        data.arena = entry;
        data.arenaError = "";
        renderArenaResult();
        $("tp-arena-grid")?.scrollIntoView({block:"nearest",behavior:"smooth"});
      });
      target.append(item);
    }
  }
  async function clearArena() {
    try {
      await call("arena.clear",{});
      data.history = [];
      data.historyError = "";
      renderArenaHistory();
      notify(t("cleared"));
    } catch (error) {
      notify(describeError(error));
    }
  }

  // ---- Sub-tab 2: Git & Workspace Radar ----
  function buildRadar() {
    const node = panel("radar");
    const top = card(head(titled("tabRadar","","tp-radar-path"),
      button("tp-radar-refresh","refresh",refreshRadar),
      button("tp-radar-send-chat","sendChat",sendRadarChat,"tp-lab-primary"),
      button("tp-radar-send-acp","sendAcp",sendRadarAcp)));
    const hud = box("tp-radar-hud","tp-lab-hud");
    const split = el("div","tp-lab-split");
    split.append(card(titled("dirtyFiles"),box("tp-radar-files")),card(titled("commits"),box("tp-radar-commits")));
    node.append(top,hud,split);
    return node;
  }
  function fileState(value) {
    const text = String(value ?? "").trim();
    for (const [state,pattern] of FILE_STATES) if (pattern.test(text)) return state;
    return "modified";
  }
  const shortSha = sha => /^[0-9a-f]{12,}$/i.test(sha) ? sha.slice(0,8) : sha;
  function normalizeRadar(res) {
    const r = res && typeof res === "object" ? res : {};
    const files = list(r,"files","dirty_files","changes").map(file => typeof file === "string"
      ? {path:file,state:"modified",added:null,deleted:null}
      : {path:str(file?.path,file?.file,file?.name),state:fileState(file?.status ?? file?.state ?? file?.code ?? file?.kind),
        added:num(file?.added,file?.insertions,file?.additions),deleted:num(file?.deleted,file?.deletions)}).filter(file => file.path);
    const summary = r.summary || r.counts || r.stats || {};
    const count = key => num(summary[key],summary[key + "_count"],r[key + "_count"],typeof r[key] === "number" ? r[key] : null,
      Array.isArray(r[key]) ? r[key].length : null) ?? files.filter(file => file.state === key).length;
    const upstream = r.upstream && typeof r.upstream === "object" ? r.upstream : {};
    return {
      isRepo:r.is_repo !== false && r.repo !== false && r.ok !== false,error:str(r.error,r.message),
      workdir:str(r.workdir,r.root,r.repo_root),branch:str(r.branch,r.head_branch),sha:shortSha(str(r.head_sha,r.head,r.sha)),
      subject:str(r.head_subject,r.subject),ahead:num(r.ahead,upstream.ahead) ?? 0,behind:num(r.behind,upstream.behind) ?? 0,
      upstream:str(r.upstream_branch,typeof r.upstream === "string" ? r.upstream : "",upstream.name),
      tech:list(r,"tech_stack","stack","technologies").map(item => typeof item === "string" ? item.trim() : str(item?.name,item?.label)).filter(Boolean),
      files,counts:{modified:count("modified"),untracked:count("untracked"),added:count("added"),deleted:count("deleted")},
      totalAdded:num(r.total_added,summary.total_added,summary.insertions) ?? files.reduce((sum,file) => sum + (file.added || 0),0),
      totalDeleted:num(r.total_deleted,summary.total_deleted,summary.deletions) ?? files.reduce((sum,file) => sum + (file.deleted || 0),0),
      commits:list(r,"commits","log","recent_commits").slice(0,10).map(commit => ({
        sha:shortSha(str(commit?.short_sha,commit?.sha,commit?.hash,commit?.id)),subject:str(commit?.subject,commit?.message,commit?.title),
        author:str(commit?.author,commit?.author_name),when:commit?.date ?? commit?.time ?? commit?.timestamp ?? commit?.authored_at ?? commit?.relative
      })),
      diff:textOf(r.diff_excerpt,r.diff)
    };
  }
  async function refreshRadar() {
    if (busy.radar || !host) return data.radar;
    busy.radar = true;
    data.radarError = "";
    renderRadar();
    try {
      data.radar = normalizeRadar(await call("git.radar",{workdir:st().workspacePath || ""}));
    } catch (error) {
      data.radar = null;
      data.radarError = describeError(error);
    } finally {
      busy.radar = false;
      loaded.radar = true;
      renderRadar();
    }
    return data.radar;
  }
  function tile(key,value,subs = [],cls = "") {
    const node = el("div","tp-lab-stat tp-lab-tile" + (cls ? " " + cls : ""));
    node.append(el("small","",t(key)));
    node.append(value instanceof Node ? value : el("b","tp-lab-big",value));
    for (const [text,subCls] of subs) if (text) node.append(el("p",subCls || "",text));
    return node;
  }
  function delta(added,deleted,cls = "") {
    const node = el("b",cls);
    node.append(el("span","tp-lab-plus","+" + fmtNum(added ?? 0)),document.createTextNode(" "),el("span","tp-lab-minus","-" + fmtNum(deleted ?? 0)));
    return node;
  }
  function renderRadar() {
    const hud = $("tp-radar-hud");
    const files = $("tp-radar-files");
    const commits = $("tp-radar-commits");
    if (!hud) return;
    const r = data.radar;
    $("tp-radar-path").textContent = r?.workdir || st().workspacePath || t("defaultWorkspace");
    const ready = Boolean(r?.isRepo && (r.diff.trim() || r.files.length));
    $("tp-radar-refresh").disabled = busy.radar;
    $("tp-radar-send-chat").disabled = busy.radar || !ready;
    $("tp-radar-send-acp").disabled = busy.radar || !ready;
    hud.replaceChildren();
    files.replaceChildren();
    commits.replaceChildren();
    if (busy.radar) hud.append(scanLine("scanning"));
    if (data.radarError) return hud.append(emptyNote(data.radarError,true));
    if (!r) { if (!busy.radar) hud.append(emptyNote(t("loading"))); return; }
    if (!r.isRepo) return hud.append(emptyNote(r.error || t("noRepo")));
    hud.append(
      tile("branch",r.branch || t("detached"),[[r.sha && "@ " + r.sha,"tp-lab-mono"],[r.subject]]),
      tile("sync","↑" + r.ahead + "  ↓" + r.behind,[[r.upstream || t("noUpstream"),"tp-lab-mono"]]),
      tile("lines",delta(r.totalAdded,r.totalDeleted,"tp-lab-big")),
      ...["modified","untracked","added","deleted"].map(key => tile(key,fmtNum(r.counts[key]))));
    if (r.tech.length) hud.append(tile("techStack",row(...r.tech.map(name => el("span","tp-lab-chip",name))),[],"tp-lab-wide"));
    if (!r.files.length) files.append(emptyNote(t("cleanTree")));
    else {
      const table = el("table","tp-lab-table");
      const headRow = el("tr");
      for (const key of ["file","status","changes"]) headRow.append(el("th","",t(key)));
      const thead = el("thead");
      thead.append(headRow);
      const tbody = el("tbody");
      for (const file of r.files.slice(0,300)) {
        const line = el("tr");
        const path = el("td","",file.path);
        path.title = file.path;
        const state = el("td");
        state.append(el("span","tp-lab-chip tp-lab-state-" + file.state,t(file.state)));
        const change = el("td","tp-lab-mono");
        if (file.added === null && file.deleted === null) change.textContent = "—";
        else change.append(delta(file.added,file.deleted));
        line.append(path,state,change);
        tbody.append(line);
      }
      table.append(thead,tbody);
      files.append(table);
      if (r.files.length > 300) files.append(el("small","","+" + (r.files.length - 300) + " …"));
    }
    if (!r.commits.length) commits.append(emptyNote(t("noCommits")));
    else {
      const timeline = el("ol","tp-lab-timeline");
      for (const commit of r.commits) {
        const item = el("li");
        const line = el("div","tp-lab-row");
        if (commit.sha) line.append(el("code","tp-lab-chip tp-lab-mono",commit.sha));
        line.append(el("strong","",commit.subject || "—"));
        item.append(line);
        const meta = [commit.author,fmtTime(commit.when)].filter(Boolean).join(" · ");
        if (meta) item.append(el("small","",meta));
        timeline.append(item);
      }
      commits.append(timeline);
    }
  }
  function radarSummary(r) {
    const c = r.counts;
    const lines = [
      "Workspace: " + (r.workdir || st().workspacePath || "(default)"),
      "Branch: " + (r.branch || "detached HEAD") + (r.sha ? " @ " + r.sha : "") + (r.subject ? " (" + r.subject + ")" : ""),
      "Ahead/behind upstream" + (r.upstream ? " " + r.upstream : "") + ": " + r.ahead + "/" + r.behind,
      "Changed files: " + r.files.length + " (modified " + c.modified + ", untracked " + c.untracked + ", added " + c.added +
        ", deleted " + c.deleted + "); lines +" + r.totalAdded + " / -" + r.totalDeleted
    ];
    if (r.tech.length) lines.push("Tech stack: " + r.tech.join(", "));
    lines.push(...r.files.slice(0,40).map(file => "- [" + file.state + "] " + file.path));
    if (r.files.length > 40) lines.push("- … " + (r.files.length - 40) + " more");
    return lines.join("\n");
  }
  const diffBlock = r => fence(r.diff.trim() ? r.diff : "(no textual diff excerpt available; see the file list above)","diff");
  function readyRadar() {
    const r = data.radar;
    if (r?.isRepo && (r.diff.trim() || r.files.length)) return r;
    notify(t("noDiff"));
    return null;
  }
  async function sendRadarChat() {
    const r = readyRadar();
    if (!r) return;
    await toChat("Analyze the current Git changes in my workspace.\n\n" + radarSummary(r) +
      "\n\nPlease:\n1. Summarize what changed and the likely intent.\n2. Flag bugs, security issues and regression risks, citing file paths.\n" +
      "3. Suggest concrete fixes and the tests that are missing.\n" + replyIn() + "\n\n" + diffBlock(r) + "\n",true);
  }
  function reviewGraph(r) {
    const models = preferredModels(3);
    const context = radarSummary(r) + "\n\n" + diffBlock(r);
    const prompts = [
      "You are step 1 of a 3-step code review pipeline.\n\n" + context +
        "\n\nMap every change: touched files, the intent of each change, and any public API, schema or behavior change. " + replyIn(),
      "You are step 2 of a 3-step code review pipeline. The change map from step 1:\n\n{{prev}}\n\nThe raw changes:\n\n" + context +
        "\n\nHunt for bugs, security issues, race conditions, regressions and missing tests. For each finding give the file path, " +
        "severity (high/medium/low) and a concrete fix. " + replyIn(),
      "You are step 3 of a 3-step code review pipeline. Findings from step 2:\n\n{{prev}}\n\nWrite the final review verdict: " +
        "APPROVE or REQUEST CHANGES, a prioritized fix list, and a short commit-ready summary of the change. " + replyIn()
    ];
    const nodes = ["step1","step2","step3"].map((key,index) => {
      const model = models.length ? models[index % models.length] : null;
      return {id:uid(),kind:"agent",label:t(key),config:{prompt:prompts[index],x:index * 272,y:0,
        agent:model?.agent || "",model:model?.id || "",provider:model?.provider || ""}};
    });
    return {name:t("pipelineName") + (r.branch ? " · " + r.branch : ""),project:r.workdir || st().workspacePath || "",nodes,
      edges:nodes.slice(1).map((node,index) => ({source:nodes[index].id,target:node.id})),auto_approve:true};
  }
  async function sendRadarAcp() {
    const r = readyRadar();
    if (r) await loadGraph(reviewGraph(r));
  }

  // ---- Sub-tab 3: Smart Blueprints & History ----
  function buildBlueprints() {
    const node = panel("blueprints");
    node.append(
      card(head(titled("blueprints"),button("tp-bp-refresh","refresh",refreshBlueprints)),box("tp-bp-gallery","tp-lab-grid")),
      card(titled("runHistory"),box("tp-bp-history","tp-lab-history")));
    return node;
  }
  async function refreshBlueprints() {
    if (busy.bp || !host) return;
    busy.bp = true;
    renderBlueprints();
    const [templates,runs] = await Promise.allSettled([call("workflow.templates",{}),call("workflow.history",{limit:15})]);
    data.templates = templates.status === "fulfilled" ? list(templates.value,"templates","blueprints","items") : [];
    data.templatesError = templates.status === "fulfilled" ? "" : describeError(templates.reason);
    data.runs = runs.status === "fulfilled" ? list(runs.value,"runs","history","items") : [];
    data.runsError = runs.status === "fulfilled" ? "" : describeError(runs.reason);
    busy.bp = false;
    loaded.bp = true;
    renderBlueprints();
  }
  function normTemplate(raw) {
    const graph = raw?.graph && typeof raw.graph === "object" ? raw.graph : Array.isArray(raw?.nodes) ? raw : null;
    if (!graph) return null;
    const local = raw.i18n?.[lang] || raw.translations?.[lang] || {};
    const nodes = list(graph,"nodes");
    const models = [];
    const add = text => { if (text && !models.includes(text)) models.push(text); };
    for (const node of nodes) if (node?.config?.model) add(modelTag({agent:node.config.agent,id:node.config.model}));
    for (const model of list(raw,"models")) add(typeof model === "string" ? model : modelTag({agent:model?.agent,id:str(model?.model,model?.id)}));
    const name = str(local.name,local.title,raw.name,raw.title,graph.name) || "—";
    return {name,description:str(local.description,raw.description,raw.summary),icon:str(raw.icon),category:str(raw.category,raw.tag),
      steps:nodes.length,models,graph:{...graph,name:str(graph.name,name)}};
  }
  function blueprintCard(raw) {
    const tpl = normTemplate(raw);
    if (!tpl) return null;
    const node = el("article","tp-lab-racer");
    const name = el("div","tp-lab-row");
    if (tpl.icon) name.append(el("span","",tpl.icon));
    name.append(el("strong","",tpl.name));
    const top = el("div","tp-lab-head");
    top.append(name,el("span","tp-lab-chip",t("stepsCount",{n:tpl.steps})));
    node.append(top);
    if (tpl.category) node.append(row(el("span","tp-lab-chip",tpl.category)));
    if (tpl.description) node.append(el("p","",tpl.description));
    node.append(row(...(tpl.models.length ? tpl.models : [t("judgeAuto")]).map(model => el("span","tp-lab-chip tp-lab-mono",model))));
    const load = button("","loadAcp",() => loadGraph(tpl.graph),"tp-lab-primary");
    load.disabled = !tpl.steps;
    node.append(row(load));
    return node;
  }
  const OK_STATUS = /^(ok|done|success|succeeded|completed?|passed|finished)$/i;
  const BAD_STATUS = /fail|error|cancel|reject|abort|timeout/i;
  function normRun(raw) {
    const steps = list(raw,"steps","nodes","results","node_results").map(step => ({
      label:str(step?.label,step?.name,step?.title,step?.id),status:str(step?.status,step?.state),agent:str(step?.agent),model:str(step?.model),
      output:textOf(step?.output,step?.text,step?.result),ms:num(step?.duration_ms,step?.elapsed_ms)
    }));
    return {
      name:str(raw?.name,raw?.workflow_name,raw?.workflow,raw?.title) || "—",
      status:str(raw?.status,raw?.state,raw?.ok === true ? "ok" : raw?.ok === false ? "failed" : ""),
      when:raw?.started_at ?? raw?.created_at ?? raw?.ts ?? raw?.finished_at,ms:num(raw?.duration_ms,raw?.elapsed_ms,raw?.wall_ms),
      prompt:textOf(raw?.prompt,raw?.task),summary:textOf(raw?.summary,raw?.output,typeof raw?.result === "string" ? raw.result : ""),steps
    };
  }
  function runMarkdown(run) {
    const lines = ["# " + run.name,"","- " + t("status") + ": " + (run.status || "—")];
    if (run.when) lines.push("- " + t("started") + ": " + fmtTime(run.when));
    if (run.ms !== null) lines.push("- " + t("wall") + ": " + fmtMs(run.ms));
    if (run.prompt) lines.push("","## " + t("task"),"",fence(run.prompt));
    if (run.steps.length) {
      lines.push("","## " + t("stepsCount",{n:run.steps.length}));
      run.steps.forEach((step,index) => {
        const who = step.model ? modelTag({agent:step.agent,id:step.model}) : step.agent;
        const meta = [who,step.status,step.ms !== null ? fmtMs(step.ms) : ""].filter(Boolean).join(" · ");
        const title = /^\d+\./.test(step.label) ? step.label : index + 1 + ". " + (step.label || "—");
        lines.push("","### " + title + (meta ? " (" + meta + ")" : ""));
        if (step.output) lines.push("",fence(step.output));
      });
    }
    if (run.summary) lines.push("","## " + t("output"),"",run.summary);
    return lines.join("\n") + "\n";
  }
  function renderBlueprints() {
    const gallery = $("tp-bp-gallery");
    const history = $("tp-bp-history");
    if (!gallery) return;
    $("tp-bp-refresh").disabled = busy.bp;
    gallery.replaceChildren();
    history.replaceChildren();
    if (busy.bp && !data.templates) { gallery.append(scanLine("loading")); history.append(scanLine("loading")); return; }
    if (data.templatesError) gallery.append(emptyNote(data.templatesError,true));
    else {
      const cards = (data.templates || []).map(blueprintCard).filter(Boolean);
      if (cards.length) gallery.append(...cards); else gallery.append(emptyNote(t(data.templates ? "blueprintsEmpty" : "loading")));
    }
    if (data.runsError) return history.append(emptyNote(data.runsError,true));
    const runs = (data.runs || []).map(normRun);
    if (!runs.length) return history.append(emptyNote(t(data.runs ? "runHistoryEmpty" : "loading")));
    for (const run of runs) {
      const item = el("div","tp-lab-hrow");
      const status = el("span","tp-lab-chip " + (OK_STATUS.test(run.status) ? "tp-lab-ok" : BAD_STATUS.test(run.status) ? "tp-lab-bad" : ""),run.status || "—");
      const middle = el("span");
      const meta = [fmtTime(run.when),run.ms !== null ? fmtMs(run.ms) : "",run.steps.length ? t("stepsCount",{n:run.steps.length}) : ""].filter(Boolean).join(" · ");
      middle.append(el("strong","",run.name));
      if (run.prompt) middle.append(el("small","",clip(run.prompt.trim(),160)));
      if (meta) middle.append(el("small","tp-lab-mono",meta));
      item.append(status,middle,button("","exportMd",() => copy(runMarkdown(run))));
      history.append(item);
    }
  }

  // ---- Language, lifecycle & public API ----
  function renderAll() {
    renderContestants();
    renderJudge();
    renderArenaResult();
    renderArenaHistory();
    renderRadar();
    renderBlueprints();
  }
  function setLanguage(code) {
    if (!LANGS.includes(code)) return;
    lang = code;
    if (!host) return;
    host.querySelectorAll("[data-i18n]").forEach(node => { node.textContent = t(node.dataset.i18n); });
    host.querySelectorAll("[data-i18n-ph]").forEach(node => { node.placeholder = t(node.dataset.i18nPh); });
    renderAll();
  }
  function onEnterPage(catalog) {
    if (!host) return Promise.resolve();
    const code = st().lang;
    if (LANGS.includes(code) && code !== lang) setLanguage(code);
    syncModels(catalog);
    if (st().page === "lab") return loadActive(true);
  }
  function mount(options = {}) {
    if (!options.container) throw new Error("TetherArenaRadar.mount requires a container element.");
    bridge = options;
    host = options.container;
    const code = st().lang;
    if (LANGS.includes(code)) lang = code;
    data.catalogRaw = undefined;
    loaded.radar = loaded.bp = false;
    injectStyle();
    build();
    syncModels();
    renderAll();
    if (st().page === "lab") void onEnterPage();
    return api;
  }
  const api = Object.freeze({
    mount,onEnterPage,setLanguage,refreshRadar,refreshBlueprints,runArena,
    selectRadar:() => selectTab("radar",false)
  });
  window.TetherArenaRadar = api;
})();
