"""Embedded HTML UI for the TetherPane local bridge."""

from __future__ import annotations

import html
from urllib.parse import quote

from .mcp_server import BridgeContext, MCP_TOOL_DEFINITIONS

_STYLESHEET = """
:root {
  --sd-bg: #f8faf9;
  --sd-surface: #eff4f1;
  --sd-surface-alt: #e4eee8;
  --sd-border: #d5dfd9;
  --sd-text: #0f1f18;
  --sd-text-muted: #4a5d54;
  --sd-accent: #0f766e;
  --sd-accent-contrast: #ffffff;
  --sd-success: #15803d;
  --sd-warning: #b45309;
  --sd-danger: #b91c1c;
  --sd-radius: 12px;
  --sd-space-sm: 8px;
  --sd-space-md: 16px;
  --sd-space-lg: 24px;
  --sd-font-sans: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  --sd-font-mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

* { box-sizing: border-box; }
body {
  margin: 0;
  font-family: var(--sd-font-sans);
  background: var(--sd-bg);
  color: var(--sd-text);
  line-height: 1.5;
}
header.sd-nav {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sd-space-md) var(--sd-space-lg);
  background: var(--sd-surface);
  border-bottom: 1px solid var(--sd-border);
}
.sd-brand {
  font-weight: 700;
  letter-spacing: 0.02em;
  color: var(--sd-text);
  text-decoration: none;
}
nav.sd-links {
  display: flex;
  gap: var(--sd-space-sm);
  flex-wrap: wrap;
}
nav.sd-links a {
  color: var(--sd-text-muted);
  text-decoration: none;
  padding: 6px 12px;
  border-radius: var(--sd-radius);
  border: 1px solid transparent;
}
nav.sd-links a.active,
nav.sd-links a:hover {
  color: var(--sd-text);
  background: var(--sd-surface-alt);
  border-color: var(--sd-border);
}
main.sd-container {
  max-width: 1120px;
  margin: 0 auto;
  padding: var(--sd-space-lg);
}
.sd-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
  gap: var(--sd-space-md);
}
.sd-card {
  background: var(--sd-surface);
  border: 1px solid var(--sd-border);
  border-radius: var(--sd-radius);
  padding: var(--sd-space-md);
}
.sd-badge {
  display: inline-block;
  padding: 2px 10px;
  border-radius: 999px;
  font-size: 0.78rem;
  font-weight: 600;
  background: var(--sd-surface-alt);
  border: 1px solid var(--sd-border);
  color: var(--sd-accent);
}
.sd-badge-success { color: var(--sd-success); }
.sd-badge-warn { color: var(--sd-warning); }
.sd-muted { color: var(--sd-text-muted); font-size: 0.92rem; }
.sd-code {
  font-family: var(--sd-font-mono);
  font-size: 0.85rem;
  background: var(--sd-surface-alt);
  padding: 2px 6px;
  border-radius: 6px;
}
table.sd-table {
  width: 100%;
  border-collapse: collapse;
  margin-top: var(--sd-space-sm);
}
table.sd-table th,
table.sd-table td {
  text-align: left;
  padding: 8px 10px;
  border-bottom: 1px solid var(--sd-border);
  font-size: 0.9rem;
}
table.sd-table th { color: var(--sd-text-muted); font-weight: 600; }
button.sd-btn {
  background: var(--sd-accent);
  color: var(--sd-accent-contrast);
  border: none;
  border-radius: var(--sd-radius);
  padding: 8px 14px;
  font-weight: 600;
  cursor: pointer;
}
.sd-transcript { margin-block: var(--sd-space-sm); }
.sd-transcript summary { font-weight: 700; cursor: pointer; }
.sd-transcript p { white-space: pre-wrap; overflow-wrap: anywhere; }
.sd-transcript audio { display: block; max-width: 100%; margin-block: var(--sd-space-sm); }
.sd-response-form textarea {
  display: block;
  width: 100%;
  margin-block: var(--sd-space-sm);
  padding: var(--sd-space-sm);
  color: var(--sd-text);
  background: var(--sd-bg);
  border: 1px solid var(--sd-text-muted);
  border-radius: var(--sd-space-sm);
  font: inherit;
}
"""

_TRANSCRIPT_SCRIPT = """
document.addEventListener("click", async (event) => {
  const button = event.target.closest("[data-copy-transcript]");
  if (!button) return;
  const card = button.closest(".sd-transcript");
  const text = card.querySelector("[data-transcript-text]");
  const status = card.querySelector("[role=status]");
  try {
    await navigator.clipboard.writeText(text.textContent);
    status.textContent = "Copied.";
  } catch {
    const selection = window.getSelection();
    const range = document.createRange();
    range.selectNodeContents(text);
    selection.removeAllRanges();
    selection.addRange(range);
    status.textContent = "Text selected. Use your copy shortcut.";
  }
});

for (const form of document.querySelectorAll(".sd-response-form")) {
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const text = form.elements.text;
    if (!text.value.trim()) return;
    const submit = form.querySelector("button");
    const status = form.querySelector("[role=status]");
    const creating = form.hasAttribute("data-new-conversation");
    submit.disabled = true;
    status.textContent = "";
    try {
      const response = await fetch(form.getAttribute("action"), {
        method: "POST",
        headers: {"Content-Type": "application/json"},
        body: JSON.stringify(creating ? {action: "create", title: text.value} : {text: text.value}),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error);
      if (creating) {
        window.location.reload();
        return;
      }
      const card = document.getElementById("transcript-template").content.cloneNode(true);
      card.querySelector("summary").textContent = result.transcript.title;
      card.querySelector("[data-transcript-text]").textContent = result.transcript.text;
      if (result.audio_wav_b64) {
        const audio = document.createElement("audio");
        audio.controls = true;
        audio.src = "data:audio/wav;base64," + result.audio_wav_b64;
        card.querySelector(".sd-transcript").append(audio);
      }
      form.nextElementSibling.append(card);
      text.value = "";
    } catch (error) {
      status.textContent = error.message || "Could not get a response.";
    } finally {
      submit.disabled = false;
    }
  });
}
"""


def transcript_payload(title: str, text: str) -> dict[str, str]:
    return {"title": title, "text": text}


def _render_transcript(transcript: dict[str, str]) -> str:
    return (
        '<details class="sd-card sd-transcript" open>'
        f'<summary>{html.escape(transcript["title"])}</summary>'
        f'<p data-transcript-text>{html.escape(transcript["text"])}</p>'
        '<button type="button" class="sd-btn" data-copy-transcript>Copy text</button> '
        '<span class="sd-muted" role="status"></span></details>'
    )


def _render_response_form(endpoint: str, label: str, button: str, cards: str = "") -> str:
    return (
        f'<form class="sd-response-form" method="post" action="{html.escape(endpoint)}">'
        f'<label>{html.escape(label)}<textarea name="text" rows="3" required></textarea></label>'
        f'<button class="sd-btn" type="submit">{html.escape(button)}</button> '
        '<span class="sd-muted" role="status"></span></form>'
        f'<div aria-live="polite">{cards}</div>'
    )


def _render_shell(title: str, active_screen: str, body_html: str) -> str:
    nav_items = [
        ("S17", "/voice", "S17 Voice Studio"),
        ("S18", "/chat", "S18 Chat & Media"),
        ("S19", "/mcp", "S19 MCP & Playbooks"),
        ("S20", "/agents", "S20 IDE Linker & DAG"),
    ]
    links = "".join(
        f'<a href="{href}" class="{"active" if code == active_screen else ""}">{html.escape(label)}</a>'
        for code, href, label in nav_items
    )
    transcript_ui = ""
    if active_screen in ("S17", "S18"):
        template = _render_transcript(transcript_payload("Response transcript", ""))
        transcript_ui = (
            f'<template id="transcript-template">{template}</template>'
            f"<script>{_TRANSCRIPT_SCRIPT}</script>"
        )
    return (
        "<!doctype html>\n"
        '<html lang="en">\n'
        "<head>\n"
        '  <meta charset="utf-8">\n'
        '  <meta name="viewport" content="width=device-width, initial-scale=1">\n'
        f"  <title>{html.escape(title)} - TetherPane Bridge</title>\n"
        f"  <style>{_STYLESHEET}</style>\n"
        "</head>\n"
        "<body>\n"
        '  <header class="sd-nav">\n'
        '    <a class="sd-brand" href="/voice">TetherPane Local Bridge</a>\n'
        f'    <nav class="sd-links" aria-label="TetherPane screens">{links}</nav>\n'
        "  </header>\n"
        f'  <main class="sd-container" data-screen="{html.escape(active_screen)}">{body_html}</main>\n'
        f"{transcript_ui}\n"
        "</body>\n"
        "</html>\n"
    )


def render_screen(screen: str, context: BridgeContext) -> str:
    norm = screen.strip().lower()
    if norm in ("", "/", "/voice", "s17"):
        return _render_s17_voice(context)
    if norm in ("/chat", "s18"):
        return _render_s18_chat(context)
    if norm in ("/mcp", "/playbooks", "s19"):
        return _render_s19_mcp_playbooks(context)
    if norm in ("/agents", "/workflows", "s20"):
        return _render_s20_ide_workflows(context)
    return _render_s17_voice(context)


def _render_s17_voice(context: BridgeContext) -> str:
    voices = context.tts.list_voices()
    slots = context.cloning.list_slots()
    audio = context.tts.get_audio_state()
    cards = "".join(
        _render_transcript(transcript_payload("Spoken transcript", text))
        for text in context.tts.recent_transcripts()
    )
    response_form = _render_response_form("/local/v1/voice/speak", "Text to speak", "Generate audio", cards)
    sample_rows = "".join(
        f"<tr><td class='sd-code'>{html.escape(str(v['voice_id']))}</td>"
        f"<td>{html.escape(str(v['name']))}</td>"
        f"<td>{html.escape(str(v['lang']))}</td>"
        f"<td>{html.escape(str(v['style']))}</td></tr>"
        for v in voices[:14]
    )
    slot_rows = (
        "".join(
            f"<tr><td class='sd-code'>{html.escape(str(s['slot_id']))}</td>"
            f"<td>{html.escape(str(s['slot_name']))}</td>"
            f"<td>{html.escape(str(s['lang']))}</td>"
            f"<td><span class='sd-badge sd-badge-success'>raw_audio_deleted={s['raw_audio_deleted']}</span></td></tr>"
            for s in slots
        )
        or "<tr><td colspan='4' class='sd-muted'>No personal voice slots cloned yet. Free=1, Pro=2, Premium=5, Ultra=unlimited.</td></tr>"
    )
    body = f"""
    <h1>S17 · Voice &amp; Personal Voice Cloning Studio</h1>
    <p class="sd-muted">Offline 7-language STT, 56 neural TTS voices with automatic credential redaction, and local personal voice embeddings with immediate raw WAV purge.</p>
    <div class="sd-grid">
      <section class="sd-card">
        <h2>Voice &amp; Audio Engine</h2>
        {response_form}
        <p><span class="sd-badge">{len(voices)} voices · 7 languages</span>
           <span class="sd-badge sd-badge-success">Auto-duck: {audio['auto_duck_enabled']}</span>
           <span class="sd-badge">Wake: {audio['wake_enabled']}</span></p>
        <p class="sd-muted">Endpoints: <span class="sd-code">POST /local/v1/voice/transcribe</span>, <span class="sd-code">POST /local/v1/voice/speak</span>, <span class="sd-code">POST /local/v1/voice/stop</span>, <span class="sd-code">GET /local/v1/voice/catalog</span></p>
      </section>
      <section class="sd-card">
        <h2>Personal Voice Cloning Slots</h2>
        <p class="sd-muted">Reference clips are converted to non-reversible 32-dim mathematical embeddings and unlinked immediately.</p>
        <table class="sd-table">
          <thead><tr><th>Slot ID</th><th>Name</th><th>Lang</th><th>Privacy</th></tr></thead>
          <tbody>{slot_rows}</tbody>
        </table>
      </section>
    </div>
    <section class="sd-card" style="margin-top: var(--sd-space-md);">
      <h2>Multilingual Voice Catalog Preview ({len(voices)} total)</h2>
      <table class="sd-table">
        <thead><tr><th>Voice ID</th><th>Name</th><th>Lang</th><th>Style</th></tr></thead>
        <tbody>{sample_rows}</tbody>
      </table>
    </section>
    """
    return _render_shell("S17 Voice Studio", "S17", body)


def _render_s18_chat(context: BridgeContext) -> str:
    convs = context.conversations.list_conversations(include_archived=True)
    uploads = context.media.list_sessions()
    threads = []
    for conv in convs:
        messages = context.conversations.list_messages(conv["id"], allow_missing=True)
        cards = "".join(
            _render_transcript(transcript_payload("Chat response transcript", msg["content"]))
            for msg in messages
            if msg["role"] == "assistant"
        )
        endpoint = f'/local/v1/conversations/{quote(conv["id"], safe="")}/messages'
        form = _render_response_form(endpoint, "Message", "Send message", cards)
        threads.append(f'<section class="sd-card"><h2>{html.escape(conv["title"])}</h2>{form}</section>')
    conv_rows = (
        "".join(
            f"<tr><td class='sd-code'>{html.escape(str(c['id']))}</td>"
            f"<td>{html.escape(str(c['title']))}</td>"
            f"<td>{html.escape(str(c['brain_source']))}</td>"
            f"<td>pin={c['is_pinned']} star={c['is_starred']} arch={c['is_archived']}</td>"
            f"<td>{c.get('message_count', 0)}</td></tr>"
            for c in convs
        )
        or "<tr><td colspan='5' class='sd-muted'>No conversations created yet. Use POST /local/v1/conversations.</td></tr>"
    )
    upload_rows = (
        "".join(
            f"<tr><td class='sd-code'>{html.escape(str(u['upload_id']))}</td>"
            f"<td>{html.escape(str(u['file_name']))}</td>"
            f"<td>{u['total_bytes']} B ({html.escape(str(u['tier']))})</td>"
            f"<td>{html.escape(str(u['status']))}</td></tr>"
            for u in uploads
        )
        or "<tr><td colspan='4' class='sd-muted'>No chunked uploads yet. Tier caps: Free 5 MB / Pro 20 MB / Premium &amp; Ultra unlimited.</td></tr>"
    )
    body = f"""
    <h1>S18 · Multi-Conversation Chat &amp; Chunked Media Hub</h1>
    <p class="sd-muted">Sync conversations (create, rename, pin, star, archive, delete) and SHA-256 verified chunked media/video uploads.</p>
    <div class="sd-grid">
      <section class="sd-card">
        <h2>Synced Conversations ({len(convs)})</h2>
        <form class="sd-response-form" data-new-conversation method="post" action="/local/v1/conversations">
          <label>Conversation title <input name="text" required></label>
          <button class="sd-btn" type="submit">New conversation</button>
          <span class="sd-muted" role="status"></span>
        </form>
        <table class="sd-table">
          <thead><tr><th>ID</th><th>Title</th><th>Brain</th><th>Flags</th><th>Msgs</th></tr></thead>
          <tbody>{conv_rows}</tbody>
        </table>
      </section>
      <section class="sd-card">
        <h2>Chunked Media Uploads ({len(uploads)})</h2>
        <table class="sd-table">
          <thead><tr><th>Upload ID</th><th>File</th><th>Size / Tier</th><th>Status</th></tr></thead>
          <tbody>{upload_rows}</tbody>
        </table>
      </section>
    </div>
    {"".join(threads)}
    """
    return _render_shell("S18 Chat & Media", "S18", body)


def _render_s19_mcp_playbooks(context: BridgeContext) -> str:
    playbooks = context.playbooks.list_playbooks()
    staged = context.playbooks.list_staged()
    tool_rows = "".join(
        f"<tr><td class='sd-code'>{html.escape(str(t['name']))}</td>"
        f"<td>{html.escape(str(t['description']))}</td></tr>"
        for t in MCP_TOOL_DEFINITIONS
    )
    pb_rows = "".join(
        f"<tr><td class='sd-code'>{html.escape(str(p['id']))}</td>"
        f"<td>{html.escape(str(p['kind']))}</td>"
        f"<td>{html.escape(str(p['target']))}</td>"
        f"<td><span class='sd-badge sd-badge-success'>Ed25519 Verified</span></td></tr>"
        for p in playbooks
    )
    body = f"""
    <h1>S19 · AI Agent MCP &amp; Verified Playbooks Console</h1>
    <p class="sd-muted">13-tool local MCP server (<span class="sd-code">POST /local/v1/mcp</span> &amp; stdio <span class="sd-code">--mcp</span>), Zero-Steal Ghost Pointer UIA/CDP, and fail-closed Ed25519 playbooks.</p>
    <div class="sd-grid">
      <section class="sd-card">
        <h2>Ed25519-Verified Playbooks ({len(playbooks)})</h2>
        <p class="sd-muted">Staged zero-PII contributions pending review: {len(staged)}</p>
        <table class="sd-table">
          <thead><tr><th>ID</th><th>Kind</th><th>Target</th><th>Signature</th></tr></thead>
          <tbody>{pb_rows}</tbody>
        </table>
      </section>
      <section class="sd-card">
        <h2>13 Registered MCP Tools</h2>
        <table class="sd-table">
          <thead><tr><th>Tool</th><th>Purpose</th></tr></thead>
          <tbody>{tool_rows}</tbody>
        </table>
      </section>
    </div>
    """
    return _render_shell("S19 MCP & Playbooks", "S19", body)


def _render_s20_ide_workflows(context: BridgeContext) -> str:
    from .ide_linker import IDE_TARGETS

    graphs = context.workflows.list_graphs()
    brain = context.brain.get_status()
    ide_rows = "".join(
        f"<tr><td class='sd-code'>{html.escape(spec.ide_id)}</td>"
        f"<td>{html.escape(spec.display_name)}</td>"
        f"<td class='sd-code'>{html.escape(spec.mcp_config_rel_path)}</td>"
        f"<td>{html.escape(spec.config_format)}</td></tr>"
        for spec in IDE_TARGETS.values()
    )
    wf_rows = (
        "".join(
            f"<tr><td class='sd-code'>{html.escape(str(g['id']))}</td>"
            f"<td>{html.escape(str(g['name']))}</td>"
            f"<td>{len(g['nodes'])} nodes / {len(g['edges'])} edges</td>"
            f"<td><span class='sd-badge'>{html.escape(str(g['status']))}</span></td></tr>"
            for g in graphs
        )
        or "<tr><td colspan='4' class='sd-muted'>No workflow graphs created yet. Use POST /local/v1/workflows.</td></tr>"
    )
    body = f"""
    <h1>S20 · Multi-IDE Auto-Linker &amp; Workflow Graph</h1>
    <p class="sd-muted">Detect &amp; link 7 AI tools safely, toggle Dual-Brain routing (Local Agent vs BYOK LLM), and run approval-gated visual DAGs.</p>
    <div class="sd-grid">
      <section class="sd-card">
        <h2>7 Supported AI IDEs / CLIs</h2>
        <table class="sd-table">
          <thead><tr><th>IDE ID</th><th>Name</th><th>Config</th><th>Format</th></tr></thead>
          <tbody>{ide_rows}</tbody>
        </table>
      </section>
      <section class="sd-card">
        <h2>Dual-Brain &amp; Workflow DAGs</h2>
        <p><span class="sd-badge">Default Brain: {html.escape(str(brain['default_source']))}</span>
           <span class="sd-badge">BYOK Provider: {html.escape(str(brain['default_provider']))}</span></p>
        <table class="sd-table">
          <thead><tr><th>Graph ID</th><th>Name</th><th>Topology</th><th>Status</th></tr></thead>
          <tbody>{wf_rows}</tbody>
        </table>
      </section>
    </div>
    """
    return _render_shell("S20 IDE Linker & Workflows", "S20", body)
