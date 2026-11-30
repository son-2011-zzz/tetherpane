(() => {
  "use strict";

  const $ = id => document.getElementById(id);
  const val = id => $(id).value;
  const on = id => $(id).checked;
  const show = (id, value) => { $(id).textContent = value; };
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

  function ipc(method, params = {}) {
    return new Promise((resolve, reject) => {
      if (!window.ipc) { reject(new Error("Open this screen in TetherPane.")); return; }
      const id = String(++requestId);
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error("This action timed out."));
      }, 60000);
      pending.set(id, { resolve, reject, timer });
      try { window.ipc.postMessage(JSON.stringify({ id, method, params })); }
      catch (error) { pending.delete(id); clearTimeout(timer); reject(error); }
    });
  }

  let noticeTimer;
  function notify(message, error = false) {
    const node = $("notice");
    clearTimeout(noticeTimer);
    node.textContent = message;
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

  let page = "home";
  async function openPage(target, pair = false) {
    page = target;
    document.querySelectorAll(".page").forEach(node => { node.hidden = node.id !== page; });
    document.querySelectorAll("[data-page]").forEach(node => {
      if (node.dataset.page === page) node.setAttribute("aria-current", "page");
      else node.removeAttribute("aria-current");
    });
    if (page === "home") await loadHome();
    if (page === "remote") void pollViewer();
    if (page === "share") {
      await loadShare();
      if (pair && on("share-toggle")) await makeQr();
    }
    if (page === "voice") await Promise.all([loadVoices(), loadChats()]);
    if (page === "tools") await loadTools();
    if (page === "account") await loadAccount();
  }
  document.querySelectorAll("[data-page], [data-open]").forEach(node => node.addEventListener("click",
    guarded(() => openPage(node.dataset.page || node.dataset.open, Boolean(node.dataset.pair)))));

  function shareIndicator(enabled) {
    show("pc-indicator", enabled ? "This PC is sharing" : "Sharing is off");
    $("pc-indicator").classList.toggle("online", enabled);
  }
  async function loadHome() {
    const [state, viewer] = await Promise.all([ipc("home"), ipc("viewer.poll")]);
    shareIndicator(state.sharing);
    show("home-pc", state.pc_name + " · Your devices, displays, and conversations");
    show("home-sharing", state.sharing ? "Sharing" : "Sharing off");
    show("home-devices", state.paired_devices);
    show("home-displays", state.displays);
    show("home-voices", state.assistant.voice_count);
    list("recent", state.recent, chat => [button(chat.title, async () => {
      await openPage("voice");
      $("chats").value = chat.id;
      await showChat();
    })], "Your conversations will appear here.");
    const names = state.sessions.map(session => session.device_name + " · " + session.transport);
    if (viewer.status.connected) names.push("Remote viewer · E2EE");
    list("peers", names, name => [element("span", name)], "No connected peers.");
  }

  let invite;
  let kvmLinks = [];
  let kvmPeers = [];
  let localPcId;
  async function loadShare() {
    const [state, displays, kvm] = await Promise.all([ipc("home"), ipc("share.displays"), ipc("share.kvm.get")]);
    localPcId = state.pc_id;
    $("share-toggle").checked = state.sharing;
    $("local-privacy").checked = state.privacy;
    for (const id of ["generate-qr", "virtual-enable", "virtual-disable", "local-privacy", "kvm-save", "clip-push", "clip-pull"]) $(id).disabled = !state.sharing;
    if (!state.sharing) {
      invite = null;
      $("qr").hidden = true;
      $("copy-qr").disabled = true;
      show("lan-addresses", "");
    }
    shareIndicator(state.sharing);
    show("share-state", state.sharing ? "On · Accepting paired devices" : state.sharing_error || "Off · This PC is private");
    choose("local-display", displays.displays.filter(item => !item.is_virtual), item => item.id, displayLabel, displays.active_display_id);
    show("rollback-status", (displays.rollback_guard_armed ? "Display topology rollback is armed." : "Display topology rolls back when a session ends.") +
      (displays.vdd_ready ? "" : " Virtual display driver unavailable."));
    $("kvm-enable").checked = kvm.mesh.enabled;
    $("clip-enable").checked = kvm.mesh.clipboard_sync_enabled;
    kvmLinks = kvm.mesh.peers;
    renderLinks();
  }
  async function makeQr() {
    invite = await ipc("share.invite", { ttl_sec: 300 });
    $("qr").src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(invite.qr_svg);
    $("qr").hidden = false;
    $("copy-qr").disabled = false;
    show("lan-addresses", invite.lan_addrs.join(" · ") + " · Expires " + new Date(invite.expires_at).toLocaleTimeString());
  }
  click("generate-qr", makeQr);
  click("copy-qr", async () => {
    if (!invite || Date.parse(invite.expires_at) <= Date.now()) await makeQr();
    await copy(invite.qr_payload);
  });
  change("share-toggle", async () => {
    try { await ipc("share.set", { enabled: on("share-toggle") }); } finally { await loadShare(); }
  });
  change("local-privacy", async () => {
    try { await ipc("share.privacy", { enabled: on("local-privacy") }); } finally { await loadShare(); }
  });
  change("local-display", () => ipc("share.display.active", { display_id: val("local-display") }));
  for (const [id, enabled] of [["virtual-enable", true], ["virtual-disable", false]]) {
    click(id, async () => { await ipc("share.display.virtual", { preset: val("preset"), enabled }); await loadShare(); });
  }
  function renderLinks() {
    list("kvm-edges", kvmLinks, link => [
      element("span", link.peer_name + " · " + link.edge),
      button("Remove", () => { kvmLinks = kvmLinks.filter(item => item !== link); renderLinks(); }),
    ], "No screen edges configured.");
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

  click("scan", async () => list("scan-results", await ipc("viewer.scan"), peer => [
    element("span", peer.host_name + " · " + peer.address),
    button("Select", () => { $("address").value = peer.address; $("use-relay").checked = false; $("ticket").focus(); }),
  ], "No PCs appeared on this network."));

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
  click("connect", () => connect("remote"));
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
    show("viewer-state", "Connecting…");
    try {
      const sharp = on("sharp");
      const result = kind === "loopback" ? await ipc("viewer.loopback", { sharp })
        : await ipc("viewer.connect", { address: val("address"), ticket: val("ticket"), device_id: deviceId, relay: on("use-relay"), sharp });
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
    show("hud", (status.rtt_ms ?? "—") + " ms · " + (status.fps ?? 0) + " FPS");
    show("encryption", status.connected ? "E2EE" + (status.negotiated?.chroma_444 ? " · 4:4:4" : "") : "Disconnected");
    $("viewer-state").hidden = status.connected && lastFrame !== null && !status.notice;
    show("viewer-state", status.error || status.notice || (status.connected ? "Waiting for first frame…" : "Connect to a PC to view its screen."));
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
    if (painting || page !== "remote" || !stream.connected) return;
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
      if (page === "remote" && stream.connected) paintTimer = setTimeout(pollViewer, 30);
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
  async function loadVoices() {
    catalog ??= await ipc("voice.catalog");
    const result = await ipc("voice.clone.list");
    clones = result.slots;
    choose("language", catalog.languages, item => item.id, item => item.label);
    voiceOptions();
    show("clone-slots", clones.length + " / " + (result.cap ?? "Unlimited") + " slots");
    list("clones", clones, clone => [
      element("span", clone.name + " · Raw WAV purged"),
      button("Remove", async () => { await ipc("voice.clone.delete", { id: clone.id }); await loadVoices(); }),
    ]);
  }
  function voiceOptions() {
    const lang = val("language");
    const items = [...catalog.voices.filter(item => item.lang === lang),
      ...clones.filter(item => item.lang === lang).map(item => ({ voice_id: item.id, name: item.name + " · Personal" }))];
    choose("voice-profile", items, item => item.voice_id, item => item.name);
  }
  change("language", voiceOptions);
  click("speak", async () => {
    const result = await ipc("voice.speak", { text: val("speech-text"), voice_id: val("voice-profile"), muted: on("speech-muted") });
    const card = result.transcript_card;
    show("transcript", card.display_text);
    show("transcript-meta", card.redacted ? "Credentials redacted" : card.voice_id);
    $("copy-transcript").disabled = false;
  });
  click("speech-stop", () => ipc("voice.stop"));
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
    show("stt-output", result.text || "No speech energy detected.");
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
    const mic = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1 } });
    let audio;
    try {
      audio = new AudioContext();
      const input = audio.createMediaStreamSource(mic);
      const processor = audio.createScriptProcessor(4096, 1, 1);
      const muted = audio.createGain();
      muted.gain.value = 0;
      const blocks = [];
      processor.onaudioprocess = event => blocks.push(new Float32Array(event.inputBuffer.getChannelData(0)));
      input.connect(processor); processor.connect(muted); muted.connect(audio.destination);
      await audio.resume();
      recording = { mic, audio, processor, blocks, timer: setTimeout(guarded(stopRecording), 30000) };
      show("record", "Stop recording");
    } catch (error) {
      mic.getTracks().forEach(track => track.stop());
      if (audio) await audio.close();
      throw error;
    }
  });
  async function stopRecording() {
    if (!recording) return;
    const { mic, audio, processor, blocks, timer } = recording;
    recording = null;
    clearTimeout(timer);
    processor.disconnect();
    mic.getTracks().forEach(track => track.stop());
    await audio.close();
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
    sample?.fill(0); sample = bytes;
    $("voice-file").value = "";
    show("record", "Record sample");
    notify("Sample ready.");
  }

  let conversation;
  async function loadChats(selected) {
    const chats = await ipc("chat.list", { include_archived: on("include-archived") });
    choose("chats", chats, item => item.id, item => (item.starred ? "★ " : "") + item.title + (item.archived ? " (archived)" : ""), selected);
    await showChat();
  }
  async function showChat() {
    const id = val("chats");
    conversation = id ? await ipc("chat.get", { id }) : null;
    const messages = $("messages");
    messages.replaceChildren(...(conversation?.messages ?? []).map(message => {
      const attachment = message.attachment;
      if (!attachment) return element("div", message.content, "message " + message.role);
      const row = element("div", undefined, "entry");
      row.append(element("span", attachment.name + " · SHA-256 verified"), button("Save", () => download(attachment)));
      return row;
    }));
    if (!messages.firstChild) messages.append(element("p", conversation ? "No messages yet." : "Create a conversation to get started."));
    messages.scrollTop = messages.scrollHeight;
    show("chat-pin", conversation?.pinned ? "Unpin" : "Pin");
    show("chat-star", conversation?.starred ? "Unstar" : "Star");
    show("chat-archive", conversation?.archived ? "Unarchive" : "Archive");
    for (const id of ["chat-rename", "chat-pin", "chat-star", "chat-archive", "chat-delete", "send-chat", "ask-brain", "attach"]) $(id).disabled = !conversation;
  }
  change("chats", showChat);
  change("include-archived", () => loadChats());
  click("chat-new", async () => {
    const title = prompt("Conversation name", "New conversation");
    if (title === null) return;
    const chat = await ipc("chat.create", { title });
    await loadChats(chat.id);
  });
  click("chat-rename", async () => {
    const title = prompt("Conversation name", conversation.title);
    if (title === null) return;
    await ipc("chat.rename", { id: conversation.id, title });
    await loadChats();
  });
  for (const action of ["pin", "star", "archive", "delete"]) {
    click("chat-" + action, async () => {
      if (action === "delete" && !confirm("Delete this conversation?")) return;
      await ipc("chat." + action, { id: conversation.id });
      await loadChats();
    });
  }
  async function sendChat(ask) {
    const content = val("message").trim();
    if (!content) return;
    const { id, messages: history } = conversation;
    await ipc("chat.message", { id, content });
    $("message").value = "";
    await showChat();
    if (ask) {
      const reply = await ipc("brain.reply", { prompt: content, history });
      await ipc("chat.message", { id, role: "assistant", content: reply.reply_text });
      await showChat();
    }
  }
  click("send-chat", () => sendChat(false));
  click("ask-brain", () => sendChat(true));
  click("attach", async () => {
    const file = $("chat-file").files[0];
    if (!file) throw new Error("Choose a file to attach.");
    const status = await ipc("assistant.status");
    if (status.media_cap_bytes !== null && file.size > status.media_cap_bytes) throw new Error("This file exceeds your tier limit.");
    const upload = await ipc("media.begin", { chat_id: conversation.id, filename: file.name, size: file.size });
    try {
      for (let offset = 0; offset < file.size; offset += 1048576) {
        const data_b64 = base64(new Uint8Array(await file.slice(offset, offset + 1048576).arrayBuffer()));
        await ipc("media.chunk", { ...upload, offset, data_b64 });
      }
      await ipc("media.finish", upload);
    } catch (error) { await ipc("media.cancel", upload); throw error; }
    $("chat-file").value = "";
    await showChat();
  });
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

  let workflows = [];
  let workflow;
  $("workflow-graph").value = JSON.stringify({
    nodes: [
      { id: "text", kind: "text", label: "Read text", config: { text: "Text to review" } },
      { id: "redact", kind: "redact", label: "Mask credentials" },
      { id: "review", kind: "gate", label: "Approve review" },
      { id: "output", kind: "output", label: "Publish output" },
    ],
    edges: [{ source: "text", target: "redact" }, { source: "redact", target: "review" }, { source: "review", target: "output" }],
  }, null, 2);
  async function loadTools() {
    const [tools, ides, state] = await Promise.all([ipc("mcp.list"), ipc("ide.detect"), ipc("assistant.status")]);
    list("tools-list", tools.tools, tool => {
      const details = element("details");
      details.append(element("summary", tool.name), element("p", tool.description),
        element("pre", JSON.stringify(tool.inputSchema, null, 2)));
      return [details];
    });
    list("ide-list", ides.targets, ide => {
      const input = element("input");
      input.type = "checkbox"; input.value = ide.id; input.checked = ide.detected;
      const label = element("label", undefined, "check");
      label.append(input, element("span", ide.name));
      return [label];
    });
    $("brain-source").value = state.brain.source;
    $("brain-provider").value = state.brain.provider;
    $("brain-model").value = state.brain.model;
    await Promise.all([loadWorkflows(), loadPlaybooks()]);
  }
  click("ide-link", async () => {
    const targets = Array.from($("ide-list").querySelectorAll("input:checked"), input => input.value);
    if (!targets.length) throw new Error("Select at least one IDE.");
    const result = await ipc("ide.link", { targets });
    const errors = result.targets.filter(item => item.error).map(item => item.name + " · " + item.error);
    notify(result.targets.filter(item => item.linked).length + " IDEs linked." + (errors.length ? " " + errors.join(" ") : ""), Boolean(errors.length));
  });
  click("brain-save", async () => {
    await ipc("brain.configure", { source: val("brain-source"), provider: val("brain-provider"), model: val("brain-model"), api_key: val("brain-key") });
    $("brain-key").value = "";
    notify("Assistant settings saved.");
  });
  async function loadPlaybooks() {
    const result = await ipc("playbook.list");
    list("playbook-list", result.playbooks, item => [element("span", item.target + " · Verified")],
      result.staged_count ? result.staged_count + " contributions staged for review." : "No verified playbooks installed.");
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
  async function loadWorkflows(selected) {
    workflows = await ipc("workflow.list");
    choose("workflows", workflows, item => item.id, item => item.name, selected);
    renderWorkflow();
  }
  function renderWorkflow() {
    workflow = workflows.find(item => item.id === val("workflows"));
    const nodes = [];
    if (workflow) {
      for (const node of workflow.nodes) {
        const done = workflow.executed_nodes.includes(node.id);
        const waiting = workflow.paused_node_id === node.id;
        const label = element("span", (node.label || node.id) + (waiting ? " · Awaiting approval" : ""),
          "node" + (done ? " done" : waiting ? " gate" : ""));
        nodes.push(label);
      }
      nodes.push(element("div", workflow.edges.map(edge => edge.source + " → " + edge.target).join(" · ")),
        element("span", workflow.status.replaceAll("_", " "), "badge"));
      if (workflow.status === "completed") {
        const output = workflow.nodes.filter(node => node.kind === "output").map(node => workflow.node_outputs[node.id]).join("\n");
        if (output) nodes.push(element("output", output));
      }
    }
    $("workflow-view").replaceChildren(...nodes);
    $("workflow-run").disabled = !workflow;
    $("workflow-rollback").disabled = !workflow;
    $("workflow-approve").disabled = !workflow?.paused_node_id;
  }
  change("workflows", renderWorkflow);
  click("workflow-create", async () => {
    const result = await ipc("workflow.create", { ...JSON.parse(val("workflow-graph")), name: val("workflow-name") });
    await loadWorkflows(result.id);
  });
  for (const action of ["run", "approve", "rollback"]) {
    click("workflow-" + action, async () => {
      await ipc("workflow." + (action === "approve" ? "approve_gate" : action), { id: workflow.id, node_id: workflow.paused_node_id });
      await loadWorkflows();
    });
  }
  async function loadAccount() {
    const [state, devices, relay, startup] = await Promise.all([
      ipc("assistant.status"), ipc("share.devices"), ipc("share.relay.status"), ipc("account.startup"),
    ]);
    $("tier").value = state.tier;
    show("tier-summary", (state.voice_slot_cap ?? "Unlimited") + " personal voices · " +
      (state.media_cap_bytes === null ? "Unlimited attachment size" : state.media_cap_bytes / 1048576 + " MiB per attachment"));
    $("startup").checked = startup.enabled;
    show("relay-state", relay.attached ? "Attached" : relay.last_error || "No relay attached");
    list("devices", devices.devices, device => [
      element("span", device.device_name + " · " + device.status),
      button(device.device_lock_enforced ? "Unlock" : "Device Lock", async () => {
        await ipc("share.device.lock", { id: device.device_id, enabled: !device.device_lock_enforced }); await loadAccount();
      }),
      button("Revoke", async () => {
        if (!confirm("Revoke this device's access?")) return;
        await ipc("share.device.revoke", { id: device.device_id }); await loadAccount();
      }),
    ], "No devices paired.");
  }
  change("tier", async () => { await ipc("account.tier", { tier: val("tier") }); await loadAccount(); });
  change("startup", async () => {
    try { await ipc("account.startup", { enabled: on("startup") }); } finally { await loadAccount(); }
  });
  click("entitlement-install", async () => {
    await ipc("share.entitlement", { entitlement_ticket: val("entitlement") });
    $("entitlement").value = "";
    await loadAccount();
    notify("Sharing entitlement installed.");
  });
  click("relay-attach", async () => {
    await ipc("share.relay.attach", { relay_url: val("relay-url"), relay_ticket: val("relay-ticket") });
    $("relay-ticket").value = "";
    await loadAccount();
  });
  click("relay-detach", async () => { await ipc("share.relay.detach"); await loadAccount(); });
  click("clear", async () => {
    if (!confirm("Clear conversations, voices, workflows, paired devices, and local settings?")) return;
    await stopRecording();
    await ipc("account.clear");
    sample?.fill(0); sample = null; mode = null;
    $("ticket").value = "";
    $("speech-text").value = "";
    show("transcript", "Your redacted transcript appears here.");
    showViewer({ connected: false });
    await openPage("home");
    notify("Local data cleared.");
  });

  window.__tetherpaneRefresh = guarded(async () => {
    if (page === "home") await loadHome();
    else if (page === "share") await loadShare();
    else {
      shareIndicator((await ipc("home")).sharing);
      if (page === "account") await loadAccount();
    }
  });
  void guarded(loadHome)();
  setInterval(() => { if (page === "home") void guarded(loadHome)(); }, 8000);
})();
