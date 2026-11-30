"use strict";

const copy = {
  en: {
    language: "Language",
    light: "Switch to light mode",
    dark: "Switch to dark mode",
    installTitle: "Install TetherPane",
    uninstallTitle: "Uninstall TetherPane",
    version: "Version",
    installFolder: "Installation folder",
    uninstallFolder: "Installed folder",
    browse: "Browse…",
    desktop: "Desktop shortcut",
    startMenu: "Start Menu shortcut",
    launchOption: "Launch TetherPane when finished",
    confirmation: "TetherPane and its shortcuts will be removed from this PC.",
    ready: "Ready",
    readyInstall: "Setup verifies the SHA-256 checksum before installing.",
    stub: "This setup contains a test payload.",
    installing: "Installing…",
    uninstalling: "Uninstalling…",
    preparing: "Preparing setup",
    checking: "Checking for a running TetherPane window",
    extracting: "Extracting TetherPane",
    verifying: "Verifying the executable’s SHA-256 checksum",
    registering: "SHA-256 verified. Setting up shortcuts and the Windows Apps entry.",
    unregistering: "Removing shortcuts and the Windows Apps entry",
    removing: "Removing TetherPane files",
    complete: "Complete",
    installed: "TetherPane is ready to use.",
    uninstalled: "TetherPane was removed.",
    failed: "Setup could not finish",
    browseFailed: "Could not open the folder picker",
    missingFolder: "Enter an installation folder.",
    driveRoot: "Choose a folder inside the drive.",
    progress: "Setup progress",
    install: "Install",
    uninstall: "Uninstall",
    launch: "Launch TetherPane",
    finish: "Finish",
  },
  vi: {
    language: "Ngôn ngữ",
    light: "Chuyển sang giao diện sáng",
    dark: "Chuyển sang giao diện tối",
    installTitle: "Cài đặt TetherPane",
    uninstallTitle: "Gỡ cài đặt TetherPane",
    version: "Phiên bản",
    installFolder: "Thư mục cài đặt",
    uninstallFolder: "Thư mục đã cài đặt",
    browse: "Chọn thư mục…",
    desktop: "Lối tắt trên màn hình nền",
    startMenu: "Lối tắt trong menu Start",
    launchOption: "Mở TetherPane sau khi hoàn tất",
    confirmation: "TetherPane và các lối tắt sẽ được xóa khỏi máy tính này.",
    ready: "Sẵn sàng",
    readyInstall: "Trình cài đặt kiểm tra mã SHA-256 trước khi cài đặt.",
    stub: "Trình cài đặt này chứa dữ liệu thử nghiệm.",
    installing: "Đang cài đặt…",
    uninstalling: "Đang gỡ cài đặt…",
    preparing: "Đang chuẩn bị",
    checking: "Đang kiểm tra trạng thái hoạt động của TetherPane",
    extracting: "Đang giải nén TetherPane",
    verifying: "Đang kiểm tra mã SHA-256 của tệp thực thi",
    registering: "Đã xác minh SHA-256. Đang tạo lối tắt và thêm vào danh sách ứng dụng Windows.",
    unregistering: "Đang xóa lối tắt và mục trong danh sách ứng dụng Windows",
    removing: "Đang xóa các tệp của TetherPane",
    complete: "Hoàn tất",
    installed: "TetherPane đã sẵn sàng để sử dụng.",
    uninstalled: "Đã gỡ cài đặt TetherPane.",
    failed: "Không thể hoàn tất",
    browseFailed: "Không thể mở hộp thoại chọn thư mục",
    missingFolder: "Nhập thư mục cài đặt.",
    driveRoot: "Chọn một thư mục bên trong ổ đĩa.",
    progress: "Tiến độ",
    install: "Cài đặt",
    uninstall: "Gỡ cài đặt",
    launch: "Mở TetherPane",
    finish: "Kết thúc",
  },
};

// The percentages are emitted by Setup::apply over the existing progress IPC.
const phaseByPercent = {
  0: "preparing",
  12: "checking",
  30: "extracting",
  40: "unregistering",
  55: "verifying",
  75: "removing",
  80: "registering",
};

const el = (id) => document.getElementById(id);
const config = window.setupConfig;
const form = el("setup");
const settings = el("settings");
const action = el("action");
const finish = el("finish");
const directory = el("directory");
const browse = el("browse");
const desktop = el("desktop");
const startMenu = el("start-menu");
const launch = el("launch");
const progress = el("progress");
const status = el("status");
const message = el("message");
const theme = el("theme");

let language = config.vietnamese ? "vi" : "en";
let light = false;
let state = "ready";
let percent = 0;
let detail = "";
let detailKey = "";

directory.value = config.directory;
directory.readOnly = config.uninstall;
directory.required = !config.uninstall;
browse.hidden = config.uninstall;
desktop.checked = config.desktop;
startMenu.checked = config.startMenu;
launch.checked = config.launch;
launch.disabled = !config.launch;
el("choices").hidden = config.uninstall;
el("confirmation").hidden = !config.uninstall;

function post(data) {
  window.ipc.postMessage(JSON.stringify(data));
}

function renderStatus() {
  const t = copy[language];
  const heading = {
    ready: t.ready,
    working: config.uninstall ? t.uninstalling : t.installing,
    complete: t.complete,
    failed: t.failed,
    browse_failed: t.browseFailed,
  };
  const description = {
    ready: config.uninstall ? "" : config.stub ? t.stub : t.readyInstall,
    working: t[phaseByPercent[percent]] ?? detail,
    complete: config.uninstall ? t.uninstalled : t.installed,
    failed: detailKey ? t[detailKey] : detail,
    browse_failed: detail,
  };
  status.dataset.state = state;
  el("result").textContent = heading[state];
  message.textContent = description[state];
  message.hidden = !description[state];
  progress.hidden = state !== "working" && state !== "complete";
  progress.value = percent;
  finish.textContent = !config.uninstall && launch.checked ? t.launch : t.finish;
}

function renderCopy() {
  const t = copy[language];
  const title = config.uninstall ? t.uninstallTitle : t.installTitle;
  document.documentElement.lang = language;
  document.documentElement.dataset.theme = light ? "light" : "dark";
  document.title = title;
  el("title").textContent = title;
  el("language").setAttribute("aria-label", t.language);
  el("vi").setAttribute("aria-current", language === "vi");
  el("en").setAttribute("aria-current", language === "en");
  theme.textContent = light ? "☾" : "☀";
  theme.title = light ? t.dark : t.light;
  theme.setAttribute("aria-label", theme.title);
  el("version").textContent = t.version + " " + config.version;
  el("directory-label").textContent = config.uninstall ? t.uninstallFolder : t.installFolder;
  browse.textContent = t.browse;
  el("desktop-label").textContent = t.desktop;
  el("start-menu-label").textContent = t.startMenu;
  el("launch-label").textContent = t.launchOption;
  el("confirmation").textContent = t.confirmation;
  progress.setAttribute("aria-label", t.progress);
  action.textContent = config.uninstall ? t.uninstall : t.install;
  renderStatus();
}

function setAppearance(nextLanguage, nextLight) {
  language = nextLanguage;
  light = nextLight;
  renderCopy();
  post({ action: "appearance", light, vietnamese: language === "vi" });
}

el("vi").addEventListener("click", () => setAppearance("vi", light));
el("en").addEventListener("click", () => setAppearance("en", light));
theme.addEventListener("click", () => setAppearance(language, !light));

browse.addEventListener("click", () => {
  browse.disabled = true;
  post({ action: "browse", directory: directory.value.trim(), vietnamese: language === "vi" });
});

window.setupDirectory = (selectedDirectory) => {
  browse.disabled = false;
  if (selectedDirectory !== null) {
    directory.value = selectedDirectory;
    state = "ready";
    renderStatus();
  }
  browse.focus();
};

form.addEventListener("submit", (event) => {
  event.preventDefault();
  if (action.disabled || action.hidden || browse.disabled) return;

  const requestedDirectory = directory.value.trim();
  if (!requestedDirectory) {
    state = "failed";
    detailKey = "missingFolder";
    directory.focus();
    renderStatus();
    return;
  }

  action.disabled = true;
  settings.disabled = true;
  state = "working";
  percent = 0;
  detail = "";
  detailKey = "";
  renderStatus();
  post({
    action: "apply",
    directory: requestedDirectory,
    desktop: desktop.checked,
    start_menu: startMenu.checked,
    launch: launch.checked,
  });
});

finish.addEventListener("click", () => post({ action: "finish" }));

window.setupProgress = (value, text) => {
  percent = value;
  detail = text;
  renderStatus();
};

window.setupResult = (result, text) => {
  state = result;
  detail = text;
  detailKey = text === copy.en.driveRoot ? "driveRoot" : "";
  if (state === "browse_failed") {
    browse.disabled = false;
    browse.focus();
  } else if (state === "failed") {
    action.disabled = false;
    settings.disabled = false;
    action.focus();
  } else if (state === "complete") {
    percent = 100;
    action.hidden = true;
    finish.hidden = false;
    finish.focus();
  }
  renderStatus();
};

renderCopy();
