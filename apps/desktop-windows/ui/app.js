(() => {
  "use strict";

  const $ = id => document.getElementById(id);
  const val = id => $(id).value;
  const on = id => $(id).checked;
  const localizedValues = new Map();
  function show(id, value) {
    localizedValues.delete(id);
    $(id).textContent = value;
  }
  function showLocalized(id, label) {
    show(id, t(label));
    localizedValues.set(id, label);
  }
  const pending = new Map();
  let requestId = 0;

  window.__tetherpaneReply = (id, reply) => {
    const request = pending.get(id);
    if (!request) return;
    pending.delete(id);
    clearTimeout(request.timer);
    if (reply.ok) request.resolve(reply.result);
    else request.reject(new Error(reply.error));
  };

  function ipc(method, params = {}, timeout = 60000) {
    return new Promise((resolve, reject) => {
      if (!window.ipc) { reject(new Error("Open this screen in TetherPane.")); return; }
      const id = String(++requestId);
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error("This action timed out."));
      }, timeout);
      pending.set(id, { resolve, reject, timer });
      try { window.ipc.postMessage(JSON.stringify({ id, method, params })); }
      catch (error) { pending.delete(id); clearTimeout(timer); reject(error); }
    });
  }

  const discoveryTimeout = 75000;

  let noticeTimer;
  function notify(message, error = false) {
    const node = $("notice");
    clearTimeout(noticeTimer);
    showLocalized("notice", message);
    node.classList.toggle("error", error);
    node.hidden = false;
    noticeTimer = setTimeout(() => { node.hidden = true; }, 7000);
  }
  const guarded = action => async event => {
    try { await action(event); } catch (error) { notify(error.message, true); }
  };
  const click = (id, action) => $(id).addEventListener("click", guarded(action));
  const change = (id, action) => $(id).addEventListener("change", guarded(action));

  function element(tag, text, css) {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    if (css) node.className = css;
    return node;
  }
  function button(label, action) {
    const node = element("button", label);
    node.addEventListener("click", guarded(action));
    return node;
  }
  function choose(id, items, value, label, selected) {
    const node = $(id);
    const previous = selected ?? node.value;
    node.replaceChildren(...items.map(item => new Option(label(item), value(item))));
    if ([...node.options].some(item => item.value === previous)) node.value = previous;
  }
  function list(id, items, render, empty) {
    const rows = items.map(item => {
      const node = element("div", undefined, "entry");
      node.append(...render(item));
      return node;
    });
    if (empty && !rows.length) rows.push(element("p", empty));
    $(id).replaceChildren(...rows);
  }
  async function copy(text) {
    await navigator.clipboard.writeText(text);
    notify("Copied.");
  }
  function base64(bytes) {
    let result = "";
    for (let i = 0; i < bytes.length; i += 8192) result += String.fromCharCode(...bytes.subarray(i, i + 8192));
    return btoa(result);
  }
  const fromBase64 = data => Uint8Array.from(atob(data), ch => ch.charCodeAt(0));
  const displayLabel = ({ name, width, height }) => name + " · " + width + "×" + height;



  let page = "connect";
  let prefs = {};
  let language = "en";
  let theme = "dark";
  let statusText = "Paused";
  let speaking = false;
  let speechEpoch = 0;
  let speechTimer;
  let micDevices;
  let ideTargets = [];
  let category = "feature";
  const languageNames = {en:"English",vi:"Tiếng Việt",fr:"Français",de:"Deutsch",ja:"日本語",ko:"한국어",zh:"简体中文"};
  const systemTheme = matchMedia("(prefers-color-scheme: light)");
  const asList = (data, ...keys) => Array.isArray(data) ? data : keys.map(key => data?.[key]).find(Array.isArray) || [];
  const missingMethod = error => /^(?:unknown|unsupported|unrecognized) (?:IPC |assistant )?(?:method|action)\b|^method (?:not found|not implemented)\b/i.test(error.message);
  async function optional(method, params, timeout) {
    try { return await ipc(method, params, timeout); } catch (error) { if (!missingMethod(error)) throw error; return undefined; }
  }
  async function getOverview() {
    const next = await optional("dashboard.overview",{},discoveryTimeout);
    if (next) return next;
    const [home, ide, assistant] = await Promise.all([ipc("home",{},discoveryTimeout), optional("ide.detect"), optional("assistant.status",{},discoveryTimeout)]);
    return {...home, ide, assistant: assistant || home.assistant};
  }
  function updateStatus() {
    const label = recording ? "Listening…" : speaking ? "Speaking…" : stream.connected ? "Viewing" : statusText;
    show("pc-indicator", t(label));
    $("pc-indicator").classList.toggle("online", label !== "Paused");
    $("pc-indicator").setAttribute("aria-pressed", String(sharingEnabled));
  }
  function shareIndicator(enabled) {
    statusText = enabled ? "Ready" : "Paused";
    updateStatus();
    $("share-state").classList.toggle("online", enabled);
  }
  function applyTheme() {
    document.documentElement.dataset.theme = theme === "system" ? systemTheme.matches ? "light" : "dark" : theme;
    press("theme-setting",theme);
    show("theme-toggle",document.documentElement.dataset.theme === "dark" ? "☾" : "☀");
  }
  function press(id,value) {
    $(id).querySelectorAll("button").forEach(node => node.setAttribute("aria-pressed", String(node.dataset.value === value)));
  }
  function segmented(id,action) {
    $(id).querySelectorAll("button").forEach(node => node.addEventListener("click", guarded(() => action(node.dataset.value))));
  }
  let prefWrites = Promise.resolve();
  async function savePrefs(values) {
    Object.assign(prefs,values);
    try { localStorage.setItem("tetherpane-prefs", JSON.stringify(prefs)); } catch {}
    const committed = prefWrites.then(() => optional("prefs.set",values));
    prefWrites = committed.catch(() => {});
    await committed;
  }
  async function loadPrefs() {
    try { prefs = JSON.parse(localStorage.getItem("tetherpane-prefs") || "{}"); } catch { prefs = {}; }
    const remote = await optional("prefs.get");
    Object.assign(prefs,remote?.prefs ?? remote);
    theme = ["dark","light","system"].includes(prefs.ui_theme) ? prefs.ui_theme : "dark";
    language = Object.hasOwn(languageNames,prefs.ui_lang) ? prefs.ui_lang : "en";
    applyTheme(); applyLanguage();
    for (const [id,key,value] of [["talk-mode","talk_mode","assistant"],["brain-mode","brain_mode","agent"],["compute-mode","compute_mode","auto"]]) press(id,prefs[key] || value);
    $("open-keys").hidden = prefs.brain_mode !== "byok";
    document.querySelectorAll("[data-pref]").forEach(node => { node.checked = Boolean(prefs[node.dataset.pref] ?? (node.dataset.pref === "play_on_pc")); });
  }
  systemTheme.addEventListener("change",applyTheme);
  async function changeTheme(value) { theme = value; applyTheme(); await savePrefs({ui_theme:value}); }
  click("theme-toggle",() => changeTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark"));
  segmented("theme-setting",changeTheme);
  for (const [id,key] of [["talk-mode","talk_mode"],["brain-mode","brain_mode"],["compute-mode","compute_mode"]]) {
    segmented(id,async value => {
      press(id,value);
      if (id === "brain-mode") {
        $("open-keys").hidden = value !== "byok";
        if (value === "agent") {
          const {brain} = await ipc("assistant.status",{},discoveryTimeout);
          if (brain?.source === "byok") await ipc("brain.configure",{source:"local",provider:brain.provider,model:brain.model});
        }
      }
      await savePrefs({[key]:value});
      if (id === "brain-mode" && value === "byok") await openKeys({source:"byok"});
    });
  }
  document.querySelectorAll("[data-pref]").forEach(node => node.addEventListener("change",guarded(() => savePrefs({[node.dataset.pref]:node.checked}))));
  for (const [code,name] of Object.entries(languageNames)) {
    $("languages").append(button(code.toUpperCase() + "  " + name, () => setLanguage(code)));
  }
  async function setLanguage(code) {
    if (!Object.hasOwn(languageNames,code)) return;
    language = code;
    applyLanguage();
    $("languages").hidden = true;
    $("language-menu").setAttribute("aria-expanded","false");
    if (catalog) { $("language").value = code; voiceOptions(); }
    await savePrefs({ui_lang:code});
  }
  click("language-menu",() => {
    $("languages").hidden = !$("languages").hidden;
    $("language-menu").setAttribute("aria-expanded",String(!$("languages").hidden));
  });
  async function openPage(target, selectedChat) {
    if (page !== target) document.querySelector("main").scrollTop = 0;
    page = target;
    document.body.dataset.page = page;
    document.querySelectorAll(".page").forEach(node => { node.hidden = node.id !== page; });
    document.querySelectorAll("button[data-page]").forEach(node => {
      if (node.dataset.page === page) node.setAttribute("aria-current","page");
      else node.removeAttribute("aria-current");
    });
    document.querySelectorAll(".top-center button").forEach(node => node.setAttribute("aria-pressed",String(node.dataset.go === (page === "acp" ? "acp" : "connect"))));
    setDrawer(false);
    if (page !== "acp") {
      setAcpMenu(false);
      $("node-picker").hidden = true;
      if (!$("node-popover").hidden) closeInspector();
    }
    $("acp-active").hidden = page !== "acp";
    if (page === "connect") await Promise.all([loadShare(), loadIdes(), loadAccount()]);
    if (page === "chat") await Promise.all([loadChats(selectedChat),loadModels()]);
    if (page === "assistant") await Promise.all([loadVoices(),loadAssistant(),loadHardware(),loadPlaybooks()]);
    if (page === "appearance") $("startup").checked = Boolean((await ipc("account.startup")).enabled);
    if (page === "acp") {
      await Promise.all([graphBusy ? undefined : loadGraphs(),loadIdes(),loadModels()]);
      fitGraph();
    }
    if (page === "lab") {
      const catalog = await loadModels();
      if (page === "lab") await window.TetherArenaRadar?.onEnterPage(catalog);
    }
    if (page === "connect") void pollViewer();
  }
  document.querySelectorAll("button[data-page],[data-go]").forEach(node => node.addEventListener("click",guarded(() => openPage(node.dataset.page || node.dataset.go))));
  click("brand", event => { event.preventDefault(); return openPage("connect"); });
  function openDialog(id) { if (!$(id).open) $(id).showModal(); }
  document.querySelectorAll("[data-dialog]").forEach(node => node.addEventListener("click",guarded(() =>
    node.dataset.dialog === "keys" ? openKeys() : openDialog(node.dataset.dialog))));
  document.querySelectorAll("[data-close]").forEach(node => node.addEventListener("click",() => node.closest("dialog").close()));
  function modalResult(id) {
    const dialog = $(id);
    dialog.returnValue = "";
    openDialog(id);
    return new Promise(resolve => dialog.addEventListener("close",() => resolve(dialog.returnValue === "accept"),{once:true}));
  }
  async function askText(label,value) {
    showLocalized("prompt-title",label);
    $("prompt-value").value = value;
    const result = modalResult("prompt-dialog");
    $("prompt-value").select();
    return await result ? val("prompt-value") : null;
  }
  function askConfirm(message) {
    showLocalized("confirm-message",message);
    return modalResult("confirm-dialog");
  }
  document.addEventListener("keydown",event => {
    if (event.key !== "Escape" || document.querySelector("dialog[open]")) return;
    if (page === "acp" && !$("node-popover").hidden) closeInspector();
    setDrawer(false);
    setAcpMenu(false);
    $("node-picker").hidden = true;
    $("languages").hidden = true;
    $("language-menu").setAttribute("aria-expanded","false");
  });
  document.addEventListener("pointerdown",event => {
    if (document.querySelector("dialog[open]")) return;
    const target = event.target;
    if (!$("acp-menu").hidden && !target.closest("#acp-menu,#acp-more")) setAcpMenu(false);
    if (!$("node-picker").hidden && !target.closest("#node-picker,#add-node")) $("node-picker").hidden = true;
    if (!$("languages").hidden && !target.closest("#languages,#language-menu")) {
      $("languages").hidden = true;
      $("language-menu").setAttribute("aria-expanded","false");
    }
    if (page === "acp" && !$("node-popover").hidden && !target.closest("#node-popover,.graph-node,.zoom")) {
      closeInspector();
    }
  });
  segmented("pair-mode",value => { press("pair-mode",value); $("pair-qr").hidden = value !== "qr"; $("pair-manual").hidden = value !== "manual"; });
  press("pair-mode","qr");
  click("manual-invite",makeQr);
  click("invite-code",async () => { await makeQr(); if (invite?.code_9digit || invite?.invite_code) await copy(String(invite.code_9digit || invite.invite_code)); else if (invite?.qr_payload) await copy(invite.qr_payload); });
  click("copy-code", () => copy($("pc-code").textContent.replace(/\D/g,"")));
  click("pc-refresh",loadShare);
  click("share-refresh",loadShare);
  click("open-viewer",() => { $("viewer-panel").hidden = !$("viewer-panel").hidden; if (!$("viewer-panel").hidden) void pollViewer(); });
  click("quick-loopback",async () => {
    $("viewer-panel").hidden = false;
    $("viewer-panel").scrollIntoView({block:"start"});
    await connect("loopback");
  });
  click("pc-indicator",() => page === "connect" ? toggleSharing() : openPage("connect"));
  click("control-pc",async () => {
    const target = val("control-address").trim();
    if (!target) return;
    $("viewer-panel").hidden = false;
    const digits = target.replace(/[\s-]/g, "");
    if (/^\d{9}$/.test(digits)) {
      const peers = asList(await ipc("viewer.scan"),"peers","hosts");
      const peer = peers.find(item => String(item.pc_code_9digit ?? item.code_9digit ?? item.code ?? "").replace(/\D/g,"") === digits);
      if (!peer) throw new Error(t("PC code was not found on this network."));
      $("address").value = peer.address;
    } else {
      $("address").value = target;
    }
    $("viewer-panel").scrollIntoView({block:"start"});
    $("ticket").value = "";
    deviceId = undefined;
    $("use-relay").checked = false;
    $("ticket").focus();
  });

  let workspacePath = "";
  let connectModelGroups = {};
  async function loadIdes() {
    const scan = await optional("ide.scan") || await ipc("ide.detect");
    ideTargets = asList(scan,"targets","ides");
    workspacePath = scan.workspacePath || scan.workspace_path || scan.workspace || scan.cwd || "";
    renderWorkspace();
    renderIdes(); renderGraph();
  }
  function renderWorkspace() {
    show("workspace", workspacePath ? t("Workspace") + " · " + workspacePath : "");
    renderProjectButton();
  }
  function ideState(ide) {
    if (ide.installed === false || ide.status_badge === "Not installed") return "Not installed";
    if (ide.linked || ide.connected) return "Connected";
    if (ide.running || ide.live) return "Live";
    if (ide.installed === true) return "Installed · Closed";
    return ide.detected ? "Detected" : "Closed";
  }
  function renderIdes() {
    function ideButton(ide) {
      const state = ideState(ide);
      const models = connectModelGroups[ide.id] || [];
      const model = models.find(item => item.is_default) ||
        (ide.id === "claude_code" || models.length === 1 ? models[0] : undefined);
      const node = button([ide.name || ide.id,ide.installed && model?.id,t(state)].filter(Boolean).join(" · "), async () => {
        if (state !== "Connected") await linkIdes([ide.id]);
        await savePrefs({active_ide:ide.id});
      });
      node.className = "ide-pill" + (state === "Connected" || state === "Live" ? " live" : "");
      node.classList.toggle("not-installed",state === "Not installed");
      node.disabled = state === "Closed" || state === "Not installed";
      node.setAttribute("aria-pressed",String(prefs.active_ide === ide.id));
      return node;
    }
    const order = ["Connected","Live","Installed · Closed","Detected","Closed","Not installed"];
    const sorted = [...ideTargets].sort((a,b) => order.indexOf(ideState(a)) - order.indexOf(ideState(b)));
    for (const id of ["ide-list","drawer-ides"]) $(id).replaceChildren(...sorted.map(ideButton));
  }
  async function linkIdes(targets) {
    if (!targets.length) { notify(t("No IDEs detected.")); return; }
    const result = await ipc("ide.link",{targets});
    const errors = asList(result,"targets").filter(item => item.error).map(item => item.name + " · " + item.error);
    if (errors.length) notify(errors.join("\n"),true);
    await loadIdes();
  }
  click("ide-link", () => linkIdes(ideTargets.filter(item => ["Live","Installed · Closed","Detected"].includes(ideState(item))).map(item => item.id)));
  function setDrawer(open) {
    $("drawer").hidden = !open;
    $("drawer-open").setAttribute("aria-expanded",String(open));
  }
  async function showDrawer() { setDrawer(true); await Promise.all([loadIdes(),loadSessions()]); }
  click("drawer-open",() => $("drawer").hidden ? showDrawer() : setDrawer(false));
  click("chat-drawer",showDrawer);
  click("drawer-close",() => setDrawer(false));
  click("drawer-refresh",showDrawer);
  click("pinned-only", event => { event.target.setAttribute("aria-pressed",String(event.target.getAttribute("aria-pressed") !== "true")); renderSessions(); });
  click("drawer-new",async () => { await openPage("chat"); await createChat(); });
  segmented("feedback-category",value => { category = value; press("feedback-category",value); });
  press("feedback-category",category);
  $("feedback").addEventListener("submit",guarded(async event => {
    event.preventDefault();
    await ipc("prefs.feedback",{category,contact:val("feedback-contact").trim(),message:val("feedback-message").trim()});
    event.target.reset(); notify(t("Feedback sent."));
  }));
  const legal = {
    terms:["Security Terms","Pair devices you trust. Revoke access when a device is lost or no longer needs access."],
    privacy:["Privacy Policy","Manage paired devices, stored chats, and personal voices from this app. Clearing local data removes these records from this PC."],
    licenses:["Third-Party Licenses","See the distributed license files for third-party notices."]
  };
  document.querySelectorAll("[data-legal]").forEach(node => node.addEventListener("click",() => {
    const [title,copy] = legal[node.dataset.legal];
    $("legal-copy").replaceChildren(element("h3",t(title)),element("p",t(copy)));
    openDialog("legal");
  }));
  let invite;
  let kvmLinks = [];
  let kvmPeers = [];
  let localPcId;
  let sharingEnabled = false;
  let privacyEnabled = false;
  let displayState = {};
  let pairedDevices = [];
  let relayState = {};
  async function loadShare(prepareInvite = true) {
    const [state, displays, kvm, discovery] = await Promise.all([getOverview(), ipc("share.displays"), ipc("share.kvm.get"), optional("share.discovery")]);
    connectModelGroups = state.model_catalog?.groups ?? state.assistant?.model_catalog?.groups ?? {};
    renderIdes();
    displayState = displays;
    localPcId = state.pc_id;
    sharingEnabled = Boolean(state.sharing);
    privacyEnabled = Boolean(state.privacy);
    renderSharingButtons();
    $("lan-address").value = discovery?.lan_address || state.lan_addrs?.[0] ||
      (state.lan_addresses?.[0] ? state.lan_addresses[0] + ":19420" : "");
    $("copy-lan").disabled = !val("lan-address");
    for (const id of ["virtual-enable", "virtual-disable", "toggle-privacy", "clip-push", "clip-pull"]) $(id).disabled = !state.sharing;
    if (!state.sharing) {
      invite = null;
      $("qr").hidden = true;
      show("lan-addresses", "");
    }
    shareIndicator(state.sharing);
    show("share-state", state.sharing ? t("Active") : state.sharing_error || t("Paused"));
    show("pc-caption", state.pc_name || "");
    renderQr();
    $("pair-lan-check").hidden = !state.sharing || !$("lan-address").value;
    $("pair-pc-id").hidden = !localPcId;
    show("pair-pc-id", localPcId ? t("PC ID") + " · " + localPcId.slice(0,8) : "");
    const digits = String(state.pc_code_9digit ?? state.pc_code ?? "").replace(/\D/g, "");
    show("pc-code", /^\d{9}$/.test(digits) ? digits.match(/.{3}/g).join("  ") : "—");
    $("copy-code").disabled = !/^\d{9}$/.test(digits);
    if (prepareInvite !== false && state.sharing && (!invite || Date.parse(invite.expires_at) <= Date.now())) await makeQr();
    choose("local-display", (displays.displays || []).filter(item => !item.is_virtual), item => item.id, displayLabel, displays.active_display_id);
    renderDisplays();
    const mesh = kvm.mesh ?? kvm;
    $("kvm-enable").checked = Boolean(mesh.enabled);
    $("clip-enable").checked = Boolean(mesh.clipboard_sync_enabled);
    kvmLinks = mesh.peers || [];
    renderLinks();
  }
  let qrRequest;
  let shareToggle;
  function makeQr() {
    if (qrRequest) return qrRequest;
    qrRequest = (async () => {
      if (!sharingEnabled) {
        await ipc("share.set", {enabled:true});
        sharingEnabled = true;
        await loadShare(false);
      }
      invite = await ipc("share.invite", {ttl_sec:300});
      renderQr(); renderInvite();
    })().finally(() => { qrRequest = undefined; });
    return qrRequest;
  }
  function renderQr() {
    $("qr").hidden = !invite?.qr_svg;
    if (invite?.qr_svg) $("qr").src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(invite.qr_svg);
    else $("qr").removeAttribute("src");
    $("qr-placeholder").hidden = !$("qr").hidden;
    $("qr-start-sharing").hidden = sharingEnabled || !$("qr").hidden;
    showLocalized("qr-empty", sharingEnabled ? "Preparing invite…" : "Sharing is off");
  }
  click("generate-qr", makeQr);
  click("qr-start-sharing",makeQr);
  click("copy-lan",() => copy(val("lan-address")));
  click("copy-qr", async () => {
    if (!sharingEnabled || !invite?.qr_payload || Date.parse(invite.expires_at) <= Date.now()) await makeQr();
    if (invite?.qr_payload) await copy(invite.qr_payload);
  });
  function renderSharingButtons() {
    show("toggle-sharing", t(sharingEnabled ? "Pause sharing" : "Start sharing"));
    show("toggle-privacy", t(privacyEnabled ? "Privacy: On" : "Privacy: Off"));
    $("toggle-privacy").setAttribute("aria-pressed", String(privacyEnabled));
  }
  function renderDisplays() {
    show("rollback-status", t(displayState.rollback_guard_armed ? "Display topology rollback is armed." : "Display topology rolls back when a session ends.") +
      (displayState.vdd_ready === false ? " " + t("Virtual display driver unavailable.") : ""));
  }
  function renderInvite() {
    if (!invite) return;
    const expires = Date.parse(invite.expires_at);
    show("lan-addresses", [(invite.lan_addrs || []).join(" · "), Number.isFinite(expires) ? t("Expires") + " " + new Date(expires).toLocaleTimeString(language) : ""].filter(Boolean).join(" · "));
    if (!$("lan-address").value) $("lan-address").value = invite.lan_addrs?.[0] || "";
    $("copy-lan").disabled = !val("lan-address");
    $("pair-lan-check").hidden = !sharingEnabled || !$("lan-address").value;
  }
  async function toggleSharing() {
    if (qrRequest || shareToggle) return;
    shareToggle = true;
    try {
      try { await ipc("share.toggle"); }
      catch (error) { if (!missingMethod(error)) throw error; await ipc("share.set", {enabled:!sharingEnabled}); }
      finally { await loadShare(); }
    } finally { shareToggle = false; }
  }
  click("toggle-sharing",toggleSharing);
  click("toggle-privacy", async () => {
    try { await ipc("share.privacy.toggle"); }
    catch (error) { if (!missingMethod(error)) throw error; await ipc("share.privacy", {enabled:!privacyEnabled}); }
    finally { await loadShare(); }
  });
  change("local-display", () => ipc("share.display.active", { display_id: val("local-display") }));
  for (const [id, enabled] of [["virtual-enable", true], ["virtual-disable", false]]) {
    click(id, async () => { await ipc("share.display.virtual", { preset: val("preset"), enabled }); await loadShare(); });
  }
  function renderLinks() {
    list("kvm-edges", kvmLinks, link => [
      element("span", link.peer_name + " · " + t(link.edge)),
      button(t("Remove"), () => { kvmLinks = kvmLinks.filter(item => item !== link); renderLinks(); }),
    ], t("No screen edges configured."));
  }
  click("kvm-scan", async () => {
    kvmPeers = (await ipc("viewer.scan")).filter(peer => peer.host_id !== localPcId);
    choose("kvm-peer", kvmPeers, peer => peer.host_id, peer => peer.host_name);
    if (!kvmPeers.length) notify("No PCs appeared on this network.");
  });
  click("kvm-add", () => {
    const peer = kvmPeers.find(item => item.host_id === val("kvm-peer"));
    if (!peer) throw new Error("Scan LAN and select a PC first.");
    const edge = val("kvm-edge");
    kvmLinks = kvmLinks.filter(link => link.edge !== edge && link.peer_host_id !== peer.host_id);
    kvmLinks.push({ peer_host_id: peer.host_id, peer_name: peer.host_name, os_platform: "windows", edge, status: "configured" });
    renderLinks();
  });
  click("kvm-save", async () => {
    await ipc("share.kvm.set", { enabled: on("kvm-enable"), clipboard_sync_enabled: on("clip-enable"), peers: kvmLinks });
    await loadShare();
  });
  click("clip-push", async () => {
    const data_b64 = base64(new TextEncoder().encode(await navigator.clipboard.readText()));
    const payload = { mime: "text/plain", data_b64 };
    await ipc("share.clipboard.set", payload);
    if (stream.connected) await ipc("viewer.control", { action: "kvm_clipboard", ...payload, seq: Date.now() });
    notify("Clipboard text shared.");
  });
  click("clip-pull", async () => {
    const { clipboard } = await ipc("share.clipboard.get");
    if (!clipboard || clipboard.mime !== "text/plain") throw new Error("No shared text is available.");
    await copy(new TextDecoder().decode(fromBase64(clipboard.data_b64)));
  });

  let scannedPeers;
  function renderScanResults() {
    if (!scannedPeers) return;
    list("scan-results", scannedPeers, peer => [
      element("span", peer.host_name + " · " + peer.address),
      button(t("Select"), () => { $("address").value = peer.address; $("use-relay").checked = false; $("ticket").focus(); }),
    ], t("No PCs appeared on this network."));
  }
  click("scan", async () => {
    scannedPeers = await ipc("viewer.scan");
    renderScanResults();
  });

  let deviceId;
  let mode;
  let stream = {};
  let lastFrame = null;
  let painting = false;
  let paintTimer;
  let inputQueue = Promise.resolve();
  let lastMouse = 0;
  const keys = new Set();
  const buttons = new Set();
  const canvas = $("canvas");
  const context = canvas.getContext("2d", { alpha: false });

  click("redeem", async () => {
    const code = JSON.parse(val("pair-code"));
    if (!val("address") && code.lan_addrs?.length) $("address").value = code.lan_addrs[0];
    const result = await ipc("viewer.pair", { address: val("address"), invite: code });
    $("ticket").value = result.peer_ticket;
    $("use-relay").checked = false;
    $("pair-code").value = "";
    deviceId = result.device_id;
    notify("PC paired. Connect when ready.");
  });
  click("viewer-connect", () => connect("remote"));
  click("loopback", () => connect("loopback"));
  click("disconnect", async () => {
    await releaseInput();
    await ipc("viewer.disconnect");
    mode = null;
    showViewer({ connected: false });
  });
  change("sharp", () => mode ? connect(mode) : undefined);
  change("remote-display", () => ipc("viewer.control", { action: "switch_monitor", display_id: val("remote-display") }));
  change("remote-privacy", () => ipc("viewer.control", { action: "toggle_privacy", enabled: on("remote-privacy") }));
  async function connect(kind) {
    await releaseInput();
    lastFrame = null;
    showViewer({ connected: false });
    showLocalized("viewer-state", "Connecting…");
    try {
      const quality = { sharp: on("sharp"), high_quality: on("high-quality") };
      const result = kind === "loopback" ? await ipc("viewer.loopback", quality)
        : await ipc("viewer.connect", { address: val("address"), ticket: val("ticket"), device_id: deviceId, relay: on("use-relay"), ...quality });
      mode = kind;
      showViewer(result.status);
      void pollViewer();
    } catch (error) {
      mode = null;
      showViewer({ connected: false, error: error.message });
      throw error;
    }
  }
  function showViewer(status) {
    const session = stream.session_id;
    stream = status;
    updateStatus();
    show("hud", (status.rtt_ms ?? "—") + " ms · " + (status.fps ?? 0) + " FPS");
    if (status.connected) show("encryption", "E2EE" + (status.negotiated?.chroma_444 ? " · 4:4:4" : ""));
    else showLocalized("encryption", "Disconnected");
    $("viewer-state").hidden = status.connected && lastFrame !== null && !status.notice;
    showLocalized("viewer-state", status.error || status.notice || (status.connected ? "Waiting for first frame…" : "Connect to a PC to view the screen."));
    if (!status.connected) context.clearRect(0, 0, canvas.width, canvas.height);
    for (const id of ["remote-display", "remote-privacy", "send-ime"]) $(id).disabled = !status.connected;
    if (session !== status.session_id) {
      const displays = status.displays || [];
      choose("remote-display", displays, item => item.id, displayLabel, displays.find(item => item.active)?.id);
      $("remote-privacy").checked = false;
    }
  }
  async function pollViewer() {
    clearTimeout(paintTimer);
    if (painting || (page !== "connect" || $("viewer-panel").hidden) || !stream.connected) return;
    painting = true;
    const expected = stream.session_id;
    try {
      const result = await ipc("viewer.poll", { seq: lastFrame });
      if (stream.session_id !== expected) return;
      if (result.frame && result.status.connected) {
        const image = new Image();
        image.src = "data:image/jpeg;base64," + result.frame.jpeg;
        await image.decode();
        if (stream.session_id !== expected) return;
        if (canvas.width !== image.width || canvas.height !== image.height) { canvas.width = image.width; canvas.height = image.height; }
        context.drawImage(image, 0, 0);
        lastFrame = result.frame.seq;
      }
      showViewer(result.status);
    } catch (error) { notify(error.message, true); }
    finally {
      painting = false;
      if (page === "connect" && !$("viewer-panel").hidden && stream.connected) paintTimer = setTimeout(pollViewer, 30);
    }
  }
  function sendInput(event) {
    if (stream.connected) inputQueue = inputQueue.then(() => ipc("viewer.input", event)).catch(error => notify(error.message, true));
  }
  function point(event) {
    const rect = canvas.getBoundingClientRect();
    const unit = x => Math.max(0, Math.min(1, x));
    return { x: unit((event.clientX - rect.left) / rect.width), y: unit((event.clientY - rect.top) / rect.height) };
  }
  const mouseButton = index => ["left", "middle", "right", "x1", "x2"][index];
  canvas.addEventListener("pointermove", event => {
    if (performance.now() - lastMouse < 35) return;
    lastMouse = performance.now();
    sendInput({ kind: "mouse_move", ...point(event) });
  });
  canvas.addEventListener("pointerdown", event => {
    const button = mouseButton(event.button);
    if (!stream.connected || !button) return;
    canvas.focus(); canvas.setPointerCapture(event.pointerId);
    buttons.add(button);
    sendInput({ kind: "mouse_btn", pressed: true, button, ...point(event) });
  });
  canvas.addEventListener("pointerup", event => {
    const button = mouseButton(event.button);
    if (buttons.delete(button)) sendInput({ kind: "mouse_btn", pressed: false, button, ...point(event) });
  });
  canvas.addEventListener("pointercancel", () => { void releaseInput(); });
  canvas.addEventListener("contextmenu", event => event.preventDefault());
  canvas.addEventListener("wheel", event => {
    if (!stream.connected) return;
    event.preventDefault();
    sendInput({ kind: "wheel", dx: Math.round(-event.deltaX), dy: Math.round(-event.deltaY) });
  }, { passive: false });
  for (const type of ["keydown", "keyup"]) {
    canvas.addEventListener(type, event => {
      if (!stream.connected || event.isComposing || event.key === "Tab") return;
      event.preventDefault();
      const pressed = type === "keydown";
      if (pressed) keys.add(event.code); else keys.delete(event.code);
      sendInput({ kind: "key", code: event.code, pressed,
        modifiers: { ctrl: event.ctrlKey, alt: event.altKey, shift: event.shiftKey, meta: event.metaKey } });
    });
  }
  function releaseInput() {
    for (const code of keys) sendInput({ kind: "key", code, pressed: false });
    for (const button of buttons) sendInput({ kind: "mouse_btn", button, pressed: false });
    keys.clear(); buttons.clear();
    return inputQueue;
  }
  canvas.addEventListener("blur", () => { void releaseInput(); });
  async function sendIme() {
    const text = val("ime");
    if (!text.trim()) return;
    await ipc("viewer.input", { kind: "text", text });
    $("ime").value = "";
  }
  click("send-ime", sendIme);
  $("ime").addEventListener("keydown", guarded(event => {
    if (event.key === "Enter" && !event.isComposing && event.keyCode !== 229 && stream.connected) return sendIme();
  }));


  let catalog;
  let clones = [];
  let sample;
  let recording;
  let systemVoices = [];
  async function loadVoices() {
    catalog ??= await ipc("voice.catalog");
    const windows = await optional("voice.system_voices");
    systemVoices = asList(windows, "voices");
    const result = await ipc("voice.clone.list");
    clones = result.slots;
    choose("language", catalog.languages, item => item.id, item => languageNames[item.id] || item.label, val("language") || language);
    voiceOptions();
    list("clones", clones, clone => [
      element("span", clone.name + " · " + t("Raw WAV purged")),
      button(t("Remove"), async () => { await ipc("voice.clone.delete", { id: clone.id }); await loadVoices(); }),
    ]);
  }
  function voiceOptions() {
    const lang = val("language") || language;
    const items = [...systemVoices.filter(item => !item.lang || item.lang.startsWith(lang)).map(item => ({...item, voice_id: item.voice_id ?? item.id})), ...catalog.voices.filter(item => item.lang === lang),
      ...clones.filter(item => item.lang === lang).map(item => ({ voice_id: item.id, name: item.name + " · " + t("Personal") }))];
    choose("voice-profile", items, item => item.voice_id, item => item.name);
  }
  change("language", voiceOptions);
  click("speak", async () => {
    if (!val("speech-text").trim()) $("speech-text").value = t("Hello! I’m your TetherPane assistant. How can I help?",val("language") || language);
    const result = await speakText(val("speech-text"), on("speech-muted"));
    const card = result.transcript_card || {display_text:redactText(val("speech-text")),redacted:true};
    show("transcript", card.display_text);
    if (card.redacted) showLocalized("transcript-meta", "Credentials redacted");
    else show("transcript-meta", card.voice_id);
    $("copy-transcript").disabled = false;
  });
  click("speech-stop", stopSpeech);
  click("copy-transcript", () => copy($("transcript").textContent));
  change("voice-file", () => { sample?.fill(0); sample = null; });
  async function voicePayload() {
    if (sample) return base64(sample);
    const file = $("voice-file").files[0];
    if (!file || file.size > 48 * 1024 * 1024) throw new Error("Record a sample or choose a WAV file smaller than 48 MiB.");
    return base64(new Uint8Array(await file.arrayBuffer()));
  }
  click("transcribe", async () => {
    const result = await ipc("voice.stt", { audio_wav_b64: await voicePayload(), lang: val("language") });
    if (result.text) show("stt-output", result.text);
    else showLocalized("stt-output", "No speech energy detected.");
  });
  click("clone", async () => {
    const voice = await ipc("voice.clone.create", { audio_wav_b64: await voicePayload(), lang: val("language"), name: val("clone-name") });
    sample?.fill(0); sample = null;
    $("voice-file").value = "";
    await loadVoices();
    notify(voice.raw_audio_deleted ? "Personal voice created. Raw WAV purged." : "Personal voice created.");
  });
  click("record", async () => {
    if (recording) return stopRecording();
    try { await startRecording("voice"); } catch { $("voice-file").click(); }
  });
  let micStarting = false;
  async function startRecording(source) {
    if (micStarting || recording) return;
    micStarting = true;
    try {
      const mic = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1 } });
      let audio;
      try {
        audio = new AudioContext({ sampleRate: 16000 });
        const input = audio.createMediaStreamSource(mic);
        const processor = audio.createScriptProcessor(4096, 1, 1);
        const muted = audio.createGain();
        muted.gain.value = 0;
        const blocks = [];
        processor.onaudioprocess = event => blocks.push(new Float32Array(event.inputBuffer.getChannelData(0)));
        input.connect(processor); processor.connect(muted); muted.connect(audio.destination);
        await audio.resume();
        recording = { mic, audio, processor, blocks, source, timer: setTimeout(guarded(stopRecording), 30000) };
        $("chat-mic").setAttribute("aria-pressed", String(source === "chat"));
        updateStatus();
        show("record", t("Stop recording"));
      } catch (error) {
        mic.getTracks().forEach(track => track.stop());
        if (audio) await audio.close();
        throw error;
      }
    } finally { micStarting = false; }
  }
  async function stopRecording(discard = false) {
    if (!recording) return;
    const { mic, audio, processor, blocks, timer, source } = recording;
    recording = null;
    clearTimeout(timer);
    processor.disconnect();
    mic.getTracks().forEach(track => track.stop());
    await audio.close();
    $("chat-mic").setAttribute("aria-pressed", "false");
    updateStatus();
    show("record", t("Record sample"));
    if (source === "chat") recognition?.stop();
    if (discard === true) { blocks.forEach(block => block.fill(0)); return; }
    const length = blocks.reduce((sum, block) => sum + block.length, 0);
    const bytes = new Uint8Array(44 + length * 2);
    const info = new DataView(bytes.buffer);
    const write = (offset, label) => bytes.set(new TextEncoder().encode(label), offset);
    write(0, "RIFF"); info.setUint32(4, bytes.length - 8, true); write(8, "WAVEfmt ");
    info.setUint32(16, 16, true); info.setUint16(20, 1, true); info.setUint16(22, 1, true);
    info.setUint32(24, audio.sampleRate, true); info.setUint32(28, audio.sampleRate * 2, true);
    info.setUint16(32, 2, true); info.setUint16(34, 16, true); write(36, "data");
    info.setUint32(40, length * 2, true);
    let offset = 44;
    for (const block of blocks) {
      for (const x of block) { info.setInt16(offset, Math.round(Math.max(-1, Math.min(1, x)) * 32767), true); offset += 2; }
      block.fill(0);
    }
    if (source === "chat") {
      try { await transcribeChat(bytes); } finally { bytes.fill(0); }
      return;
    }
    sample?.fill(0); sample = bytes;
    $("voice-file").value = "";
    show("record", t("Record sample"));
    notify("Sample ready.");
  }



  let conversation;
  let chats = [];
  let sessions = [];
  let sending = false;
  let activeChatMode = "agent";
  press("chat-mode",activeChatMode);
  segmented("chat-mode",value => {
    activeChatMode = value;
    press("chat-mode",value);
    return savePrefs({talk_mode:value === "talk" ? "assistant" : "agent"});
  });
  async function loadChats(selected) {
    const includeArchived = on("include-archived");
    const items = asList(await ipc("chat.list",{include_archived:includeArchived || Boolean(selected)}),"chats","sessions");
    chats = items.filter(item => includeArchived || !item.archived || item.id === selected);
    const options = chats.length ? chats : [{id:"",title:t("New conversation")}];
    choose("chats",options,item => item.id,item => (item.starred ? "★ " : "") + item.title,selected);
    await showChat();
  }
  const sessionTitle = item => item.title?.trim() || item.name?.trim() || t("Conversation");
  async function loadSessions() {
    const [discovered, local] = await Promise.all([
      optional("ide.sessions"),
      ipc("chat.list",{include_archived:on("include-archived")})
    ]);
    const localChats = asList(local,"chats","sessions");
    const localTitles = new Set(localChats.map(sessionTitle));
    const external = asList(discovered,"sessions").filter(item =>
      item.source === "antigravity" && !localTitles.has(sessionTitle(item)));
    sessions = [...localChats,...external];
    renderSessions();
  }
  let openingExternal = false;
  async function openExternalSession(title, control) {
    if (openingExternal) return;
    openingExternal = true;
    control.disabled = true;
    try {
      const result = await ipc("chat.list",{include_archived:true});
      const matches = asList(result,"chats","sessions").filter(item => sessionTitle(item) === title);
      const chat = matches.find(item => !item.archived) || matches[0] || await ipc("chat.create",{title});
      await openPage("chat",chat.id);
    } finally {
      control.disabled = false;
      openingExternal = false;
    }
  }
  function renderSessions() {
    const pinnedOnly = $("pinned-only").getAttribute("aria-pressed") === "true";
    list("drawer-sessions",sessions.filter(item => !pinnedOnly || item.pinned),item => {
      const {id} = item;
      const title = sessionTitle(item);
      const external = item.source === "antigravity";
      const open = button(title,event => external ? openExternalSession(title,event.currentTarget) : openPage("chat",id));
      open.className = "session-title";
      if (external) return [open,element("span","IDE","badge session-ide")];
      return [
        open,
        button(t(item.pinned ? "Unpin" : "Pin"),async () => { await ipc("chat.pin",{id,enabled:!item.pinned}); await loadSessions(); }),
        button(t("Rename"),async () => {
          const title = await askText("Conversation name",item.title || "");
          if (title?.trim()) { await ipc("chat.rename",{id,title:title.trim()}); await loadSessions(); if (page === "chat") await loadChats(); }
        }),
        button(t("Delete"),async () => {
          if (!await askConfirm("Delete this conversation?")) return;
          await ipc("chat.delete",{id}); await loadSessions(); if (page === "chat") await loadChats();
        }),
        button(t(item.starred ? "Unstar" : "Star"),async () => { await ipc("chat.star",{id,enabled:!item.starred}); await loadSessions(); }),
        button(t(item.archived ? "Unarchive" : "Archive"),async () => { await ipc("chat.archive",{id,enabled:!item.archived}); await loadSessions(); if (page === "chat") await loadChats(); })
      ];
    },t("No conversations yet."));
  }
  function renderMessages() {
    const target = $("messages");
    target.replaceChildren();
    for (const message of conversation?.messages || []) {
      const attachment = message.attachment;
      if (attachment) {
        const chip = element("div",undefined,"entry");
        chip.append(element("span",attachment.name + " · " + t("SHA-256 verified")),button(t("Save"),() => download(attachment)));
        target.append(chip);
        continue;
      }
      if (message.role === "assistant") {
        const card = element("div",undefined,"message assistant");
        card.append(transcriptCard(message.content,message.transcript_card));
        target.append(card);
      } else {
        target.append(element("div",message.content,"message " + message.role));
      }
    }
    if (!target.firstChild) {
      const blank = element("div",undefined,"blank-chat");
      const orb = element("div",undefined,"orb");
      const wave = document.createElementNS("http://www.w3.org/2000/svg","svg");
      wave.setAttribute("viewBox","0 0 64 64");
      const line = document.createElementNS(wave.namespaceURI,"path");
      line.setAttribute("d","M6 32h8l5-13 8 25 8-30 8 27 6-9h9");
      line.setAttribute("fill","none"); line.setAttribute("stroke","currentColor"); line.setAttribute("stroke-width","2"); line.setAttribute("stroke-linecap","round");
      wave.append(line); orb.append(wave);
      const starters = element("div",undefined,"row chat-starters");
      for (const prompt of ["Summarize what’s on screen (OCR)","Check PC hardware & connected IDEs","Draft a step-by-step plan for my task"]) {
        starters.append(button(t(prompt),async () => {
          if (sending) return;
          $("message").value = t(prompt);
          await sendChat();
        }));
      }
      blank.append(orb,element("p",t("Ready to assist — Tap Mic, speak, or type a message below")),starters);
      target.append(blank);
    }
    target.scrollTop = target.scrollHeight;
  }
  function redactText(value) {
    return String(value ?? "").replace(/\b(?:Bearer\s+[^\s]+|(?:sk|tpa)[-_][A-Za-z0-9_-]{12,}|(?:api[_ -]?key|password|token)\s*[:=]\s*[^\s,;]+)/gi,"[•••]");
  }
  function transcriptCard(text,transcript) {
    const card = element("div",undefined,"transcript");
    const displayed = redactText(transcript?.display_text || text);
    const actions = element("div",undefined,"row");
    actions.append(element("span",t("Redacted"),"badge"),button(t("Copy"),() => copy(displayed)), button(t("Speak"),() => speakText(displayed)),button(t("Stop"),stopSpeech));
    card.append(element("output",displayed),actions);
    return card;
  }
  async function showChat() {
    const id = val("chats");
    const next = id ? await ipc("chat.get",{id}) : null;
    if (val("chats") !== id) return;
    conversation = next;
    renderMessages();
  }
  change("chats",showChat);
  change("include-archived",loadSessions);
  async function createChat() {
    const created = await ipc("chat.create",{title:t("New conversation")});
    await loadChats(created.id);
    return created;
  }
  click("chat-new",createChat);
  async function speakText(text,muted = false) {
    const epoch = ++speechEpoch;
    clearTimeout(speechTimer);
    const play = prefs.play_on_pc !== false;
    speaking = play && !muted;
    updateStatus();
    let duration = 0;
    try {
      const voice_id = val("voice-profile") || undefined;
      const result = await ipc("voice.speak",{text,lang:val("language") || language,voice_id,play,muted});
      if (result.played && result.wav_b64) {
        const bytes = fromBase64(result.wav_b64.slice(0,60));
        if (bytes.length >= 44) {
          const header = new DataView(bytes.buffer);
          duration = 1000 * header.getUint32(40,true) / header.getUint32(28,true);
        }
      }
      if (!duration && result.played) duration = Number(result.duration_ms);
      return result;
    } finally {
      if (speechEpoch === epoch) {
        const finish = () => { speaking = false; updateStatus(); };
        if (Number.isFinite(duration) && duration > 0) speechTimer = setTimeout(finish,Math.min(duration,60000));
        else finish();
      }
    }
  }
  async function stopSpeech() {
    ++speechEpoch;
    clearTimeout(speechTimer);
    try { await ipc("voice.stop"); } finally { speaking = false; updateStatus(); }
  }
  async function sendChat() {
    const content = val("message").trim();
    if (!content || sending) return;
    const select = $("chat-model");
    const selected = modelOptions.get(select.selectedOptions[0]);
    sending = true;
    $("send-chat").disabled = true;
    try {
      const thread = conversation || await createChat();
      const {id,messages:history} = thread;
      await ipc("chat.message",{id,content});
      if (val("message").trim() === content) $("message").value = "";
      await showChat();
      const reply = await ipc("brain.reply",{
        prompt:content,history,active_ide:prefs.active_ide,mode:activeChatMode,
        model:selected?.id,agent:selected?.agent,provider:selected?.provider
      },discoveryTimeout + 180000);
      if (reply.reply_text) {
        await ipc("chat.message",{id,role:"assistant",content:reply.reply_text});
        await showChat();
        if (prefs.auto_speak) await speakText(redactText(reply.reply_text));
      }
    } finally { sending = false; $("send-chat").disabled = false; }
  }
  click("send-chat",sendChat);
  $("message").addEventListener("keydown",guarded(async event => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) { event.preventDefault(); await sendChat(); }
  }));
  async function transcribeChat(bytes) {
    const result = await ipc("voice.stt",{audio_wav_b64:base64(bytes),lang:language,hint_text:recognitionHint});
    if (!result.text) { notify(t("No speech energy detected.")); return; }
    $("message").value = [$("message").value,result.text].filter(Boolean).join(" ");
    $("message").focus();
  }
  let recognitionHint = "";
  let recognition;
  function startSpeechHint() {
    recognitionHint = "";
    if (!window.webkitSpeechRecognition) return;
    try {
      recognition = new window.webkitSpeechRecognition();
      if (!("processLocally" in recognition)) { recognition = undefined; return; }
      recognition.processLocally = true;
      recognition.lang = language;
      recognition.onresult = event => { recognitionHint = Array.from(event.results,result => result[0].transcript).join(" "); };
      recognition.start();
    } catch { recognition = undefined; }
  }
  let heldMic;
  const micButton = $("chat-mic");
  async function startChatMic() {
    if (recording || micStarting) return;
    if (micDevices === 0) { $("chat-wav").click(); return; }
    try { await startRecording("chat"); startSpeechHint(); }
    catch { $("chat-wav").click(); }
  }
  micButton.addEventListener("pointerdown", guarded(async event => {
    if (event.button !== 0 || heldMic) return;
    const hold = {id:event.pointerId,released:false};
    heldMic = hold;
    micButton.setPointerCapture(hold.id);
    await startChatMic();
    if (hold.released && recording?.source === "chat") await stopRecording();
  }));
  for (const type of ["pointerup","pointercancel","lostpointercapture"]) {
    micButton.addEventListener(type,guarded(async event => {
      if (heldMic?.id !== event.pointerId) return;
      heldMic.released = true;
      heldMic = undefined;
      if (recording?.source === "chat") await stopRecording();
    }));
  }
  click("chat-mic",event => {
    if (event.detail !== 0) return;
    return recording?.source === "chat" ? stopRecording() : startChatMic();
  });
  change("chat-wav",async event => {
    const file = event.target.files[0];
    if (!file) return;
    if (file.size > 48 * 1024 * 1024) throw new Error(t("WAV file is too large."));
    const bytes = new Uint8Array(await file.arrayBuffer());
    recognitionHint = "";
    try { await transcribeChat(bytes); } finally { bytes.fill(0); event.target.value = ""; }
  });
  document.querySelectorAll("[data-file]").forEach(node => node.addEventListener("click",() => {
    $("chat-file").accept = node.dataset.file; $("chat-file").click();
  }));
  change("chat-file",async event => {
    const file = event.target.files[0];
    if (!file) return;
    const id = (conversation || await createChat()).id;
    const sha256 = file.size <= 5242880 && crypto.subtle ? Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",await file.arrayBuffer())),byte => byte.toString(16).padStart(2,"0")).join("") : undefined;
    const upload = await ipc("media.begin",{chat_id:id,filename:file.name,size:file.size,sha256});
    try {
      for (let offset = 0; offset < file.size; offset += 1048576) {
        const data_b64 = base64(new Uint8Array(await file.slice(offset,offset + 1048576).arrayBuffer()));
        await ipc("media.chunk",{upload_id:upload.upload_id,offset,data_b64});
      }
      await ipc("media.finish",{upload_id:upload.upload_id,sha256});
    } catch (error) { await optional("media.cancel",{upload_id:upload.upload_id}); throw error; }
    finally { event.target.value = ""; }
    await showChat();
  });
  async function loadBrain(overrides = {}) {
    const state = await ipc("assistant.status",{},discoveryTimeout);
    statusProviders = configuredKeys(state.configured_providers);
    const brain = state.brain ?? {};
    $("brain-source").value = overrides.source ?? (prefs.brain_mode === "byok" ? "byok" : brain.source || "local");
    $("brain-provider").value = overrides.provider ?? brain.provider ?? "gemini";
    $("brain-model").value = overrides.model ?? brain.model ?? "";
    $("brain-key").value = "";
  }
  async function openKeys(overrides) {
    await loadBrain(overrides);
    openDialog("keys");
  }
  click("brain-save",async () => {
    const source = val("brain-source");
    await ipc("brain.configure",{source,provider:val("brain-provider"),model:val("brain-model"),api_key:val("brain-key")});
    $("brain-key").value = "";
    $("keys").close();
    press("brain-mode",source === "byok" ? "byok" : "agent");
    $("open-keys").hidden = source !== "byok";
    await savePrefs({brain_mode:source === "byok" ? "byok" : "agent"});
    if (page === "acp" || page === "chat") await loadModels();
  });
  let hardware;
  async function loadHardware() {
    hardware = await optional("system.hardware") || {};
    micDevices = Array.isArray(hardware.mic_devices) ? hardware.mic_devices.length : hardware.mic_devices;
    renderHardware();
  }
  function renderHardware() {
    const info = [["GPU",hardware?.gpu_name ?? hardware?.gpu],["VRAM",hardware?.vram_mb," MB"],
      ["RAM",hardware?.ram_mb," MB"],["FREE DISK",hardware?.free_disk_gb," GB"],
      ["OCR Languages",(hardware?.ocr_languages || []).join(", ") || t("Unavailable")]];
    $("hardware").replaceChildren(...info.map(([label,value,unit]) => {
      const box = element("div");
      box.append(element("small",t(label)),element("strong",["number","string"].includes(typeof value) ? value + (unit || "") : "—"));
      return box;
    }));
  }
  click("hardware-refresh",loadHardware);
  click("test-ocr",async () => { const result = await ipc("desktop.ocr"); show("ocr-text",result.text ?? result.ocr_text ?? "—"); });
  let tools = [];
  let activeTool;
  async function loadAssistant() {
    tools = asList(await ipc("mcp.list"),"tools");
    $("tools-list").replaceChildren(...tools.map(tool => {
      const pill = button(tool.name,() => openTool(tool));
      pill.className = "ide-pill";
      return pill;
    }));
  }
  function openTool(tool) {
    activeTool = tool;
    show("tool-description",tool.description || "");
    show("tool-result","");
    const schema = tool.inputSchema || tool.input_schema || {};
    const inputs = Object.entries(schema.properties || {}).map(([name,definition]) => {
      const label = element("label",name);
      const input = element(definition.type === "object" || definition.type === "array" ? "textarea" : "input");
      if (input.tagName === "INPUT") input.type = ({integer:"number",number:"number",boolean:"checkbox"})[definition.type] || "text";
      input.name = name; input.dataset.type = definition.type || "string";
      input.required = (schema.required || []).includes(name) && input.type !== "checkbox";
      if (definition.description) input.placeholder = definition.description;
      label.append(input);
      return label;
    });
    $("tool-parameters").replaceChildren(...inputs);
    openDialog("tool-sheet");
  }
  click("copy-mcp",() => copy("TetherPane.exe --mcp"));
  $("mcp-form").addEventListener("submit",guarded(async event => {
    event.preventDefault();
    const args = {};
    for (const input of $("tool-parameters").querySelectorAll("input,textarea")) {
      if (input.type === "checkbox") args[input.name] = input.checked;
      else if (input.value) args[input.name] = ["number","integer","object","array"].includes(input.dataset.type) ? JSON.parse(input.value) : input.value;
    }
    const result = await ipc("mcp.call",{name:activeTool.name,arguments:args});
    show("tool-result",asList(result?.result ?? result,"content").map(item => item.text).filter(Boolean).join("\n") || t("Tool finished."));
  }));

  async function download(attachment) {
    const chunks = [];
    for (let offset = 0; offset < attachment.size;) {
      const data = await ipc("media.read", { sha256: attachment.sha256, offset });
      if (data.next_offset <= offset || data.size !== attachment.size) throw new Error("Attachment data is incomplete.");
      chunks.push(fromBase64(data.data_b64)); offset = data.next_offset;
    }
    const url = URL.createObjectURL(new Blob(chunks));
    const link = element("a");
    link.href = url; link.download = attachment.name; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  }


  let playbookState;
  async function loadPlaybooks() {
    playbookState = await ipc("playbook.list");
    renderPlaybooks();
  }
  function renderPlaybooks() {
    if (!playbookState) return;
    const { playbooks, staged_count } = playbookState;
    list("playbook-list", playbooks, item => [element("span", item.target + " · " + t("Verified"))],
      staged_count ? `${staged_count} ${t("contributions staged for review.")}` : t("No verified playbooks installed."));
  }
  for (const [id, install] of [["playbook-verify", false], ["playbook-install", true]]) {
    click(id, async () => {
      const key = val("playbook-key").trim();
      await ipc("playbook.verify", { manifest: JSON.parse(val("playbook-manifest")), trusted_keys: key ? [key] : undefined, install });
      await loadPlaybooks();
      notify(install ? "Verified playbook installed." : "Ed25519 signature verified.");
    });
  }
  click("playbook-stage", async () => {
    await ipc("playbook.contribute", { kind: val("playbook-kind"), target: val("playbook-target"), anchors: JSON.parse(val("playbook-anchors")) });
    $("playbook-anchors").value = "";
    await loadPlaybooks();
    notify("Structural anchors scrubbed and staged.");
  });

  async function loadAccount() {
    const [devices, relay, startup] = await Promise.all([
      ipc("share.devices"), ipc("share.relay.status"), ipc("account.startup"),
    ]);
    $("startup").checked = startup.enabled;
    relayState = relay;
    pairedDevices = asList(devices,"devices");
    renderDevices();
  }
  function renderDevices() {
    const statuses = new Map([["paired", "Paired"], ["active", "Active"], ["revoked", "Revoked"]]);
    show("relay-state", relayState.attached ? t("Attached") : relayState.last_error || t("No relay attached"));
    list("devices", pairedDevices, device => [
      element("span", device.device_name + " · " + t(statuses.get(device.status) ?? "Connected")),
      button(t(device.device_lock_enforced ? "Unlock" : "Device Lock"), async () => {
        await ipc("share.device.lock", { id: device.device_id, enabled: !device.device_lock_enforced }); await loadAccount();
      }),
      button(t("Revoke"), async () => {
        if (!await askConfirm("Revoke this device’s access?")) return;
        await ipc("share.device.revoke", { id: device.device_id }); await loadAccount();
      }),
    ], t("No devices paired."));
  }
  change("startup", async () => {
    try { await ipc("account.startup", { enabled: on("startup") }); } finally { await loadAccount(); }
  });
  click("relay-attach", async () => {
    await ipc("share.relay.attach", { relay_url: val("relay-url"), relay_ticket: val("relay-ticket") });
    $("relay-ticket").value = "";
    await Promise.all([loadAccount(),loadShare()]);
  });
  click("relay-detach", async () => { await ipc("share.relay.detach"); await loadAccount(); });
  click("clear", async () => {
    await stopRecording(true);
    await prefWrites;
    await ipc("account.clear");
    invite = undefined;
    conversation = undefined;
    chats = [];
    sessions = [];
    playbookState = undefined;
    $("playbook-list").replaceChildren();
    sample?.fill(0); sample = null; mode = null;
    $("ticket").value = "";
    $("speech-text").value = "";
    $("copy-transcript").disabled = true;
    showLocalized("transcript", "Your redacted transcript appears here.");
    show("transcript-meta", "");
    showViewer({ connected: false });
    $("clear-dialog").close();
    try { localStorage.removeItem("tetherpane-prefs"); } catch {}
    await loadPrefs();
    graphCache = [];
    graph = undefined;
    await openPage("connect");
    notify("Local data cleared.");
  });



  const nodeKinds = [
    ["text","Root Trigger","↳","#8e9df5"],["coordinator","Branch Coordinator (Lead)","⌘","#9ea4f9"],
    ["agent","Branch Executor (Agent)","↯","#6cccc2"],["tool","Tools & MCP (Tool)","⚙","#57b9a8"],
    ["redact","Review & Loop (QA)","✓","#e9ad66"],["build","Package & Build","▣","#eda06d"],
    ["gate","Manual Approval (Gate)","◇","#d3a8e8"],["output","Output · Summary","↗","#78cba5"],
    ["image","Image Generation","▧","#d6a7d9"],["api","Third-Party API","⌁","#a6a2ee"]
  ];
  const defaultName = "Default workflow";
  const nodeDefaults = [
    ["coordinator","1. Plan"],
    ["agent","2. Execute"],
    ["output","3. Verify (QA)"]
  ];
  const defaultNodeLabels = new Set(nodeDefaults.map(([,label]) => label));
  const graphId = () => crypto.randomUUID?.() ?? Date.now().toString(36) + Math.random().toString(36).slice(2);
  const positions = [[0,96],[276,96],[552,96]];
  let graphCache = [];
  let graph;
  let graphBusy = false;
  let graphDrag;
  let selectedNodeId;
  let view = {x:0,y:0,scale:1};
  let graphLog = [];
  const graphEdits = new Map();
  const svgNS = "http://www.w3.org/2000/svg";
  const modelGroupLabels = {
    codex:"Codex CLI",agy_cli:"Antigravity",claude_code:"Claude Code",gemini_cli:"Gemini CLI",
    opencode:"OpenCode CLI",goose_cli:"Goose CLI",auggie_cli:"Auggie CLI",ollama:"Ollama",lmstudio:"LM Studio",
    openai:"OpenAI (API Key)",anthropic:"Anthropic (API Key)",gemini:"Gemini (API Key)"
  };
  const byokProviders = new Set(["openai","anthropic","gemini"]);
  const modelOptions = new WeakMap();
  let modelCatalog = [];
  let catalogProviders = [];
  let workflowResult;

  function pathBaseName(path) {
    const clean = String(path || "").trim().replace(/[\\/]+$/,"");
    if (!clean) return "";
    const parts = clean.split(/[\\/]/);
    return parts[parts.length - 1] || clean;
  }
  function renderProjectButton() {
    const btn = $("project");
    const full = (graph?.project || workspacePath || "").trim();
    const name = pathBaseName(full);
    btn.textContent = name ? "📁 " + name : t("Project");
    btn.title = full;
  }
  function setAcpMenu(open) {
    const menu = $("acp-menu");
    menu.hidden = !open;
    $("acp-more").setAttribute("aria-expanded",String(open));
    if (open) $("node-picker").hidden = true;
  }
  click("acp-more",() => setAcpMenu($("acp-menu").hidden));
  $("acp-menu").addEventListener("click",event => {
    if (event.target.closest("button")) setAcpMenu(false);
  });

  function configuredKeys(value) {
    if (Array.isArray(value)) return value;
    return Object.keys(value || {}).filter(key => value[key] === true);
  }
  async function loadModels(catalog) {
    catalog ??= await optional("model.catalog",{},discoveryTimeout);
    const state = catalog?.groups ? undefined : await optional("assistant.status",{},discoveryTimeout);
    const data = catalog?.groups ? catalog : state?.model_catalog;
    if (!data?.groups) throw new Error("Model catalog unavailable.");
    modelCatalog = Object.entries(data.groups).flatMap(([group,models]) =>
      asList(models).filter(model => typeof model?.id === "string" && model.id.trim() &&
        !/^(auto|_custom|_mixed|undefined|null)$/i.test(model.id))
        .map(model => ({...model,group})));
    catalogProviders = configuredKeys(data.configured_providers ?? state?.configured_providers);
    renderChatModel();
    renderDockModel();
    renderInspector();
    return data;
  }
  function canonicalAgent(id) { return id === "antigravity" ? "agy_cli" : id === "claude" ? "claude_code" : id; }
  function belongsToAgent(item,agent) {
    const id = canonicalAgent(agent);
    return item.agent ? canonicalAgent(item.agent) === id :
      canonicalAgent(item.group) === id || canonicalAgent(item.provider) === id;
  }
  function catalogModel({model,agent,provider} = {}) {
    const matches = modelCatalog.filter(item => item.id === model);
    if (agent) {
      const owned = matches.filter(item => belongsToAgent(item,agent));
      return owned.find(item => item.provider === provider) || owned[0];
    }
    return matches.find(item => !item.agent && item.group === provider && item.provider === provider) ||
      matches.find(item => item.provider === provider) || matches[0];
  }
  function agentName(id) {
    if (!id) return t("Auto");
    const key = canonicalAgent(id);
    return (ideTargets.find(ide => ide.id === id) || ideTargets.find(ide => ide.id === key))?.name ||
      t(modelGroupLabels[key] || id);
  }
  function selectedNode() { return graph?.nodes.find(node => node.id === selectedNodeId); }
  function nodeTitle(node) {
    if (node.label) return defaultNodeLabels.has(node.label) ? t(node.label) : node.label;
    return t(nodeType(node)[1]);
  }
  function buildModelOptions(select,agent = "") {
    const groups = new Map();
    const seen = new Set();
    for (const item of modelCatalog) {
      if (agent && !belongsToAgent(item,agent)) continue;
      const key = agent ? item.id : JSON.stringify([item.id,canonicalAgent(item.agent),item.provider]);
      if (seen.has(key)) continue;
      seen.add(key);
      if (!groups.has(item.group)) {
        const group = element("optgroup");
        group.label = t(modelGroupLabels[item.group] || item.group);
        groups.set(item.group,group);
      }
      const label = typeof item.label === "string" ? item.label.trim() : "";
      const option = new Option(label && !/^(undefined|null)$/i.test(label) ? label : item.id,item.id);
      modelOptions.set(option,item);
      groups.get(item.group).append(option);
    }
    select.replaceChildren(new Option(t("Auto (Follow Agent)"),"auto"),...groups.values(),
      new Option(t("Custom model ID…"),"_custom"));
  }
  function selectModelOption(select,config) {
    if (!config?.model || config.model === "auto") {
      select.value = "auto";
      return;
    }
    const item = catalogModel(config);
    const index = item ? [...select.options].findIndex(option => modelOptions.get(option) === item) : -1;
    if (index >= 0) select.selectedIndex = index;
    else if (item && select.id === "popover-model" && config.agent &&
      [...select.options].some(option => option.value === item.id)) select.value = item.id;
    else select.value = "_custom";
  }
  function renderChatModel() {
    const select = $("chat-model");
    const selected = modelOptions.get(select.selectedOptions[0]);
    buildModelOptions(select);
    select.options[select.options.length - 1].remove();
    const config = selected && {model:selected.id,agent:selected.agent,provider:selected.provider};
    if (config && catalogModel(config)) selectModelOption(select,config);
  }
  function renderModelPresets(node) {
    const select = $("popover-model");
    buildModelOptions(select,node.config?.agent);
    selectModelOption(select,node.config);
    const custom = $("inspector-model-custom");
    custom.value = node.config?.model === "auto" ? "" : node.config?.model || "";
    custom.hidden = select.value !== "_custom";
  }
  function renderDockModel() {
    const select = $("dock-model");
    buildModelOptions(select);
    const configs = (graph?.nodes || []).map(node => node.config || {});
    const identity = config => !config.model || config.model === "auto" ? "auto" :
      catalogModel(config) ?? JSON.stringify([config.model,config.agent,config.provider]);
    if (new Set(configs.map(identity)).size > 1) {
      select.add(new Option(t("Mixed models"),"_mixed"));
      select.value = "_mixed";
    } else {
      selectModelOption(select,configs[0]);
    }
    select.disabled = graphBusy;
  }
  change("dock-model",async () => {
    if (!graph || graphBusy) return;
    const active = graph;
    const select = $("dock-model");
    const item = modelOptions.get(select.selectedOptions[0]);
    let model = select.value;
    if (model === "_mixed") return;
    if (model === "_custom") {
      const current = [...new Set(active.nodes.map(node => node.config?.model || ""))];
      const seed = current.length === 1 && current[0] !== "auto" ? current[0] : "";
      const entered = await askText("Custom Model ID",seed);
      if (graph !== active || graphBusy) return;
      if (!entered?.trim()) { renderDockModel(); return; }
      model = entered.trim();
    }
    for (const node of active.nodes) {
      const agent = item?.agent || (model === "auto" || item ? "" : node.config?.agent || "");
      node.config = {...node.config,model:model === "auto" ? "" : model,agent,provider:item?.provider || ""};
    }
    graph.dirty = true;
    renderGraph();
  });
  function directModelProvider(config,item) {
    if (!config?.model || config.model === "auto" || config.agent || item?.agent) return "";
    const provider = item?.provider || config.provider;
    return byokProviders.has(provider) && (!item || item.group === provider) ? provider : "";
  }
  function renderKeyStatus(node) {
    const item = catalogModel(node.config);
    const provider = directModelProvider(node.config,item);
    const claude = node.config?.agent === "claude_code" || node.config?.provider === "claude_code" ||
      (item && belongsToAgent(item,"claude_code"));
    const offline = claude && (ideTargets.find(ide => ide.id === "claude_code")?.endpoint_reachable === false ||
      item?.reachable === false);
    const keyRequired = provider && !catalogProviders.includes(provider);
    $("inspector-key-row").hidden = !offline && !keyRequired;
    $("inspector-key-row").classList.toggle("warning",Boolean(offline));
    $("inspector-key-btn").hidden = offline || !keyRequired;
    show("inspector-key-status",offline ? t("Local proxy offline") : keyRequired ? t("API key required") : "");
  }
  function positionPopover() {
    const popover = $("node-popover");
    const node = selectedNode();
    if (popover.hidden || !node || page !== "acp") return;
    const card = [...$("nodes").children].find(item => item.dataset.nodeId === node.id);
    if (!card) return;
    const acpRect = $("acp").getBoundingClientRect();
    if (!acpRect.width || !acpRect.height) return;
    const cardRect = card.getBoundingClientRect();
    popover.style.maxHeight = "";
    const popWidth = popover.offsetWidth || Math.min(300,acpRect.width - 24);
    const naturalHeight = Math.min(popover.scrollHeight || popover.offsetHeight || 220,acpRect.height - 24);
    const cardCenterX = (cardRect.left - acpRect.left) + cardRect.width / 2;
    const maxLeft = Math.max(12,acpRect.width - popWidth - 12);
    const left = Math.max(12,Math.min(maxLeft,cardCenterX - popWidth / 2));
    const toolbar = document.querySelector(".graph-toolbar");
    const minTop = toolbar ? (toolbar.offsetTop + toolbar.offsetHeight + 8) : 12;
    const belowTop = (cardRect.bottom - acpRect.top) + 8;
    const availBelow = acpRect.height - 12 - belowTop;
    const availAbove = (cardRect.top - acpRect.top - 8) - minTop;
    const dockClearLimit = acpRect.height - 68;
    let top;
    let maxHeight;
    if (belowTop + naturalHeight <= dockClearLimit) {
      top = Math.max(12,belowTop);
      maxHeight = acpRect.height - 12 - top;
    } else if (availAbove >= naturalHeight) {
      maxHeight = Math.max(120,availAbove);
      top = Math.max(12,(cardRect.top - acpRect.top) - naturalHeight - 8);
    } else if (belowTop + naturalHeight <= acpRect.height - 12) {
      top = Math.max(12,belowTop);
      maxHeight = acpRect.height - 12 - top;
    } else if (availAbove > availBelow && availAbove >= 120) {
      maxHeight = Math.max(120,availAbove);
      const usedHeight = Math.min(naturalHeight,maxHeight);
      top = Math.max(12,(cardRect.top - acpRect.top) - usedHeight - 8);
    } else if (availBelow >= 120) {
      top = Math.max(12,belowTop);
      maxHeight = Math.max(120,availBelow);
    } else {
      maxHeight = Math.max(120,acpRect.height - 24);
      top = Math.max(12,Math.min(acpRect.height - Math.min(naturalHeight,maxHeight) - 12,belowTop));
    }
    popover.style.left = Math.round(left) + "px";
    popover.style.top = Math.round(top) + "px";
    popover.style.maxHeight = Math.round(maxHeight) + "px";
  }
  function renderInspector() {
    const node = selectedNode();
    $("node-popover").hidden = !node;
    if (!node) return;
    show("popover-title",nodeTitle(node));
    $("popover-fields").disabled = graphBusy;
    $("inspector-label").value = node.label ? (defaultNodeLabels.has(node.label) ? t(node.label) : node.label) : "";
    const agent = node.config?.agent || "";
    const choices = [{id:"",name:t("Default / Auto")}];
    for (const ide of ideTargets) {
      if (ide.installed !== true) continue;
      const name = [ide.name || ide.id,t(ideState(ide)),ide.configured_model].filter(Boolean).join(" · ");
      choices.push({id:ide.id,name});
    }
    const installedAgent = choices.find(item => item.id === agent) ||
      choices.find(item => canonicalAgent(item.id) === canonicalAgent(agent));
    if (!installedAgent) choices.push({id:agent,name:agentName(agent)});
    choose("node-agent",choices,item => item.id,item => item.name,installedAgent?.id || agent);
    renderModelPresets(node);
    $("inspector-prompt").value = node.config?.prompt || "";
    $("inspector-gate").checked = Boolean(node.requires_gate);
    $("inspector-delete").disabled = graph.nodes.length <= 1;
    renderKeyStatus(node);
    const meta = graph.node_meta?.[node.id];
    const currentResult = workflowResult?.graph === graph ? workflowResult : undefined;
    const error = meta?.error || (graph.nodes.length === 1 ? currentResult?.error : "");
    const output = error || graph.node_outputs?.[node.id];
    const text = typeof output === "string" ? output : output == null ? "" : JSON.stringify(output,null,2);
    const duration = meta?.duration_ms ?? (graph.nodes.length === 1 ? currentResult?.durationMs : undefined);
    const stats = [
      Number.isFinite(meta?.tokens) && !error ? meta.tokens + " " + t("tok") : "",
      Number.isFinite(duration) ? (duration / 1000).toLocaleString(language,{maximumFractionDigits:2}) + " s" : "",
    ].filter(Boolean).join(" · ");
    $("popover-output-wrap").hidden = !text.trim() && !stats;
    $("popover-output-wrap").classList.toggle("warning",Boolean(error));
    $("popover-output-meta").hidden = !stats;
    $("popover-copy-output").disabled = !text.trim();
    show("popover-output-meta",stats);
    show("popover-output",text);
    positionPopover();
  }
  let inspectorTrigger;
  function openInspector(node,field,trigger,key = "card") {
    if (trigger) inspectorTrigger = {id:node.id,field,key};
    const changingNode = selectedNodeId !== node.id;
    selectedNodeId = node.id;
    setAcpMenu(false);
    $("node-picker").hidden = true;
    if (changingNode) $("node-more-options").open = false;
    for (const card of $("nodes").children) card.classList.toggle("selected",card.dataset.nodeId === node.id);
    renderInspector();
    if (field === "model") {
      $(val("popover-model") === "_custom" ? "inspector-model-custom" : "popover-model").focus({preventScroll:true});
    } else if (field) {
      $(field).focus({preventScroll:true});
    }
  }
  function toggleNodePopover(node,key,field,card) {
    if (!$("node-popover").hidden && selectedNodeId === node.id && inspectorTrigger?.key === key) {
      closeInspector();
      return;
    }
    openInspector(node,field,card,key);
  }
  function closeInspector() {
    const prev = inspectorTrigger;
    inspectorTrigger = undefined;
    selectedNodeId = undefined;
    $("node-popover").hidden = true;
    for (const card of $("nodes").children) card.classList.remove("selected");
    if (page === "acp" && prev) {
      const card = [...$("nodes").children].find(item => item.dataset.nodeId === prev.id);
      (card?.querySelector(prev.field === "model" ? ".node-model" : ".node-agent") || $("graph")).focus({preventScroll:true});
    }
  }
  click("popover-close",closeInspector);
  click("popover-copy-output",() => copy($("popover-output").textContent));
  $("node-more-options").addEventListener("toggle",positionPopover);
  function editNode(update) {
    const node = selectedNode();
    if (!node || graphBusy) return;
    update(node);
    graph.dirty = true;
    show("popover-title",nodeTitle(node));
    const card = [...$("nodes").children].find(item => item.dataset.nodeId === node.id);
    if (card) updateNodeCard(card,node);
    renderKeyStatus(node);
    renderDockModel();
    positionPopover();
  }
  $("inspector-label").addEventListener("input",() => editNode(node => { node.label = val("inspector-label"); }));
  $("inspector-prompt").addEventListener("input",() => editNode(node => { node.config = {...node.config,prompt:val("inspector-prompt")}; }));
  change("inspector-gate",() => editNode(node => { node.requires_gate = on("inspector-gate"); }));
  change("node-agent",() => editNode(node => {
    const agent = val("node-agent");
    const config = node.config || {};
    const compatible = catalogModel({...config,agent});
    const model = agent && !compatible ? "" : config.model || "";
    node.config = {...config,agent,model,provider:compatible?.provider || ""};
    renderModelPresets(node);
  }));
  change("popover-model",() => {
    const select = $("popover-model");
    const model = select.value;
    const customInput = $("inspector-model-custom");
    if (model === "_custom") {
      customInput.hidden = false;
      positionPopover();
      customInput.focus();
      customInput.select();
      return;
    }
    const item = modelOptions.get(select.selectedOptions[0]);
    editNode(node => {
      const agent = node.config?.agent || item?.agent || "";
      node.config = {...node.config,model:model === "auto" ? "" : model,agent,provider:item?.provider || ""};
      renderInspector();
    });
  });
  $("inspector-model-custom").addEventListener("input",() => editNode(node => {
    node.config = {...node.config,model:val("inspector-model-custom").trim(),provider:""};
  }));
  click("inspector-apply-all",() => {
    const node = selectedNode();
    if (!node || graphBusy) return;
    const {agent = "",model = "",provider = ""} = node.config || {};
    for (const step of graph.nodes) step.config = {...step.config,agent,model,provider};
    graph.dirty = true;
    closeInspector();
    renderGraph();
    notify("Model settings applied to all steps.");
  });
  click("inspector-key-btn",() => {
    const config = selectedNode()?.config;
    const provider = directModelProvider(config,catalogModel(config));
    if (provider) return openKeys({source:"byok",provider,model:config.model});
  });
  function newGraph(name = defaultName,seed = true) {
    const nodes = seed ? nodeDefaults.map(([kind,label],index) => ({id:graphId(),kind,label,config:{x:positions[index][0],y:positions[index][1]}})) : [];
    const edges = nodes.slice(1).map((node,i) => ({source:nodes[i].id,target:node.id}));
    return {draftId:graphId(),name,nodes,edges,auto_approve:true,status:"idle",dirty:true};
  }
  async function loadGraphs() {
    const backend = asList(await ipc("workflow.list"),"workflows");
    if (graphBusy) return;
    const selected = graph?.id || graph?.draftId;
    const local = graphCache.filter(item => !item.id || item.dirty);
    graphCache = [...backend.filter(item => !local.some(draft => draft.id === item.id)).map(item => ({...item,...graphEdits.get(item.id)})),...local];
    if (!graphCache.length) graphCache.push(newGraph());
    graph = graphCache.find(item => (item.id || item.draftId) === selected) || graphCache[0];
    updateGraphs();
  }
  function updateGraphs() {
    choose("workflows",graphCache,item => item.draftId || item.id,item => item.name === defaultName ? t(defaultName) : item.name,graph.draftId || graph.id);
    $("auto-approve").checked = graph.auto_approve !== false;
    $("unlimited-loops").checked = graph.loop_limit === null;
    $("loop-limit").value = graph.loop_limit ?? 3;
    $("loop-limit").disabled = on("unlimited-loops");
    renderGraph();
  }
  function nodePosition(node,i) {
    return {x:Number(node.config?.x ?? positions[i]?.[0] ?? (i % 4) * 272),y:Number(node.config?.y ?? positions[i]?.[1] ?? Math.floor(i / 4) * 260)};
  }
  function nodeType(node) {
    return nodeKinds.find(item => item[0] === (node.config?.visual_kind || node.kind)) || [node.kind,node.label || node.kind,"◇","#9899bd"];
  }
  function updateNodeCard(card,node) {
    const [, ,glyph] = nodeType(node);
    card.querySelector("h3").textContent = glyph + " " + nodeTitle(node);
    for (const [key,value] of [["agent",agentName(node.config?.agent)],["model",node.config?.model || t("Auto")]]) {
      const chip = card.querySelector(".node-" + key);
      const label = t(key === "agent" ? "Agent" : "Model") + " · " + value;
      chip.textContent = key === "model" ? label + " ▾" : label;
      chip.title = label;
    }
    const result = graph.node_outputs?.[node.id];
    card.querySelector("p").textContent = typeof result === "string" ? result : result != null ? JSON.stringify(result) :
      node.config?.prompt || node.config?.text || t("Awaiting input");
    showNodeBadge(card,node);
  }
  function showNodeBadge(card,node) {
    const waiting = graph.paused_node_id === node.id;
    const done = (graph.executed_nodes || []).includes(node.id);
    const failed = graph.node_meta?.[node.id]?.error;
    const badge = graphBusy ? "Running" : failed ? "Failed" : waiting ? "Gate" : done ? "Done" :
      node.kind === "gate" || node.requires_gate ? "Gate" : "Idle";
    const status = card.querySelector(".badge");
    status.textContent = t(badge);
    status.classList.toggle("online",done);
  }
  const nodeTokens = node => graph.node_meta?.[node.id]?.tokens ?? node.tokens ?? 0;
  function renderGraph() {
    const submit = $("workflow-form").querySelector('button[type="submit"]');
    submit.disabled = graphBusy;
    submit.querySelector("span").textContent = t(graphBusy ? "Running…" : "Send");
    if (!graph) return;
    for (const id of ["workflows","workflow-new","workflow-rename","workflow-delete","add-node","workflow-rollback","dock-model"]) $(id).disabled = graphBusy;
    const nodes = graph.nodes.map((node,i) => {
      const [kind,,,color] = nodeType(node);
      const pos = nodePosition(node,i);
      const card = element("article",undefined,"graph-node");
      card.dataset.nodeId = node.id;
      card.classList.toggle("selected",node.id === selectedNodeId);
      card.style.setProperty("--node-color",color);
      card.style.left = pos.x + "px"; card.style.top = pos.y + "px";
      const head = element("header",undefined,"spread");
      const waiting = graph.paused_node_id === node.id;
      head.append(element("h3"),element("span",undefined,"badge"));
      head.addEventListener("pointerdown",event => {
        if (event.button !== 0) return;
        graphDrag = {node,x:event.clientX,y:event.clientY,origin:pos,card};
        $("graph").setPointerCapture(event.pointerId);
        event.preventDefault();
      });
      card.addEventListener("click",event => {
        if (!event.target.closest("header,button")) openInspector(node,undefined,card,"card");
      });
      const chips = element("div",undefined,"node-chips");
      for (const [key,field] of [["agent","node-agent"],["model","model"]]) {
        const chip = button("",() => toggleNodePopover(node,key,field,card));
        chip.type = "button";
        chip.className = "node-chip node-" + key;
        chip.setAttribute("aria-controls","node-popover");
        chips.append(chip);
      }
      card.append(head,chips,element("p"));
      if (waiting) {
        const approve = button(t("Approve Gate"),approveGate);
        approve.disabled = graphBusy;
        card.append(approve);
      }
      if (kind === "redact") {
        const ports = element("div",undefined,"row");
        ports.append(element("span",t("Approved") + " ○","port approved"),element("span",t("Reject (Loop)") + " ○","port loop"));
        card.append(ports);
      }
      card.append(element("footer",String(nodeTokens(node)) + " " + t("tok")));
      updateNodeCard(card,node);
      return card;
    });
    $("nodes").replaceChildren(...nodes);
    show("token-count",t("Total") + " · " + (graph.total_tokens ?? graph.nodes.reduce((sum,node) => sum + Number(nodeTokens(node)),0)) + " " + t("tok"));
    renderProjectButton();
    renderDockModel();
    renderEdges(); renderLog(); renderInspector();
  }
  function renderEdges() {
    const byId = new Map(graph.nodes.map((node,i) => [node.id,{...nodePosition(node,i),kind:nodeType(node)[0]}]));
    const paths = graph.edges.flatMap(edge => {
      const from = byId.get(edge.source), to = byId.get(edge.target);
      if (!from || !to) return [];
      const path = document.createElementNS(svgNS,"path");
      const loop = edge.branch === "reject" || edge.branch === "loop";
      const className = loop ? "loop" : edge.branch === "approved" || from.kind === "redact" ? "approved" : "";
      if (className) path.setAttribute("class",className);
      if (loop) {
        const x = from.x + 68, y = from.y, tx = to.x + 154, ty = to.y;
        const arch = Math.min(y,ty) - 88;
        path.setAttribute("d",`M ${x} ${y} C ${x} ${arch}, ${tx} ${arch}, ${tx} ${ty}`);
      } else {
        const x = from.x + 221, y = from.y + 80, tx = to.x, ty = to.y + 80, spread = Math.max(28,Math.abs(tx - x) * .35);
        path.setAttribute("d","M " + x + " " + y + " C " + (x+spread) + " " + y + ", " + (tx-spread) + " " + ty + ", " + tx + " " + ty);
      }
      return [path];
    });
    $("edges").replaceChildren(...paths);
  }
  function renderView() {
    $("world").style.transform = "translate(" + view.x + "px," + view.y + "px) scale(" + view.scale + ")";
    show("zoom-value",Math.round(view.scale * 100) + "%");
    positionPopover();
  }
  function fitGraph() {
    const toolbar = document.querySelector(".graph-toolbar");
    $("acp").style.setProperty("--toolbar-bottom",toolbar.offsetTop + toolbar.offsetHeight + 12 + "px");
    const viewport = $("graph").getBoundingClientRect();
    if (!viewport.width) return;
    if (!graph?.nodes.length) { view = {x:35,y:150,scale:1}; renderView(); return; }
    const coords = graph.nodes.map(nodePosition);
    const hasLoop = graph.edges.some(edge => edge.branch === "reject" || edge.branch === "loop");
    const loX = Math.min(...coords.map(item => item.x));
    const loY = Math.min(...coords.map(item => item.y)) - (hasLoop ? 72 : 0);
    const width = Math.max(...coords.map(item => item.x)) - loX + 222;
    const height = Math.max(...coords.map(item => item.y)) - loY + 180;
    const reserved = toolbar.offsetHeight + 28;
    const bottom = 78;
    const scale = Math.max(.15,Math.min(1,(viewport.width - 52) / width,(viewport.height - reserved - bottom) / height));
    view = {x:(viewport.width - width * scale) / 2 - loX * scale,y:reserved + Math.max(5,(viewport.height - reserved - bottom - height * scale) * .42) - loY * scale,scale};
    renderView();
  }
  function zoomGraph(factor,x,y) {
    const scale = Math.min(2.5,Math.max(.15,view.scale * factor));
    const ratio = scale / view.scale;
    view = {x:x - (x - view.x) * ratio,y:y - (y - view.y) * ratio,scale};
    renderView();
  }
  for (const [id,factor] of [["zoom-out",.85],["zoom-in",1.18]]) click(id,() => zoomGraph(factor,$("graph").clientWidth / 2,$("graph").clientHeight / 2));
  click("fit",fitGraph);
  const graphToolbar = document.querySelector(".graph-toolbar");
  new ResizeObserver(() => {
    if (page !== "acp") return;
    $("acp").style.setProperty("--toolbar-bottom",graphToolbar.offsetTop + graphToolbar.offsetHeight + 12 + "px");
    positionNodePicker();
    positionPopover();
  }).observe(graphToolbar);
  new ResizeObserver(() => {
    if (page !== "acp") return;
    positionNodePicker();
    positionPopover();
  }).observe($("acp"));
  window.addEventListener("resize",() => {
    if (page !== "acp") return;
    positionNodePicker();
    positionPopover();
  });
  $("graph").addEventListener("wheel",event => {
    if (event.target.closest(".graph-node p")) return;
    event.preventDefault();
    const box = $("graph").getBoundingClientRect();
    zoomGraph(Math.exp(-event.deltaY * .0016),event.clientX - box.left,event.clientY - box.top);
  },{passive:false});
  $("graph").addEventListener("pointerdown",event => {
    if (event.button !== 0 || event.target.closest(".graph-node")) return;
    graphDrag = {x:event.clientX,y:event.clientY,origin:{x:view.x,y:view.y}};
    $("graph").setPointerCapture(event.pointerId);
  });
  $("graph").addEventListener("pointermove",event => {
    if (!graphDrag) return;
    const dx = event.clientX - graphDrag.x, dy = event.clientY - graphDrag.y, {node,origin,card} = graphDrag;
    if (node) {
      if (graphBusy || (!graphDrag.moved && Math.hypot(dx,dy) < 4)) return;
      graphDrag.moved = true;
      const x = origin.x + dx / view.scale, y = origin.y + dy / view.scale;
      node.config = {...node.config,x,y}; graph.dirty = true;
      card.style.left = x + "px"; card.style.top = y + "px";
      renderEdges();
      if (node.id === selectedNodeId) positionPopover();
    } else {
      view.x = origin.x + dx; view.y = origin.y + dy; renderView();
    }
  });
  $("graph").addEventListener("pointerup",() => {
    const drag = graphDrag;
    graphDrag = undefined;
    if (drag?.node && !drag.moved) openInspector(drag.node,undefined,drag.card,"card");
  });
  for (const type of ["pointercancel","lostpointercapture"]) $("graph").addEventListener(type,() => { graphDrag = undefined; });
  function addStep(kind,source) {
    const origin = source ? nodePosition(source,graph.nodes.indexOf(source)) : {x:0,y:-245};
    let y = origin.y + 245;
    const occupied = graph.nodes.map(nodePosition);
    while (occupied.some(pos => Math.abs(pos.x - origin.x) < 222 && Math.abs(pos.y - y) < 224)) y += 245;
    const node = {id:graphId(),kind,config:{x:origin.x,y}};
    if (source) graph.edges.push({source:source.id,target:node.id});
    graph.nodes.push(node);
    graph.dirty = true;
    return node;
  }
  function renderNodePicker() {
    $("node-picker").replaceChildren(...nodeKinds.map(([kind,label,glyph]) => button(glyph + "  " + t(label),() => {
      if (!graph || graphBusy) return;
      const node = addStep(kind,selectedNode() || graph.nodes.at(-1));
      $("node-picker").hidden = true;
      selectedNodeId = node.id;
      renderGraph(); fitGraph();
    })));
  }
  function positionNodePicker() {
    const picker = $("node-picker");
    if (picker.hidden) return;
    const anchor = $("add-node").getBoundingClientRect();
    picker.style.left = Math.min(0,window.innerWidth - 12 - picker.offsetWidth - anchor.left) + "px";
  }
  click("inspector-add-next",() => {
    const node = selectedNode();
    if (!node || graphBusy) return;
    selectedNodeId = addStep("agent",node).id;
    $("node-more-options").open = true;
    renderGraph(); fitGraph();
    $("inspector-label").focus();
  });
  click("inspector-delete",async () => {
    const node = selectedNode();
    if (!node || graphBusy || graph.nodes.length <= 1 || !await askConfirm("Delete this step?")) return;
    graph.nodes = graph.nodes.filter(step => step !== node);
    graph.edges = graph.edges.filter(edge => edge.source !== node.id && edge.target !== node.id);
    graph.dirty = true;
    closeInspector();
    renderGraph();
  });
  click("add-node",() => {
    renderNodePicker();
    setAcpMenu(false);
    $("node-picker").hidden = !$("node-picker").hidden;
    positionNodePicker();
  });
  change("workflows",() => {
    graph = graphCache.find(item => (item.draftId || item.id) === val("workflows"));
    selectedNodeId = undefined;
    updateGraphs(); fitGraph();
  });
  click("workflow-new",async () => {
    const name = await askText("Workflow name",t("New workflow"));
    if (!name?.trim()) return;
    selectedNodeId = undefined;
    graph = newGraph(name.trim(),false); graphCache.push(graph); updateGraphs(); fitGraph();
  });
  click("workflow-rename",async () => {
    if (!graph) return;
    const name = await askText("Workflow name",graph.name);
    if (!name?.trim()) return;
    if (graph.id) await ipc("workflow.rename",{id:graph.id,name:name.trim()});
    graph.name = name.trim();
    if (graph.id) graphEdits.set(graph.id,{...graphEdits.get(graph.id),name:graph.name});
    updateGraphs();
  });
  click("workflow-delete",async () => {
    if (!graph || !await askConfirm("Delete this workflow?")) return;
    if (graph.id) {
      const result = await optional("workflow.delete",{id:graph.id});
      if (!result) { notify(t("The installed backend cannot delete workflows."),true); return; }
    }
    graphCache = graphCache.filter(item => item !== graph);
    selectedNodeId = undefined;
    graph = graphCache[0] || newGraph();
    if (!graphCache.length) graphCache.push(graph);
    updateGraphs(); fitGraph();
  });
  click("project",async () => {
    const active = graph;
    if (!active) return;
    if (!active.project && !workspacePath) await loadIdes();
    const path = await askText("Project path",active.project || workspacePath);
    if (path !== null) { active.project = path.trim(); active.dirty = true; renderProjectButton(); }
  });
  function renderLog() {
    $("log-lines").replaceChildren(...graphLog.map(labels => element("p",labels.map(label => t(label)).join(" · "))));
  }
  click("workflow-log-toggle",() => { $("workflow-log").hidden = !$("workflow-log").hidden; });
  change("unlimited-loops",() => { $("loop-limit").disabled = on("unlimited-loops"); });
  function syncGraph(result) {
    for (const key of ["status","paused_node_id","executed_nodes","node_outputs","node_meta","total_tokens"]) if (key in result) graph[key] = result[key];
    const statuses = new Map([["idle","Idle"],["running","Running"],["paused","Paused"],["paused_gate","Paused"],["completed","Completed"],["failed","Failed"]]);
    graphLog.push(["Workflow", statuses.get(graph.status) ?? "Idle"]);
    renderGraph();
  }
  async function approveGate() {
    if (!graph?.paused_node_id || graphBusy) return;
    graphBusy = true; renderGraph();
    try { await executeGraph("workflow.approve_gate",{id:graph.id,node_id:graph.paused_node_id}); }
    finally { graphBusy = false; renderGraph(); }
  }
  click("workflow-rollback",async () => {
    if (!graph?.id || graphBusy) return;
    workflowResult = undefined;
    syncGraph(await ipc("workflow.rollback",{id:graph.id}));
  });
  async function executeGraph(method,params) {
    const started = performance.now();
    workflowResult = undefined;
    try {
      const result = await ipc(method,params,60000 + graph.nodes.length * 180000);
      workflowResult = {graph,durationMs:performance.now() - started};
      syncGraph(result);
    } catch (error) {
      workflowResult = {graph,error:error.message,durationMs:performance.now() - started};
      const workflows = await ipc("workflow.list").catch(() => []);
      const failed = asList(workflows,"workflows").find(item => item.id === params.id && item.status === "failed");
      if (failed) syncGraph(failed);
      throw error;
    }
  }
  async function runGraph(event) {
    event.preventDefault();
    if (!graph || graphBusy) return;
    if (graph.paused_node_id) { await approveGate(); return; }
    const task = val("workflow-task").trim();
    if (!task && !graph.id) return;
    const project = graph.project || "";
    const loop_limit = on("unlimited-loops") ? null : Number(val("loop-limit"));
    const auto_approve = on("auto-approve");
    graphBusy = true; renderGraph();
    try {
      if (!graph.id || graph.dirty || (graph.loop_limit === undefined ? 3 : graph.loop_limit) !== loop_limit ||
          (graph.auto_approve !== false) !== auto_approve) {
        if (!graph.nodes.length) {
          graph.nodes.push({id:graphId(),kind:"text",config:{x:0,y:0}});
        }
        const nodes = graph.nodes.map(node => ({...node,label:node.label || t(nodeType(node)[1]),config:{...node.config}}));
        const edges = graph.edges.filter(edge => !edge.visualOnly);
        const params = {name:graph.name,nodes,edges,project,loop_limit,auto_approve};
        let result;
        try { result = graph.id ? await ipc("workflow.save",{id:graph.id,...params}) : await ipc("workflow.create",params); }
        catch (error) {
          if (!error.message.includes("text, redact, gate, or output nodes")) throw error;
          throw new Error(t("The installed backend cannot execute this node type."));
        }
        graph.id = result?.id ?? graph.id; graph.dirty = false;
        graph.nodes = nodes;
        graph.loop_limit = loop_limit; graph.auto_approve = auto_approve;
        graphEdits.delete(graph.id);
        updateGraphs();
      }
      await executeGraph("workflow.run",{id:graph.id,prompt:task,project});
      if (task === val("workflow-task").trim()) $("workflow-task").value = "";
      let approved = 0;
      while (graph.paused_node_id && auto_approve && approved < graph.nodes.length) {
        approved++;
        await executeGraph("workflow.approve_gate",{id:graph.id,node_id:graph.paused_node_id});
      }
    } finally { graphBusy = false; renderGraph(); }
  }
  $("workflow-form").addEventListener("submit",guarded(runGraph));


  // English, Vietnamese, French, German, Japanese, Korean, Simplified Chinese.
  const translations = new Map(`
Start sharing & show QR|Bắt đầu chia sẻ và hiện mã QR|Activer le partage et afficher le QR|Freigabe starten und QR-Code anzeigen|共有を開始してQRコードを表示|공유 시작 및 QR 표시|开始共享并显示二维码
Preview This PC|Xem trước máy tính này|Afficher l’écran de ce PC|Vorschau dieses PCs|このPCをプレビュー|이 PC 미리보기|预览此电脑
Enter to send · Shift+Enter for new line|Enter để gửi · Shift+Enter để xuống dòng|Entrée pour envoyer · Maj+Entrée pour un saut de ligne|Enter zum Senden · Umschalt+Enter für eine neue Zeile|Enterで送信 · Shift+Enterで改行|Enter로 전송 · Shift+Enter로 줄바꿈|Enter 发送 · Shift+Enter 换行
Summarize what’s on screen (OCR)|Tóm tắt nội dung trên màn hình (OCR)|Résume ce qui est à l’écran (OCR)|Fasse den Bildschirminhalt zusammen (OCR)|画面の内容を要約して（OCR）|화면의 내용을 요약해 줘 (OCR)|总结屏幕上的内容（OCR）
Check PC hardware & connected IDEs|Kiểm tra phần cứng và các IDE đã kết nối|Vérifie le matériel du PC et les IDE connectés|Prüfe die PC-Hardware und verbundene IDEs|PCのハードウェアと接続済みIDEを確認して|PC 하드웨어와 연결된 IDE를 확인해 줘|检查电脑硬件和已连接的 IDE
Draft a step-by-step plan for my task|Lập kế hoạch từng bước cho nhiệm vụ của tôi|Propose un plan étape par étape pour ma tâche|Erstelle einen Schritt-für-Schritt-Plan für meine Aufgabe|タスクの手順を順番にまとめて|내 작업의 단계별 계획을 작성해 줘|为我的任务拟定分步计划
Hello! I’m your TetherPane assistant. How can I help?|Xin chào! Tôi là trợ lý TetherPane của bạn. Tôi có thể giúp gì cho bạn?|Bonjour ! Je suis votre assistant TetherPane. Comment puis-je vous aider ?|Hallo! Ich bin dein TetherPane-Assistent. Wie kann ich dir helfen?|こんにちは！TetherPaneアシスタントです。何をお手伝いしましょうか？|안녕하세요! TetherPane 도우미입니다. 무엇을 도와드릴까요?|你好！我是你的 TetherPane 助手。有什么可以帮你？
Node Inspector|Cài đặt bước|Paramètres du nœud|Knoteneinstellungen|ノードインスペクター|노드 설정|节点检查器
Close inspector|Đóng cài đặt bước|Fermer les paramètres du nœud|Knoteneinstellungen schließen|インスペクターを閉じる|노드 설정 닫기|关闭检查器
Step Name|Tên bước|Nom de l’étape|Schrittname|ステップ名|단계 이름|步骤名称
Agent / Executor|Tác tử / Trình thực thi|Agent / Exécuteur|Agent / Ausführung|エージェント / 実行担当|에이전트 / 실행기|智能体 / 执行器
Default / Auto|Mặc định / Tự động|Par défaut / Auto|Standard / Automatisch|既定 / 自動|기본 / 자동|默认 / 自动
Auto (Follow Agent)|Tự động (theo tác tử)|Auto (selon l’agent)|Automatisch (nach Agent)|自動（エージェントに従う）|자동 (에이전트에 따름)|自动（跟随智能体）
Model catalog unavailable.|Danh mục mô hình không khả dụng.|Catalogue des modèles indisponible.|Modellkatalog nicht verfügbar.|モデルカタログを利用できません。|모델 카탈로그를 사용할 수 없습니다.|模型目录不可用。
Model Preset|Mô hình có sẵn|Modèle prédéfini|Modellvorgabe|モデルプリセット|모델 프리셋|预设模型
Custom Model ID|ID mô hình tùy chỉnh|ID de modèle personnalisé|Benutzerdefinierte Modell-ID|カスタムモデルID|사용자 지정 모델 ID|自定义模型 ID
Custom model ID…|ID mô hình tùy chỉnh…|ID de modèle personnalisé…|Benutzerdefinierte Modell-ID…|カスタムモデルID…|사용자 지정 모델 ID…|自定义模型 ID…
Enter model ID…|Nhập ID mô hình…|Saisir l’ID du modèle…|Modell-ID eingeben…|モデルIDを入力…|모델 ID 입력…|输入模型 ID…
Apply Model to All Nodes|Áp dụng mô hình cho mọi bước|Appliquer le modèle à tous les nœuds|Modell auf alle Knoten anwenden|モデルをすべてのノードに適用|모든 노드에 모델 적용|将模型应用到所有节点
Model settings applied to all steps.|Đã áp dụng cài đặt mô hình cho mọi bước.|Paramètres du modèle appliqués à toutes les étapes.|Modelleinstellungen auf alle Schritte angewendet.|モデル設定をすべてのステップに適用しました。|모든 단계에 모델 설정을 적용했습니다.|模型设置已应用到所有步骤。
Linked IDE Models|Mô hình từ IDE đã liên kết|Modèles des IDE associés|Modelle verknüpfter IDEs|連携IDEのモデル|연동된 IDE 모델|已关联 IDE 的模型
API key configured|Đã cấu hình khóa API|Clé API configurée|API-Schlüssel eingerichtet|APIキー設定済み|API 키 설정됨|已配置 API 密钥
API key required|Cần khóa API|Clé API requise|API-Schlüssel erforderlich|APIキーが必要|API 키 필요|需要 API 密钥
Local proxy offline|Proxy cục bộ ngoại tuyến|Proxy local hors ligne|Lokaler Proxy offline|ローカルプロキシがオフライン|로컬 프록시 오프라인|本地代理离线
OpenAI (API Key)|OpenAI (khóa API)|OpenAI (clé API)|OpenAI (API-Schlüssel)|OpenAI（APIキー）|OpenAI (API 키)|OpenAI（API 密钥）
Anthropic (API Key)|Anthropic (khóa API)|Anthropic (clé API)|Anthropic (API-Schlüssel)|Anthropic（APIキー）|Anthropic (API 키)|Anthropic（API 密钥）
Gemini (API Key)|Gemini (khóa API)|Gemini (clé API)|Gemini (API-Schlüssel)|Gemini（APIキー）|Gemini (API 키)|Gemini（API 密钥）
Configure API Key|Cấu hình khóa API|Configurer la clé API|API-Schlüssel einrichten|APIキーを設定|API 키 설정|配置 API 密钥
Step Prompt / Instruction|Yêu cầu / Hướng dẫn cho bước|Prompt / Instruction de l’étape|Prompt / Anweisung für den Schritt|ステップのプロンプト / 指示|단계 프롬프트 / 지시|步骤提示词 / 指令
Require approval before continuing|Yêu cầu phê duyệt trước khi tiếp tục|Exiger une approbation avant de continuer|Vor dem Fortfahren Genehmigung anfordern|続行する前に承認を求める|계속하기 전에 승인 필요|继续前需要批准
Add Next Step|Thêm bước tiếp theo|Ajouter l’étape suivante|Nächsten Schritt hinzufügen|次のステップを追加|다음 단계 추가|添加下一步骤
Delete Step|Xóa bước|Supprimer l’étape|Schritt löschen|ステップを削除|단계 삭제|删除步骤
Delete this step?|Xóa bước này?|Supprimer cette étape ?|Diesen Schritt löschen?|このステップを削除しますか？|이 단계를 삭제할까요?|删除此步骤？
Confirm action|Xác nhận thao tác|Confirmer l’action|Aktion bestätigen|操作を確認|작업 확인|确认操作
Confirm|Xác nhận|Confirmer|Bestätigen|確認|확인|确认
tok|token|jetons|Token|トークン|토큰|词元
Dashboard|Bảng điều khiển|Tableau de bord|Übersicht|ダッシュボード|대시보드|仪表板
Connect & Devices|Kết nối & Thiết bị|Connexion et appareils|Verbindung und Geräte|接続とデバイス|연결 및 기기|连接与设备
Chat & Files|Trò chuyện & Tệp|Chat et fichiers|Chat und Dateien|チャットとファイル|채팅 및 파일|聊天与文件
Command Center (ACP)|Trung tâm Lệnh (ACP)|Centre de commande (ACP)|Befehlszentrale (ACP)|コマンドセンター (ACP)|명령 센터 (ACP)|命令中心 (ACP)
Assistant & Audio|Trợ lý & Âm thanh|Assistant et audio|Assistent und Audio|アシスタントと音声|어시스턴트 및 오디오|助手与音频
Appearance & Info|Giao diện & Thông tin|Apparence et informations|Darstellung und Infos|外観と情報|화면 및 정보|外观与信息
Raw WAV purged|Đã xóa WAV gốc|WAV brut supprimé|Roh-WAV gelöscht|元の WAV を消去済み|원본 WAV 삭제됨|原始 WAV 已清除
Ready|Sẵn sàng hỗ trợ|Prêt|Bereit|準備完了|준비됨|就绪
Paused|Đã tạm dừng|En pause|Pausiert|一時停止|일시 정지|已暂停
Listening…|Đang nghe…|À l’écoute…|Hört zu…|聞き取り中…|듣는 중…|正在聆听…
Speaking…|Đang nói…|Parle…|Spricht…|読み上げ中…|읽는 중…|正在朗读…
Viewing|Đang xem|Visualisation|Ansicht aktiv|表示中|보는 중|正在查看
Active|Đang hoạt động|Actif|Aktiv|有効|활성|运行中
Sessions|Phiên làm việc|Sessions|Sitzungen|セッション|세션|会话
Connected on PC|Đã kết nối trên PC|Connecté sur le PC|Auf dem PC verbunden|PC に接続済み|PC에 연결됨|已连接到电脑
Conversations|Cuộc trò chuyện|Conversations|Unterhaltungen|会話|대화|对话
Conversation|Cuộc trò chuyện|Conversation|Unterhaltung|会話|대화|对话
Show archived conversations|Hiện cuộc trò chuyện đã lưu trữ|Afficher les conversations archivées|Archivierte Unterhaltungen anzeigen|アーカイブ済みの会話を表示|보관된 대화 표시|显示已归档的对话
New conversation|Cuộc trò chuyện mới|Nouvelle conversation|Neue Unterhaltung|新しい会話|새 대화|新建对话
No conversations yet.|Chưa có cuộc trò chuyện nào.|Aucune conversation.|Noch keine Unterhaltungen.|会話はまだありません。|아직 대화가 없습니다.|暂无对话。
ACP Mode|Chế độ ACP|Mode ACP|ACP-Modus|ACP モード|ACP 모드|ACP 模式
Pair Your Phone|Ghép nối điện thoại|Associer votre téléphone|Telefon koppeln|スマートフォンをペアリング|휴대전화 페어링|配对手机
Scan QR|Quét mã QR|Scanner le QR|QR scannen|QR を読み取る|QR 스캔|扫描二维码
Manual Setup|Cài thủ công|Configuration manuelle|Manuell einrichten|手動で設定|수동 설정|手动设置
Connect from your phone|Kết nối từ điện thoại|Se connecter depuis le téléphone|Vom Telefon verbinden|スマートフォンから接続|휴대전화에서 연결|从手机连接
Open TetherPane on your phone and scan the QR code on the same Wi-Fi network.|Mở TetherPane trên điện thoại và quét mã QR khi cả hai thiết bị dùng cùng mạng Wi-Fi.|Ouvrez TetherPane sur le téléphone et scannez le code QR sur le même réseau Wi-Fi.|Öffnen Sie TetherPane auf dem Telefon und scannen Sie den QR-Code im selben WLAN.|同じ Wi-Fi に接続したスマートフォンで TetherPane を開き、QR コードを読み取ります。|같은 Wi-Fi에 연결된 휴대전화에서 TetherPane을 열고 QR 코드를 스캔하세요.|将手机连接到同一 Wi-Fi，打开 TetherPane 并扫描二维码。
Sharing is off|Đã tắt chia sẻ|Partage désactivé|Freigabe ist aus|共有はオフ|공유 꺼짐|共享已关闭
Preparing invite…|Đang tạo lời mời…|Préparation de l’invitation…|Einladung wird erstellt…|招待を作成中…|초대 준비 중…|正在创建邀请…
Regenerate invite|Tạo lại lời mời|Recréer l’invitation|Einladung neu erstellen|招待を再作成|초대 다시 만들기|重新生成邀请
Copy pairing code|Sao chép mã ghép nối|Copier le code d’association|Kopplungscode kopieren|ペアリングコードをコピー|페어링 코드 복사|复制配对码
Relay URL|URL máy chủ chuyển tiếp|URL du relais|Relay-URL|リレー URL|릴레이 URL|中继 URL
Sharing ticket|Vé chia sẻ|Jeton de partage|Freigabeticket|共有チケット|공유 티켓|共享凭证
Attach ticket|Gắn vé|Associer le jeton|Ticket verbinden|チケットを関連付ける|티켓 연결|绑定凭证
Detach|Gỡ kết nối|Dissocier|Trennen|関連付けを解除|연결 해제|解除绑定
Attached|Đã kết nối|Associé|Verbunden|接続済み|연결됨|已连接
No relay attached|Chưa kết nối máy chủ chuyển tiếp|Aucun relais associé|Kein Relay verbunden|リレー未接続|릴레이 연결 없음|未连接中继
Connect with Agent / IDE|Kết nối tác tử / IDE|Connexion à un agent / IDE|Mit Agent / IDE verbinden|エージェント / IDE に接続|에이전트 / IDE 연결|连接智能体 / IDE
Link IDEs|Liên kết IDE|Associer les IDE|IDEs verknüpfen|IDE を連携|IDE 연동|关联 IDE
Connected|Đã kết nối|Connecté|Verbunden|接続済み|연결됨|已连接
Live|Đang chạy|En cours|Läuft|実行中|실행 중|运行中
Detected|Đã phát hiện|Détecté|Erkannt|検出済み|감지됨|已检测
Closed|Đã đóng|Fermé|Geschlossen|終了|닫힘|已关闭
Not installed|Chưa cài đặt|Non installé|Nicht installiert|未インストール|설치되지 않음|未安装
Installed · Closed|Đã cài đặt · Đã đóng|Installé · Fermé|Installiert · Geschlossen|インストール済み・終了|설치됨 · 닫힘|已安装 · 已关闭
Workspace|Không gian làm việc|Espace de travail|Arbeitsbereich|ワークスペース|작업 공간|工作区
Remote Desktop|Màn hình Từ xa|Bureau à distance|Remotedesktop|リモートデスクトップ|원격 데스크톱|远程桌面
Share this PC|Chia sẻ PC này|Partager ce PC|Diesen PC freigeben|この PC を共有|이 PC 공유|共享此电脑
Privacy Curtain|Màn che riêng tư|Écran de confidentialité|Sichtschutz|プライバシーカーテン|개인 정보 보호 화면|隐私遮罩
Open Live Viewer|Mở trình xem trực tiếp|Ouvrir la vue en direct|Liveansicht öffnen|ライブビューを開く|실시간 화면 열기|打开实时查看器
Refresh|Làm mới|Actualiser|Aktualisieren|更新|새로 고침|刷新
Connect to a PC|Kết nối với PC|Se connecter à un PC|Mit einem PC verbinden|PC に接続|PC에 연결|连接电脑
Scan LAN|Quét mạng LAN|Scanner le réseau local|LAN durchsuchen|LAN を検索|LAN 검색|扫描局域网
Local E2EE Loopback|Kiểm tra E2EE trên máy|Boucle locale E2EE|Lokaler E2EE-Loopback|ローカル E2EE ループバック|로컬 E2EE 루프백|本地端到端加密回环
PC address or Cloud Relay URL|Địa chỉ PC hoặc URL chuyển tiếp đám mây|Adresse du PC ou URL du relais cloud|PC-Adresse oder Cloud-Relay-URL|PC アドレスまたはクラウドリレー URL|PC 주소 또는 클라우드 릴레이 URL|电脑地址或云中继 URL
Use Cloud Relay|Dùng máy chủ chuyển tiếp đám mây|Utiliser le relais cloud|Cloud-Relay verwenden|クラウドリレーを使う|클라우드 릴레이 사용|使用云中继
Pairing or relay ticket|Vé ghép nối hoặc chuyển tiếp|Jeton d’association ou de relais|Kopplungs- oder Relay-Ticket|ペアリングまたはリレーチケット|페어링 또는 릴레이 티켓|配对或中继凭证
Pair with a copied code|Ghép nối bằng mã đã sao chép|Associer avec un code copié|Mit kopiertem Code koppeln|コピーしたコードでペアリング|복사한 코드로 페어링|使用复制的代码配对
Pairing code|Mã ghép nối|Code d’association|Kopplungscode|ペアリングコード|페어링 코드|配对码
Pair and use ticket|Ghép nối và dùng vé|Associer et utiliser le jeton|Koppeln und Ticket nutzen|ペアリングしてチケットを使う|페어링 후 티켓 사용|配对并使用凭证
Connect|Kết nối|Connecter|Verbinden|接続|연결|连接
Disconnect|Ngắt kết nối|Déconnecter|Trennen|切断|연결 해제|断开连接
Disconnected|Đã ngắt kết nối|Déconnecté|Getrennt|未接続|연결 끊김|已断开
Viewer|Trình xem|Visionneuse|Ansicht|ビューアー|뷰어|查看器
Monitor|Màn hình|Écran|Monitor|モニター|모니터|显示器
Send text with IME|Gửi văn bản bằng IME|Envoyer du texte avec IME|Text per IME senden|IME でテキストを送信|IME로 텍스트 보내기|通过输入法发送文本
Connect to a PC to view the screen.|Kết nối với PC để xem màn hình.|Connectez-vous à un PC pour voir son écran.|Verbinden Sie sich mit einem PC, um seinen Bildschirm zu sehen.|画面を見るには PC に接続してください。|화면을 보려면 PC에 연결하세요.|连接电脑后即可查看屏幕。
PC Connection & Extended Display|Kết nối PC & Màn hình mở rộng|Connexion PC et écran étendu|PC-Verbindung und erweiterte Anzeige|PC 接続と拡張ディスプレイ|PC 연결 및 확장 디스플레이|电脑连接与扩展显示
This PC’s 9-digit code|Mã 9 chữ số của PC này|Code à 9 chiffres de ce PC|Neunstelliger Code dieses PCs|この PC の9桁コード|이 PC의 9자리 코드|此电脑的 9 位代码
Copy code|Sao chép mã|Copier le code|Code kopieren|コードをコピー|코드 복사|复制代码
5-min invite code|Mã mời có hạn 5 phút|Code d’invitation valable 5 min|Einladungscode für 5 Min.|5分間有効な招待コード|5분 초대 코드|5 分钟邀请码
Extended Display|Màn hình mở rộng|Écran étendu|Erweiterte Anzeige|拡張ディスプレイ|확장 디스플레이|扩展显示
Physical monitor|Màn hình vật lý|Écran physique|Physischer Monitor|物理モニター|실제 모니터|物理显示器
Virtual display preset|Cấu hình màn hình ảo|Préréglage d’écran virtuel|Vorgabe für virtuelle Anzeige|仮想ディスプレイ設定|가상 디스플레이 프리셋|虚拟显示器预设
Portrait Tablet 1600×2560|Máy tính bảng dọc 1600×2560|Tablette portrait 1600×2560|Tablet Hochformat 1600×2560|タブレット縦向き 1600×2560|세로 태블릿 1600×2560|竖屏平板 1600×2560
Enable virtual display|Bật màn hình ảo|Activer l’écran virtuel|Virtuelle Anzeige aktivieren|仮想ディスプレイを有効化|가상 디스플레이 켜기|启用虚拟显示器
Remove virtual display|Gỡ màn hình ảo|Retirer l’écran virtuel|Virtuelle Anzeige entfernen|仮想ディスプレイを削除|가상 디스플레이 제거|移除虚拟显示器
Connect to another computer|Kết nối với máy tính khác|Se connecter à un autre ordinateur|Mit einem anderen Computer verbinden|別のコンピューターに接続|다른 컴퓨터에 연결|连接另一台电脑
9-digit code or address:port|Mã 9 chữ số hoặc địa chỉ:cổng|Code à 9 chiffres ou adresse:port|Neunstelliger Code oder Adresse:Port|9桁コードまたはアドレス:ポート|9자리 코드 또는 주소:포트|9 位代码或地址:端口
Control PC|Điều khiển PC|Contrôler le PC|PC steuern|PC を操作|PC 제어|控制电脑
2-Way Mouse & Keyboard Sharing (Auto)|Chia sẻ chuột và bàn phím hai chiều (Tự động)|Partage bidirectionnel souris et clavier (auto)|Beidseitige Maus- und Tastaturfreigabe (auto)|マウスとキーボードの双方向共有（自動）|양방향 마우스 및 키보드 공유 (자동)|双向共享鼠标和键盘（自动）
Enable KVM|Bật KVM|Activer le KVM|KVM aktivieren|KVM を有効化|KVM 켜기|启用 KVM
Sync clipboard|Đồng bộ bảng tạm|Synchroniser le presse-papiers|Zwischenablage synchronisieren|クリップボードを同期|클립보드 동기화|同步剪贴板
Nearby PC|PC ở gần|PC à proximité|PC in der Nähe|近くの PC|근처 PC|附近的电脑
Screen edge|Cạnh màn hình|Bord de l’écran|Bildschirmrand|画面の端|화면 가장자리|屏幕边缘
Add edge|Thêm cạnh màn hình|Ajouter un bord|Rand hinzufügen|端を追加|가장자리 추가|添加边缘
Save topology|Lưu bố trí màn hình|Enregistrer la disposition|Anordnung speichern|配置を保存|배치 저장|保存布局
Share clipboard text|Chia sẻ văn bản trong bảng tạm|Partager le texte du presse-papiers|Text aus der Zwischenablage teilen|クリップボードのテキストを共有|클립보드 텍스트 공유|共享剪贴板文本
Copy shared text|Sao chép văn bản được chia sẻ|Copier le texte partagé|Geteilten Text kopieren|共有テキストをコピー|공유 텍스트 복사|复制共享文本
Plan & Devices|Gói cước & Thiết bị|Forfait et appareils|Tarif und Geräte|プランとデバイス|요금제 및 기기|套餐与设备
✦ Ultra · Full Unlocked|✦ Ultra · Mở khóa toàn bộ|✦ Ultra · Tout débloqué|✦ Ultra · Alles freigeschaltet|✦ Ultra · すべて利用可能|✦ Ultra · 모든 기능 잠금 해제|✦ Ultra · 全部已解锁
4K @ 120 fps · 4:4:4 · 4 virtual display presets · 4-edge KVM · Unlimited voice and media|4K ở 120 fps · 4:4:4 · 4 cấu hình màn hình ảo · KVM 4 cạnh · Giọng nói và tệp đa phương tiện không giới hạn|4K à 120 i/s · 4:4:4 · 4 préréglages d’écran virtuel · KVM sur 4 bords · Voix et médias illimités|4K mit 120 fps · 4:4:4 · 4 Voreinstellungen für virtuelle Displays · KVM an 4 Bildschirmkanten · Unbegrenzte Stimmen und Medien|4K 120 fps · 4:4:4 · 仮想ディスプレイプリセット4種 · 画面の4辺でKVM切替 · 音声とメディアは無制限|4K 120fps · 4:4:4 · 가상 디스플레이 프리셋 4개 · 화면 4면 KVM · 음성 및 미디어 무제한|4K 120 帧/秒 · 4:4:4 · 4 种虚拟显示器预设 · 四边 KVM · 语音和媒体不限
4K @ 120 fps|4K ở 120 fps|4K à 120 i/s|4K mit 120 fps|4K 120 fps|4K 120fps|4K 120 帧/秒
Voice slots: Unlimited|Số giọng nói: Không giới hạn|Nombre de voix : illimité|Stimmenplätze: Unbegrenzt|音声スロット：無制限|음성 슬롯: 무제한|语音名额：不限
File and video size: Unlimited|Dung lượng tệp và video: Không giới hạn|Taille des fichiers et vidéos : illimitée|Datei- und Videogröße: Unbegrenzt|ファイルと動画のサイズ：無制限|파일 및 동영상 크기: 무제한|文件和视频大小：不限
Device Lock|Khóa thiết bị|Verrouiller l’appareil|Gerät sperren|デバイスをロック|기기 잠그기|锁定设备
Unlock|Mở khóa|Déverrouiller|Entsperren|ロック解除|잠금 해제|解锁
Revoke|Thu hồi quyền|Révoquer|Widerrufen|取り消す|접근 취소|撤销
No devices paired.|Chưa ghép nối thiết bị nào.|Aucun appareil associé.|Keine Geräte gekoppelt.|ペアリング済みのデバイスはありません。|페어링된 기기가 없습니다.|尚未配对设备。
Agent|Tác tử|Agent|Agent|エージェント|에이전트|智能体
Talk|Nói chuyện|Parler|Sprechen|話す|말하기|语音
New|Mới|Nouveau|Neu|新規|새로 만들기|新建
Ready to assist — Tap Mic, speak, or type a message below|Sẵn sàng hỗ trợ. Bấm micrô để nói hoặc nhập tin nhắn bên dưới.|Prêt à vous aider. Touchez le micro pour parler ou saisissez un message ci-dessous.|Bereit zu helfen. Tippen Sie auf das Mikrofon oder schreiben Sie unten eine Nachricht.|お手伝いします。マイクを押して話すか、下にメッセージを入力してください。|도와드릴게요. 마이크를 눌러 말하거나 아래에 메시지를 입력하세요.|随时为你提供帮助。点击麦克风说话，或在下方输入消息。
Message TetherPane…|Nhắn cho TetherPane…|Écrire à TetherPane…|Nachricht an TetherPane…|TetherPane にメッセージ…|TetherPane에 메시지 보내기…|给 TetherPane 发消息…
Image|Ảnh|Image|Bild|画像|이미지|图片
Video|Video|Vidéo|Video|動画|동영상|视频
File|Tệp|Fichier|Datei|ファイル|파일|文件
Send|Gửi|Envoyer|Senden|送信|보내기|发送
Redacted|Đã che thông tin nhạy cảm|Masqué|Geschwärzt|機密情報を非表示|민감 정보 가림|已遮盖敏感信息
Speak|Đọc thành tiếng|Lire à voix haute|Vorlesen|読み上げ|읽기|朗读
Stop|Dừng|Arrêter|Stopp|停止|중지|停止
Copy|Sao chép|Copier|Kopieren|コピー|복사|复制
Save|Lưu|Enregistrer|Speichern|保存|저장|保存
Close|Đóng|Fermer|Schließen|閉じる|닫기|关闭
Cancel|Hủy|Annuler|Abbrechen|キャンセル|취소|取消
Pin|Ghim|Épingler|Anheften|ピン留め|고정|置顶
Unpin|Bỏ ghim|Désépingler|Lösen|ピン留めを解除|고정 해제|取消置顶
Rename|Đổi tên|Renommer|Umbenennen|名前を変更|이름 바꾸기|重命名
Delete|Xóa|Supprimer|Löschen|削除|삭제|删除
Star|Đánh dấu sao|Favori|Markieren|スターを付ける|별표 추가|加星
Unstar|Bỏ dấu sao|Retirer des favoris|Markierung entfernen|スターを外す|별표 해제|取消星标
Archive|Lưu trữ|Archiver|Archivieren|アーカイブ|보관|归档
Unarchive|Bỏ lưu trữ|Désarchiver|Archivierung aufheben|アーカイブ解除|보관 해제|取消归档
Workflow|Quy trình|Flux de travail|Workflow|ワークフロー|워크플로|工作流
Default workflow|Quy trình mặc định|Flux par défaut|Standard-Workflow|既定のワークフロー|기본 워크플로|默认工作流
Add Node|Thêm nút|Ajouter un nœud|Knoten hinzufügen|ノードを追加|노드 추가|添加节点
Root Trigger|Điểm khởi chạy|Déclencheur principal|Startauslöser|開始トリガー|시작 트리거|根触发器
Branch Coordinator (Lead)|Điều phối nhánh (Trưởng nhóm)|Coordinateur de branche|Zweigkoordinator (Leitung)|分岐コーディネーター|분기 코디네이터|分支协调者
Branch Executor (Agent)|Thực thi nhánh (Tác tử)|Exécuteur de branche (agent)|Zweigausführung (Agent)|分岐実行エージェント|분기 실행 에이전트|分支执行者
Tools & MCP (Tool)|Công cụ & MCP|Outils et MCP|Werkzeuge und MCP|ツールと MCP|도구 및 MCP|工具与 MCP
Review & Loop (QA)|Kiểm tra và lặp lại (QA)|Révision et boucle (QA)|Prüfung und Schleife (QS)|レビューと反復 (QA)|검토 및 반복 (QA)|审查与循环 (QA)
Package & Build|Đóng gói và biên dịch|Compilation et paquet|Paketieren und bauen|パッケージとビルド|패키징 및 빌드|打包与构建
Manual Approval (Gate)|Duyệt thủ công|Validation manuelle|Manuelle Freigabe|手動承認|수동 승인|人工审批
Output · Summary|Kết quả · Tóm tắt|Sortie · Résumé|Ausgabe · Zusammenfassung|出力・要約|출력 · 요약|输出 · 摘要
Image Generation|Tạo ảnh|Génération d’images|Bilderzeugung|画像生成|이미지 생성|图像生成
Third-Party API|API bên thứ ba|API tierce|Drittanbieter-API|サードパーティ API|타사 API|第三方 API
Project|Dự án|Projet|Projekt|プロジェクト|프로젝트|项目
API & Keys|API và khóa|API et clés|API und Schlüssel|API とキー|API 및 키|API 与密钥
Fit View|Vừa khung nhìn|Ajuster la vue|Ansicht einpassen|全体を表示|화면에 맞추기|适应视图
Auto-approve|Tự động duyệt|Validation automatique|Automatisch freigeben|自動承認|자동 승인|自动批准
Loops|Số vòng lặp|Boucles|Schleifen|反復回数|반복 횟수|循环次数
Unlimited|Không giới hạn|Illimité|Unbegrenzt|無制限|무제한|不限
Log|Nhật ký|Journal|Protokoll|ログ|로그|日志
Execution log|Nhật ký thực thi|Journal d’exécution|Ausführungsprotokoll|実行ログ|실행 로그|运行日志
Reset|Đặt lại|Réinitialiser|Zurücksetzen|リセット|초기화|重置
Total|Tổng|Total|Gesamt|合計|합계|总计
Assign a task or chat…|Giao nhiệm vụ hoặc nhắn tin…|Assigner une tâche ou discuter…|Aufgabe zuweisen oder chatten…|タスクを割り当てるかチャット…|작업을 지정하거나 대화하기…|分配任务或聊天…
Done|Đã xong|Terminé|Fertig|完了|완료|完成
Running|Đang chạy|En cours|Läuft|実行中|실행 중|运行中
Running…|Đang chạy…|En cours…|Läuft…|実行中…|실행 중…|运行中…
Output|Đầu ra|Sortie|Ausgabe|出力|출력|输出
Gate|Chờ duyệt|Validation|Freigabe|承認待ち|승인 대기|待审批
Idle|Đang chờ|Inactif|Inaktiv|待機中|대기 중|空闲
Model|Mô hình|Modèle|Modell|モデル|모델|模型
Default|Mặc định|Par défaut|Standard|既定|기본|默认
Awaiting input|Đang chờ dữ liệu đầu vào|En attente de données|Wartet auf Eingabe|入力待ち|입력 대기|等待输入
Approved|Đã duyệt|Approuvé|Freigegeben|承認済み|승인됨|已批准
Reject (Loop)|Từ chối (Lặp lại)|Refuser (boucle)|Ablehnen (Schleife)|却下（反復）|거부 (반복)|拒绝（循环）
Approve Gate|Duyệt bước này|Valider l’étape|Schritt freigeben|このステップを承認|이 단계 승인|批准此步骤
Mode & Assistant|Chế độ & Trợ lý|Mode et assistant|Modus und Assistent|モードとアシスタント|모드 및 어시스턴트|模式与助手
Talk mode|Chế độ trò chuyện|Mode vocal|Sprachmodus|会話モード|대화 모드|语音模式
Talk with Assistant|Nói chuyện với trợ lý|Parler avec l’assistant|Mit dem Assistenten sprechen|アシスタントと話す|어시스턴트와 대화|与助手交谈
Direct with Agent|Nói trực tiếp với tác tử|Parler directement à l’agent|Direkt mit dem Agenten sprechen|エージェントと直接話す|에이전트와 직접 대화|直接与智能体交谈
Assistant Brain / API Source|Bộ xử lý trợ lý / Nguồn API|Moteur de l’assistant / API|Assistenten-Engine / API-Quelle|アシスタントの処理エンジン / API|어시스턴트 엔진 / API 출처|助手引擎 / API 来源
Use Agent Directly|Dùng tác tử trực tiếp|Utiliser directement l’agent|Agent direkt verwenden|エージェントを直接使う|에이전트 직접 사용|直接使用智能体
Custom API Key|Dùng khóa API riêng|Clé API personnalisée|Eigener API-Schlüssel|独自 API キー|사용자 API 키|自定义 API 密钥
Compute Mode|Chế độ xử lý|Mode de calcul|Rechenmodus|計算モード|연산 모드|计算模式
Auto|Tự động|Auto|Automatisch|自動|자동|自动
OCR Languages|Ngôn ngữ OCR|Langues OCR|OCR-Sprachen|OCR言語|OCR 언어|OCR 语言
Unavailable|Không khả dụng|Indisponible|Nicht verfügbar|利用不可|사용할 수 없음|不可用
Vision Compatibility Scan|Kiểm tra khả năng xử lý hình ảnh|Vérification de compatibilité vision|Kompatibilitätsprüfung für Bildmodelle|画像認識の互換性チェック|비전 호환성 검사|视觉兼容性检查
Re-scan Hardware|Quét lại phần cứng|Relancer la détection matérielle|Hardware erneut prüfen|ハードウェアを再スキャン|하드웨어 다시 검사|重新扫描硬件
FREE DISK|Ổ ĐĨA CÒN TRỐNG|DISQUE LIBRE|FREIER SPEICHER|空き容量|남은 디스크|可用磁盘
Test Screen OCR|Thử OCR màn hình|Tester l’OCR de l’écran|Bildschirm-OCR testen|画面 OCR を試す|화면 OCR 테스트|测试屏幕 OCR
Voice, Speech & Personal Voice|Giọng nói, đọc văn bản & Giọng cá nhân|Voix, lecture et voix personnalisée|Stimme, Sprache und eigene Stimme|音声・読み上げ・パーソナル音声|음성, 읽기 및 개인 음성|语音、朗读与个人声音
Language|Ngôn ngữ|Langue|Sprache|言語|언어|语言
Voice|Giọng nói|Voix|Stimme|音声|음성|声音
Auto-speak replies|Tự đọc câu trả lời|Lire les réponses automatiquement|Antworten automatisch vorlesen|返信を自動で読み上げる|답변 자동 읽기|自动朗读回复
Narrate IDE tasks|Đọc tiến độ tác vụ IDE|Annoncer les tâches IDE|IDE-Aufgaben ansagen|IDE タスクを読み上げる|IDE 작업 읽기|播报 IDE 任务
Passive hotword|Luôn nghe từ đánh thức|Mot d’activation en veille|Aktivierungswort im Hintergrund|ウェイクワード待機|호출어 대기|后台监听唤醒词
Play audio on PC|Phát âm thanh trên PC|Lire sur le PC|Audio am PC abspielen|PC で音声を再生|PC에서 오디오 재생|在电脑上播放音频
Live Dubbing|Lồng tiếng trực tiếp|Doublage en direct|Live-Synchronisation|ライブ吹き替え|실시간 더빙|实时配音
Text to speak|Nội dung cần đọc|Texte à lire|Text zum Vorlesen|読み上げるテキスト|읽을 텍스트|朗读内容
Mute|Tắt tiếng|Muet|Stumm|ミュート|음소거|静音
Speech to text|Chuyển giọng nói thành chữ|Reconnaissance vocale|Sprache zu Text|文字起こし|음성 인식|语音转文字
PCM WAV file|Tệp PCM WAV|Fichier WAV PCM|PCM-WAV-Datei|PCM WAV ファイル|PCM WAV 파일|PCM WAV 文件
Record sample|Ghi âm mẫu|Enregistrer un échantillon|Probe aufnehmen|サンプルを録音|샘플 녹음|录制样本
Stop recording|Dừng ghi âm|Arrêter l’enregistrement|Aufnahme stoppen|録音を停止|녹음 중지|停止录音
Transcribe sample|Chép lời mẫu ghi âm|Transcrire l’échantillon|Probe transkribieren|サンプルを書き起こす|샘플을 텍스트로 변환|转录样本
Personal voices|Giọng cá nhân|Voix personnalisées|Eigene Stimmen|パーソナル音声|개인 음성|个人声音
Voice name|Tên giọng nói|Nom de la voix|Name der Stimme|音声の名前|음성 이름|声音名称
Create from sample|Tạo giọng từ mẫu|Créer à partir d’un échantillon|Aus Probe erstellen|サンプルから作成|샘플로 만들기|从样本创建
Copy text|Sao chép văn bản|Copier le texte|Text kopieren|テキストをコピー|텍스트 복사|复制文本
MCP Tools & Signed Playbooks|Công cụ MCP & Kịch bản có chữ ký|Outils MCP et guides signés|MCP-Werkzeuge und signierte Playbooks|MCP ツールと署名済みプレイブック|MCP 도구 및 서명된 플레이북|MCP 工具与签名操作手册
Signed Playbooks|Kịch bản có chữ ký|Guides signés|Signierte Playbooks|署名済みプレイブック|서명된 플레이북|已签名操作手册
Verify / Stage Playbook|Xác minh / Chuẩn bị kịch bản|Vérifier / préparer un guide|Playbook prüfen / vormerken|プレイブックを検証・準備|플레이북 확인 / 준비|验证 / 暂存操作手册
Appearance|Giao diện|Apparence|Darstellung|外観|화면|外观
Light|Sáng|Clair|Hell|ライト|밝게|浅色
Dark|Tối|Sombre|Dunkel|ダーク|어둡게|深色
System|Theo hệ thống|Système|System|システム|시스템|跟随系统
Launch at startup|Chạy khi khởi động Windows|Lancer au démarrage|Beim Start öffnen|Windows 起動時に実行|Windows 시작 시 실행|随 Windows 启动
Send Feedback|Gửi phản hồi|Envoyer un avis|Feedback senden|フィードバックを送信|의견 보내기|发送反馈
Feature suggestion|Đề xuất tính năng|Suggestion de fonctionnalité|Funktionsvorschlag|機能の提案|기능 제안|功能建议
Bug report|Báo lỗi|Signaler un problème|Fehler melden|不具合の報告|오류 신고|错误报告
UI & experience|Giao diện và trải nghiệm|Interface et expérience|Oberfläche und Bedienung|画面と使い勝手|화면 및 사용 경험|界面与体验
Other|Khác|Autre|Sonstiges|その他|기타|其他
Contact or email (optional)|Liên hệ hoặc email (không bắt buộc)|Contact ou e-mail (facultatif)|Kontakt oder E-Mail (optional)|連絡先またはメール（任意）|연락처 또는 이메일 (선택)|联系方式或邮箱（选填）
Message|Tin nhắn|Message|Nachricht|メッセージ|메시지|消息
Terms, Privacy & Local Data|Điều khoản, quyền riêng tư & dữ liệu cục bộ|Conditions, confidentialité et données locales|Bedingungen, Datenschutz und lokale Daten|利用条件・プライバシー・ローカルデータ|약관, 개인정보 및 로컬 데이터|条款、隐私与本地数据
Security Terms|Điều khoản bảo mật|Conditions de sécurité|Sicherheitsbedingungen|セキュリティ条件|보안 약관|安全条款
Privacy Policy|Chính sách quyền riêng tư|Politique de confidentialité|Datenschutzerklärung|プライバシーポリシー|개인정보 처리방침|隐私政策
Third-Party Licenses|Giấy phép bên thứ ba|Licences tierces|Drittanbieterlizenzen|サードパーティライセンス|타사 라이선스|第三方许可证
Clear Local Data|Xóa dữ liệu cục bộ|Effacer les données locales|Lokale Daten löschen|ローカルデータを消去|로컬 데이터 지우기|清除本地数据
Information|Thông tin|Informations|Informationen|情報|정보|信息
API key for this session|Khóa API cho phiên này|Clé API pour cette session|API-Schlüssel für diese Sitzung|このセッションの API キー|이 세션의 API 키|本次会话的 API 密钥
Transcript|Bản chép lời|Transcription|Transkript|文字起こし|텍스트 기록|转录文本
Anchors|Điểm nhận diện|Ancres|Ankerpunkte|アンカー|앵커|锚点
App|Ứng dụng|Application|App|アプリ|앱|应用
App name or domain|Tên ứng dụng hoặc tên miền|Nom de l’application ou domaine|App-Name oder Domain|アプリ名またはドメイン|앱 이름 또는 도메인|应用名称或域名
Assistant source|Nguồn xử lý của trợ lý|Source de l’assistant|Assistentenquelle|アシスタントの処理元|어시스턴트 소스|助手来源
Change theme|Đổi giao diện|Changer de thème|Design wechseln|テーマを切り替える|테마 변경|切换主题
Clear conversations, voices, workflows, paired devices, and local settings?|Xóa cuộc trò chuyện, giọng nói, quy trình, thiết bị đã ghép nối và cài đặt cục bộ?|Effacer les conversations, les voix, les flux, les appareils associés et les réglages locaux ?|Unterhaltungen, Stimmen, Workflows, gekoppelte Geräte und lokale Einstellungen löschen?|会話、音声、ワークフロー、ペアリング済みデバイス、ローカル設定を消去しますか？|대화, 음성, 워크플로, 페어링된 기기 및 로컬 설정을 지울까요?|清除对话、声音、工作流、已配对设备和本地设置？
Contribute structural anchors|Đóng góp điểm nhận diện giao diện|Contribuer des ancres structurelles|Strukturanker beitragen|構造アンカーを提供|구조 앵커 제출|提交结构锚点
Conversation name|Tên cuộc trò chuyện|Nom de la conversation|Name der Unterhaltung|会話名|대화 이름|对话名称
Copy command|Sao chép lệnh|Copier la commande|Befehl kopieren|コマンドをコピー|명령 복사|复制命令
Delete this conversation?|Xóa cuộc trò chuyện này?|Supprimer cette conversation ?|Diese Unterhaltung löschen?|この会話を削除しますか？|이 대화를 삭제할까요?|删除此对话？
Delete this workflow?|Xóa quy trình này?|Supprimer ce flux de travail ?|Diesen Workflow löschen?|このワークフローを削除しますか？|이 워크플로를 삭제할까요?|删除此工作流？
Enter something to speak|Nhập nội dung cần đọc|Saisir le texte à lire|Text zum Vorlesen eingeben|読み上げる内容を入力|읽을 내용 입력|输入要朗读的内容
Feedback sent.|Đã gửi phản hồi.|Avis envoyé.|Feedback gesendet.|フィードバックを送信しました。|의견을 보냈습니다.|反馈已发送。
Install verified playbook|Cài kịch bản đã xác minh|Installer le guide vérifié|Geprüftes Playbook installieren|検証済みプレイブックをインストール|확인된 플레이북 설치|安装已验证的操作手册
Local|Cục bộ|Local|Lokal|ローカル|로컬|本地
MCP Tool|Công cụ MCP|Outil MCP|MCP-Werkzeug|MCP ツール|MCP 도구|MCP 工具
Microphone|Micrô|Microphone|Mikrofon|マイク|마이크|麦克风
Model override|Chọn mô hình riêng|Modèle personnalisé|Modell überschreiben|モデルを指定|모델 재정의|指定模型
My voice|Giọng của tôi|Ma voix|Meine Stimme|自分の音声|내 목소리|我的声音
New workflow|Quy trình mới|Nouveau flux de travail|Neuer Workflow|新規ワークフロー|새 워크플로|新建工作流
No IDEs detected.|Không tìm thấy IDE nào.|Aucun IDE détecté.|Keine IDE erkannt.|IDE が検出されませんでした。|감지된 IDE가 없습니다.|未检测到 IDE。
No speech energy detected.|Không nhận được tiếng nói.|Aucune voix détectée.|Keine Sprache erkannt.|音声が検出されませんでした。|음성이 감지되지 않았습니다.|未检测到语音。
PC code was not found on this network.|Không tìm thấy mã PC trên mạng này.|Code PC introuvable sur ce réseau.|PC-Code in diesem Netzwerk nicht gefunden.|このネットワークに該当する PC コードがありません。|이 네트워크에서 PC 코드를 찾을 수 없습니다.|在此网络中找不到电脑代码。
Pairing QR code|Mã QR ghép nối|Code QR d’association|QR-Code zum Koppeln|ペアリング用 QR コード|페어링 QR 코드|配对二维码
Paste signed JSON|Dán JSON đã ký|Coller le JSON signé|Signiertes JSON einfügen|署名済み JSON を貼り付け|서명된 JSON 붙여넣기|粘贴已签名的 JSON
Paste the pairing code|Dán mã ghép nối|Coller le code d’association|Kopplungscode einfügen|ペアリングコードを貼り付け|페어링 코드 붙여넣기|粘贴配对码
Pinned only|Chỉ mục đã ghim|Épinglés uniquement|Nur angeheftete|ピン留めのみ|고정된 항목만|仅显示置顶
Playbook manifest|Tệp kê khai kịch bản|Manifeste du guide|Playbook-Manifest|プレイブックのマニフェスト|플레이북 매니페스트|操作手册清单
Project path|Đường dẫn dự án|Chemin du projet|Projektpfad|プロジェクトのパス|프로젝트 경로|项目路径
Provider|Nhà cung cấp|Fournisseur|Anbieter|プロバイダー|제공업체|提供商
Remote desktop. Focus to send input.|Màn hình từ xa. Chọn khung để gửi thao tác.|Bureau à distance. Sélectionnez la zone pour envoyer les entrées.|Remotedesktop. Fokussieren Sie die Ansicht, um Eingaben zu senden.|リモートデスクトップ。入力を送るには画面にフォーカスしてください。|원격 데스크톱. 입력을 보내려면 화면을 선택하세요.|远程桌面。聚焦此区域即可发送输入。
Run Tool|Chạy công cụ|Exécuter l’outil|Werkzeug ausführen|ツールを実行|도구 실행|运行工具
SHA-256 verified|Đã xác minh SHA-256|SHA-256 vérifié|SHA-256 geprüft|SHA-256 検証済み|SHA-256 확인됨|已验证 SHA-256
Save assistant settings|Lưu cài đặt trợ lý|Enregistrer les réglages de l’assistant|Assistenteneinstellungen speichern|アシスタント設定を保存|어시스턴트 설정 저장|保存助手设置
Scrub and stage|Ẩn dữ liệu nhạy cảm và chuẩn bị|Anonymiser et préparer|Bereinigen und vormerken|機密情報を除いて準備|민감 정보 제거 후 준비|清理并暂存
Task|Nhiệm vụ|Tâche|Aufgabe|タスク|작업|任务
The installed backend cannot delete workflows.|Phiên bản hiện tại chưa hỗ trợ xóa quy trình.|Le moteur installé ne peut pas supprimer les flux.|Die installierte Engine kann keine Workflows löschen.|インストール済みのエンジンはワークフローを削除できません。|설치된 엔진은 워크플로를 삭제할 수 없습니다.|已安装的后端不支持删除工作流。
The installed backend cannot execute this node type.|Phiên bản hiện tại chưa chạy được loại nút này.|Le moteur installé ne peut pas exécuter ce type de nœud.|Die installierte Engine kann diesen Knotentyp nicht ausführen.|インストール済みのエンジンはこの種類のノードを実行できません。|설치된 엔진은 이 노드 유형을 실행할 수 없습니다.|已安装的后端不支持执行此节点类型。
This backend forwards coordinator and agent inputs through the local workflow.|Phiên bản này chuyển dữ liệu của bộ điều phối và tác tử qua quy trình cục bộ.|Ce moteur transmet les entrées du coordinateur et de l’agent au flux local.|Diese Engine leitet Koordinator- und Agenteneingaben lokal weiter.|このエンジンはコーディネーターとエージェントの入力をローカル処理に渡します。|이 엔진은 코디네이터와 에이전트의 입력을 로컬 워크플로로 전달합니다.|此后端通过本地工作流转发协调者和智能体的输入。
Tool finished.|Công cụ đã chạy xong.|Outil terminé.|Werkzeug fertig.|ツールの実行が完了しました。|도구 실행을 완료했습니다.|工具运行完毕。
Trusted publisher public key|Khóa công khai của nhà phát hành tin cậy|Clé publique de l’éditeur de confiance|Öffentlicher Schlüssel des vertrauenswürdigen Herausgebers|信頼する発行元の公開鍵|신뢰하는 게시자의 공개 키|受信任发布者的公钥
Type|Loại|Type|Typ|種類|유형|类型
Use my API key|Dùng khóa API của tôi|Utiliser ma clé API|Eigenen API-Schlüssel verwenden|自分の API キーを使う|내 API 키 사용|使用我的 API 密钥
Use provider default|Dùng mặc định của nhà cung cấp|Utiliser le modèle par défaut du fournisseur|Anbietervorgabe verwenden|プロバイダーの既定値を使用|제공업체 기본값 사용|使用提供商的默认模型
Verify signature|Xác minh chữ ký|Vérifier la signature|Signatur prüfen|署名を検証|서명 확인|验证签名
WAV file is too large.|Tệp WAV quá lớn.|Le fichier WAV est trop volumineux.|Die WAV-Datei ist zu groß.|WAV ファイルが大きすぎます。|WAV 파일이 너무 큽니다.|WAV 文件过大。
Website|Trang web|Site web|Website|ウェブサイト|웹사이트|网站
Workflow graph|Sơ đồ quy trình|Graphe du flux de travail|Workflow-Diagramm|ワークフローグラフ|워크플로 그래프|工作流图
Workflow name|Tên quy trình|Nom du flux de travail|Workflow-Name|ワークフロー名|워크플로 이름|工作流名称
Your redacted transcript appears here.|Bản chép lời đã che thông tin nhạy cảm sẽ xuất hiện ở đây.|La transcription masquée s’affiche ici.|Das geschwärzte Transkript erscheint hier.|機密情報を除いた文字起こしがここに表示されます。|민감 정보를 가린 텍스트가 여기에 표시됩니다.|遮盖敏感信息后的转录文本将显示在此处。
Zoom in|Phóng to|Agrandir|Vergrößern|拡大|확대|放大
Zoom out|Thu nhỏ|Réduire|Verkleinern|縮小|축소|缩小
left|Trái|Gauche|Links|左|왼쪽|左
right|Phải|Droite|Rechts|右|오른쪽|右
top|Trên|Haut|Oben|上|위|上
bottom|Dưới|Bas|Unten|下|아래|下
LAN address|Địa chỉ LAN|Adresse LAN|LAN-Adresse|LAN アドレス|LAN 주소|局域网地址
Remote URL|URL từ xa|URL distante|Remote-URL|リモート URL|원격 URL|远程 URL
Save & Refresh|Lưu và làm mới|Enregistrer et actualiser|Speichern und aktualisieren|保存して更新|저장 후 새로 고침|保存并刷新
Start sharing|Bắt đầu chia sẻ|Démarrer le partage|Freigabe starten|共有を開始|공유 시작|开始共享
Pause sharing|Tạm dừng chia sẻ|Mettre le partage en pause|Freigabe pausieren|共有を一時停止|공유 일시 정지|暂停共享
Privacy: Off|Riêng tư: Tắt|Confidentialité : désactivée|Sichtschutz: aus|プライバシー：オフ|개인정보 보호: 켜지 않음|隐私保护：关闭
Privacy: On|Riêng tư: Bật|Confidentialité : activée|Sichtschutz: an|プライバシー：オン|개인정보 보호: 켜짐|隐私保护：开启
Type text to send|Nhập văn bản cần gửi|Saisir le texte à envoyer|Zu sendenden Text eingeben|送信するテキストを入力|보낼 텍스트 입력|输入要发送的文字
Display topology rollback is armed.|Đã bật khôi phục bố trí màn hình.|Le retour à la disposition initiale est activé.|Wiederherstellung der Anzeigeanordnung ist aktiviert.|画面配置の復元が設定されています。|화면 배치 복구가 설정되었습니다.|已启用显示布局恢复。
Display topology rolls back when a session ends.|Bố trí màn hình sẽ được khôi phục khi phiên kết thúc.|La disposition est rétablie à la fin de la session.|Die Anzeigeanordnung wird am Sitzungsende wiederhergestellt.|セッション終了時に画面配置が復元されます。|세션 종료 시 화면 배치가 복원됩니다.|会话结束后会恢复显示布局。
Virtual display driver unavailable.|Không có trình điều khiển màn hình ảo.|Pilote d’écran virtuel indisponible.|Treiber für virtuelle Anzeige nicht verfügbar.|仮想ディスプレイドライバーが利用できません。|가상 디스플레이 드라이버를 사용할 수 없습니다.|虚拟显示驱动不可用。
Expires|Hết hạn lúc|Expire à|Läuft ab um|有効期限|만료 시간|过期时间
Remove|Gỡ|Retirer|Entfernen|削除|제거|移除
No screen edges configured.|Chưa thiết lập cạnh màn hình.|Aucun bord d’écran configuré.|Keine Bildschirmränder eingerichtet.|画面の端は未設定です。|설정된 화면 가장자리가 없습니다.|尚未配置屏幕边缘。
Revoke this device’s access?|Thu hồi quyền truy cập của thiết bị này?|Révoquer l’accès de cet appareil ?|Zugriff dieses Geräts widerrufen?|このデバイスのアクセスを取り消しますか？|이 기기의 접근 권한을 취소할까요?|撤销此设备的访问权限？
Copied.|Đã sao chép.|Copié.|Kopiert.|コピーしました。|복사했습니다.|已复制。
No verified playbooks installed.|Chưa cài đặt kịch bản đã xác minh.|Aucun guide vérifié installé.|Keine verifizierten Playbooks installiert.|検証済みのプレイブックはインストールされていません。|설치된 검증 플레이북이 없습니다.|尚未安装已验证的操作手册。
contributions staged for review.|đóng góp đang chờ xét duyệt.|contribution(s) en attente de révision.|Beiträge zur Prüfung vorgemerkt.|件の投稿が審査待ちです。|개의 기여가 검토 대기 중입니다.|项贡献等待审核。
Verified|Đã xác minh|Vérifié|Verifiziert|検証済み|검증됨|已验证
Verified playbook installed.|Đã cài đặt kịch bản đã xác minh.|Guide vérifié installé.|Verifiziertes Playbook installiert.|検証済みのプレイブックをインストールしました。|검증된 플레이북을 설치했습니다.|已安装已验证的操作手册。
Ed25519 signature verified.|Đã xác minh chữ ký Ed25519.|Signature Ed25519 vérifiée.|Ed25519-Signatur verifiziert.|Ed25519 署名を検証しました。|Ed25519 서명을 검증했습니다.|已验证 Ed25519 签名。
Structural anchors scrubbed and staged.|Đã làm sạch các điểm neo cấu trúc và đưa vào hàng chờ.|Repères structurels anonymisés et mis en attente.|Strukturanker bereinigt und vorgemerkt.|構造アンカーを匿名化し、審査待ちにしました。|구조 앵커에서 민감 정보를 제거하고 검토 대기열에 추가했습니다.|已清理结构锚点并提交审核。
Paired|Đã ghép nối|Associé|Gekoppelt|ペアリング済み|페어링됨|已配对
Revoked|Đã thu hồi|Révoqué|Widerrufen|アクセス取り消し済み|액세스 취소됨|已撤销
Personal|Cá nhân|Personnelle|Persönlich|パーソナル|개인|个人
Credentials redacted|Đã che thông tin xác thực|Identifiants masqués|Zugangsdaten geschwärzt|認証情報をマスクしました|인증 정보를 가렸습니다|已遮盖凭据
Record a sample or choose a WAV file smaller than 48 MiB.|Hãy ghi âm mẫu hoặc chọn tệp WAV nhỏ hơn 48 MiB.|Enregistrez un échantillon ou choisissez un fichier WAV de moins de 48 Mio.|Nehmen Sie eine Probe auf oder wählen Sie eine WAV-Datei unter 48 MiB.|サンプルを録音するか、48 MiB 未満の WAV ファイルを選択してください。|샘플을 녹음하거나 48 MiB 미만의 WAV 파일을 선택하세요.|请录制样本或选择小于 48 MiB 的 WAV 文件。
Personal voice created. Raw WAV purged.|Đã tạo giọng cá nhân và xóa tệp WAV gốc.|Voix personnalisée créée. Fichier WAV d’origine supprimé.|Persönliche Stimme erstellt. Original-WAV gelöscht.|パーソナル音声を作成し、元の WAV を削除しました。|개인 음성을 만들고 원본 WAV를 삭제했습니다.|已创建个人声音并清除原始 WAV。
Personal voice created.|Đã tạo giọng cá nhân.|Voix personnalisée créée.|Persönliche Stimme erstellt.|パーソナル音声を作成しました。|개인 음성을 만들었습니다.|已创建个人声音。
Sample ready.|Mẫu ghi âm đã sẵn sàng.|Échantillon prêt.|Aufnahme bereit.|サンプルの準備ができました。|샘플이 준비되었습니다.|样本已就绪。
Select|Chọn|Sélectionner|Auswählen|選択|선택|选择
No PCs appeared on this network.|Không tìm thấy PC nào trên mạng này.|Aucun PC détecté sur ce réseau.|Keine PCs in diesem Netzwerk gefunden.|このネットワークで PC が見つかりませんでした。|이 네트워크에서 PC를 찾지 못했습니다.|在此网络中未发现电脑。
Scan LAN and select a PC first.|Hãy quét mạng LAN và chọn một PC trước.|Scannez le réseau local et sélectionnez d’abord un PC.|Durchsuchen Sie zuerst das LAN und wählen Sie einen PC aus.|先に LAN を検索して PC を選択してください。|먼저 LAN을 검색한 후 PC를 선택하세요.|请先扫描局域网并选择一台电脑。
Clipboard text shared.|Đã chia sẻ văn bản trong bảng tạm.|Texte du presse-papiers partagé.|Zwischenablagetext geteilt.|クリップボードのテキストを共有しました。|클립보드 텍스트를 공유했습니다.|已共享剪贴板文本。
No shared text is available.|Không có văn bản được chia sẻ.|Aucun texte partagé disponible.|Kein geteilter Text verfügbar.|共有テキストがありません。|공유된 텍스트가 없습니다.|没有可用的共享文本。
PC paired. Connect when ready.|Đã ghép nối PC. Hãy kết nối khi sẵn sàng.|PC associé. Connectez-vous quand vous êtes prêt.|PC gekoppelt. Stellen Sie die Verbindung her, wenn Sie bereit sind.|PC とペアリングしました。準備ができたら接続してください。|PC를 페어링했습니다. 준비되면 연결하세요.|电脑已配对，准备就绪后即可连接。
Completed|Đã hoàn thành|Terminé|Abgeschlossen|完了|완료|已完成
Failed|Thất bại|Échec|Fehlgeschlagen|失敗|실패|失败
Connecting…|Đang kết nối…|Connexion en cours…|Verbindung wird hergestellt…|接続中…|연결 중…|正在连接…
Waiting for first frame…|Đang chờ khung hình đầu tiên…|En attente de la première image…|Erstes Bild wird erwartet…|最初のフレームを待機中…|첫 프레임을 기다리는 중…|正在等待首帧…
PC ID|ID của PC|Identifiant du PC|PC-ID|PC ID|PC ID|电脑 ID
Open this screen in TetherPane.|Hãy mở màn hình này trong TetherPane.|Ouvrez cet écran dans TetherPane.|Öffnen Sie diesen Bildschirm in TetherPane.|この画面は TetherPane で開いてください。|TetherPane에서 이 화면을 여세요.|请在 TetherPane 中打开此界面。
This action timed out.|Thao tác đã hết thời gian chờ.|Le délai de cette action a expiré.|Zeitlimit für diese Aktion überschritten.|操作がタイムアウトしました。|작업 시간이 초과되었습니다.|操作超时。
Attachment data is incomplete.|Dữ liệu tệp đính kèm chưa đầy đủ.|Les données de la pièce jointe sont incomplètes.|Die Anhangsdaten sind unvollständig.|添付ファイルのデータが不完全です。|첨부 파일 데이터가 불완전합니다.|附件数据不完整。
Local data cleared.|Đã xóa dữ liệu cục bộ.|Données locales effacées.|Lokale Daten gelöscht.|ローカルデータを消去しました。|로컬 데이터를 지웠습니다.|已清除本地数据。
1. Plan|1. Điều phối|1. Planifier|1. Planen|1. 計画|1. 계획|1. 规划
2. Execute|2. Thực thi|2. Exécuter|2. Ausführen|2. 実行|2. 실행|2. 执行
3. Verify (QA)|3. Kiểm tra (QA)|3. Vérifier (QA)|3. Prüfen (QS)|3. 検証 (QA)|3. 검증 (QA)|3. 验证 (QA)
Add Step|Thêm bước|Ajouter une étape|Schritt hinzufügen|ステップを追加|단계 추가|添加步骤
More|Thêm|Plus|Mehr|その他|더 보기|更多
Apply to All Steps|Áp dụng cho mọi bước|Appliquer à toutes les étapes|Auf alle Schritte anwenden|すべてのステップに適用|모든 단계에 적용|应用到所有步骤
Step options|Tùy chọn bước|Options de l’étape|Schrittoptionen|ステップ設定|단계 옵션|步骤选项
Mixed models|Nhiều mô hình|Modèles mixtes|Gemischte Modelle|混在モデル|혼합 모델|混合模型
Assign a task to this workflow…|Giao nhiệm vụ cho quy trình này…|Assigner une tâche à ce flux…|Diesem Workflow eine Aufgabe zuweisen…|このワークフローにタスクを割り当て…|이 워크플로에 작업 지정…|为此工作流分配任务…
Default model|Mô hình mặc định|Modèle par défaut|Standardmodell|既定のモデル|기본 모델|默认模型
AI Arena & Radar|Phòng Lab AI & Radar|Arène IA & Radar|KI-Arena & Radar|AI アリーナ & レーダー|AI 아레나 & 레이더|AI 竞技场与雷达
Models refreshed.|Đã làm mới mô hình.|Modèles actualisés.|Modelle aktualisiert.|モデルを更新しました。|모델을 새로 고쳤습니다.|模型已刷新。
Workflow loaded into ACP.|Đã nạp quy trình vào ACP.|Flux chargé dans ACP.|Workflow in ACP geladen.|ワークフローを ACP に読み込みました。|워크플로를 ACP에 불러왔습니다.|工作流已载入 ACP。
`.trim().split("\n").map(line => {const [key,...values] = line.split("|"); return [key,values];}));
  const langOrder = ["vi","fr","de","ja","ko","zh"];
  function t(text,locale = language) { return translations.get(text)?.[langOrder.indexOf(locale)] || text; }
  const localizedText = [];
  const localizedAttributes = [];
  const tree = document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
  while (tree.nextNode()) {
    const node = tree.currentNode;
    if (node.data.trim()) {
      const raw = node.data.trim();
      localizedText.push([node,raw,node.data.slice(0,node.data.indexOf(raw)),node.data.slice(node.data.indexOf(raw) + raw.length)]);
    }
  }
  for (const name of ["placeholder","aria-label","alt"]) {
    document.querySelectorAll("[" + name + "]").forEach(node => localizedAttributes.push([node,name,node.getAttribute(name)]));
  }
  function applyLanguage() {
    document.documentElement.lang = language;
    window.TetherHudPalette?.setLanguage?.(language);
    window.TetherArenaRadar?.setLanguage?.(language);
    for (const [node,text,before,after] of localizedText) node.data = before + t(text) + after;
    for (const [node,name,text] of localizedAttributes) node.setAttribute(name,t(text));
    for (const [id,label] of localizedValues) $(id).textContent = t(label);
    show("language-menu",language.toUpperCase() + " ▾");
    updateStatus();
    show("share-state",t(statusText === "Ready" ? "Active" : "Paused"));
    renderQr();
    renderSharingButtons(); renderDisplays(); renderInvite(); renderLinks(); renderDevices();
    renderPlaybooks(); renderLog(); renderScanResults();
    renderIdes(); renderWorkspace(); renderSessions(); renderMessages(); renderHardware();
    renderChatModel();
    if (graph) updateGraphs(); else { renderProjectButton(); renderDockModel(); }
    renderNodePicker();
    if (!chats.length) choose("chats",[{id:"",title:t("New conversation")}],item => item.id,item => item.title);
  }


  window.__tetherpaneRefresh = guarded(async () => {
    if (page === "connect") await Promise.all([loadShare(),loadIdes(),loadAccount()]);
    else if (page === "chat") await loadChats();
    else if (page === "assistant") await loadHardware();
    else if (page === "acp" && !graphBusy) await loadGraphs();
    else if (page === "appearance") $("startup").checked = Boolean((await ipc("account.startup")).enabled);
  });
  async function loadAcpGraph({name,project,nodes,edges,auto_approve} = {}) {
    if (!Array.isArray(nodes) || !nodes.length) throw new Error("Workflow has no steps.");
    const steps = nodes.map((node,index) => ({...node,id:String(node.id || graphId()),kind:node.kind || "agent",
      config:{...nodePosition(node,index),...node.config}}));
    const ids = new Set(steps.map(node => node.id));
    const links = (Array.isArray(edges) ? edges : []).filter(edge => ids.has(edge?.source) && ids.has(edge?.target))
      .map(edge => ({source:edge.source,target:edge.target}));
    const draft = {draftId:graphId(),name:String(name || "").trim() || t("New workflow"),project:String(project || "").trim(),
      nodes:steps,edges:links,auto_approve:auto_approve !== false,status:"idle",dirty:true};
    graphCache.push(draft);
    graph = draft;
    selectedNodeId = undefined;
    await openPage("acp");
    updateGraphs(); fitGraph();
    notify("Workflow loaded into ACP.");
  }
  async function openChatWithPrompt(text,autoSend = false) {
    await openPage("chat");
    const box = $("message");
    box.value = String(text ?? "");
    box.focus();
    if (autoSend) await sendChat();
  }
  async function refreshModels() {
    const catalog = await ipc("model.catalog",{refresh:true},discoveryTimeout);
    await loadModels(catalog);
    await window.TetherArenaRadar?.onEnterPage(catalog);
    notify("Models refreshed.");
  }
  const longIpc = {"arena.run":900000,"model.catalog":discoveryTimeout,"git.radar":discoveryTimeout,"workflow.templates":discoveryTimeout};
  const moduleBridge = {
    ipc:(method,params = {},timeout) => ipc(method,params,timeout ?? longIpc[method] ?? 60000),
    state:() => ({lang:language,page,theme:document.documentElement.dataset.theme,modelCatalog,workspacePath:graph?.project || workspacePath}),
    navigate:target => openPage(target),
    notify:message => notify(message),
    toggleTheme:() => changeTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark"),
    setLanguage,
    copyText:text => navigator.clipboard.writeText(String(text)),
    openChatWithPrompt,
    loadAcpGraph,
    actions:{
      runWorkflow:async () => {
        await openPage("acp");
        if (!val("workflow-task").trim() && !graph?.id) { $("workflow-task").focus(); return; }
        $("workflow-form").requestSubmit();
      },
      addStep:async () => { await openPage("acp"); $("add-node").click(); },
      resetWorkflow:async () => { await openPage("acp"); if (!$("workflow-rollback").disabled) $("workflow-rollback").click(); },
      scanGitRadar:() => { window.TetherArenaRadar?.selectRadar(); return openPage("lab"); },
      openArena:() => openPage("lab"),
      refreshModels:guarded(refreshModels)
    }
  };
  function mountModules() {
    for (const [name,options] of [["TetherHudPalette",moduleBridge],["TetherArenaRadar",{...moduleBridge,container:$("lab")}]]) {
      try { window[name]?.mount(options); } catch (error) { console.warn(name + " did not mount", error); }
    }
  }
  void guarded(async () => {
    await loadPrefs();
    mountModules();
    await openPage("connect");
  })();
})();
