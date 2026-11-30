"use strict";

const el = (id) => document.getElementById(id);
const config = window.setupConfig;
const form = el("setup");
const settings = el("settings");
const action = el("action");
const finish = el("finish");
const directory = el("directory");
const progress = el("progress");
const statusPanel = el("status");
const message = el("message");

el("version").textContent = "Version " + config.version;
el("standalone").hidden = config.uninstall || config.stub;
directory.value = config.directory;
directory.readOnly = config.uninstall;
el("desktop").checked = config.desktop;
el("start-menu").checked = config.startMenu;
el("launch").checked = config.launch;
el("launch").disabled = !config.launch;

if (config.uninstall) {
  el("title").textContent = "Uninstall TetherPane";
  el("directory-label").textContent = "Installed folder";
  el("choices").hidden = true;
  el("confirmation").hidden = false;
  action.textContent = "Uninstall TetherPane";
} else if (config.stub) {
  message.textContent = "This setup contains a test payload.";
}

function post(data) {
  window.ipc.postMessage(JSON.stringify(data));
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  const requestedDirectory = directory.value.trim();
  if (!requestedDirectory) {
    directory.focus();
    message.textContent = "Enter an installation folder.";
    return;
  }
  const options = {
    action: "apply",
    directory: requestedDirectory,
    desktop: el("desktop").checked,
    start_menu: el("start-menu").checked,
    launch: el("launch").checked,
  };
  action.disabled = true;
  directory.disabled = true;
  settings.querySelectorAll("input[type=checkbox]").forEach((choice) => { choice.disabled = true; });
  statusPanel.dataset.state = "working";
  progress.hidden = false;
  progress.value = 0;
  message.textContent = config.uninstall ? "Preparing to uninstall…" : "Preparing to install…";
  post(options);
});

finish.addEventListener("click", () => post({ action: "finish" }));

window.setupProgress = (value, text) => {
  progress.value = value;
  message.textContent = text;
};

window.setupResult = (state, detail) => {
  statusPanel.dataset.state = state;
  if (state === "failed") {
    message.textContent = detail;
    progress.hidden = true;
    action.disabled = false;
    directory.disabled = false;
    el("desktop").disabled = false;
    el("start-menu").disabled = false;
    el("launch").disabled = !config.launch;
    action.focus();
    return;
  }
  const result = el("result");
  result.textContent = config.uninstall ? "Uninstall Complete" : "Installation Complete";
  result.hidden = false;
  progress.value = 100;
  message.textContent = config.uninstall ? "TetherPane was removed." : "TetherPane is ready to use.";
  action.hidden = true;
  finish.hidden = false;
  finish.focus();
};
