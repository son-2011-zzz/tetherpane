"""Dual-Brain router switching between Local AI Agent dispatch and BYOK official REST
adapters (Google Gemini, OpenAI, Anthropic) reading user-supplied API keys from
environment variables or explicit per-instance config only.
"""

from __future__ import annotations

import json
import os
import urllib.error
import urllib.request
from dataclasses import asdict, dataclass
from typing import Any, Callable, Optional

HttpTransport = Callable[[str, dict[str, str], dict[str, Any]], dict[str, Any]]
LocalAgentHandler = Callable[[str, str, list[dict[str, Any]]], str]

PROVIDER_ENDPOINTS: dict[str, str] = {
    "gemini": "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent",
    "openai": "https://api.openai.com/v1/chat/completions",
    "anthropic": "https://api.anthropic.com/v1/messages",
}

PROVIDER_ENV_KEYS: dict[str, str] = {
    "gemini": "GEMINI_API_KEY",
    "openai": "OPENAI_API_KEY",
    "anthropic": "ANTHROPIC_API_KEY",
}

DEFAULT_MODELS: dict[str, str] = {
    "gemini": "gemini-2.5-flash",
    "openai": "gpt-4o-mini",
    "anthropic": "claude-3-5-sonnet-latest",
}


class BrainConfigError(ValueError):
    """Raised when BYOK provider credentials or settings are missing/invalid."""

    def __init__(self, message: str, code: str = "brain_config_error") -> None:
        super().__init__(message)
        self.code = code


@dataclass(frozen=True)
class BrainReply:
    reply_text: str
    brain_source: str
    provider: str
    model: str
    lang: str

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def _default_http_post(url: str, headers: dict[str, str], payload: dict[str, Any]) -> dict[str, Any]:
    body = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=body,
        headers={"Content-Type": "application/json", **headers},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=30.0) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", errors="replace")[:300]
        raise RuntimeError(f"BYOK provider HTTP {exc.code}: {detail}") from exc


class DualBrainRouter:
    """Routes user prompts to either the Local AI Agent session or a BYOK REST LLM."""

    def __init__(
        self,
        *,
        default_source: str = "agent",
        default_provider: str = "gemini",
        api_keys: Optional[dict[str, str]] = None,
        models: Optional[dict[str, str]] = None,
        local_agent_handler: Optional[LocalAgentHandler] = None,
        http_transport: Optional[HttpTransport] = None,
    ) -> None:
        self.default_source = default_source
        self.default_provider = default_provider
        self._api_keys: dict[str, str] = dict(api_keys or {})
        self._models: dict[str, str] = {**DEFAULT_MODELS, **(models or {})}
        self._local_agent_handler = local_agent_handler
        self._http_transport: HttpTransport = http_transport or _default_http_post

    def configure(
        self,
        *,
        default_source: Optional[str] = None,
        default_provider: Optional[str] = None,
        models: Optional[dict[str, str]] = None,
    ) -> dict[str, Any]:
        if default_source is not None:
            norm = default_source.strip().lower()
            if norm not in ("agent", "api_byok"):
                raise BrainConfigError("default_source must be 'agent' or 'api_byok'.")
            self.default_source = norm
        if default_provider is not None:
            prov = default_provider.strip().lower()
            if prov not in PROVIDER_ENDPOINTS:
                raise BrainConfigError(
                    f"Unsupported provider '{default_provider}'. Expected gemini, openai, or anthropic."
                )
            self.default_provider = prov
        if models:
            for k, v in models.items():
                if k in PROVIDER_ENDPOINTS and v:
                    self._models[k] = str(v)
        return self.get_status()

    def get_status(self) -> dict[str, Any]:
        configured_providers = {
            prov: bool(self._resolve_api_key(prov))
            for prov in PROVIDER_ENDPOINTS
        }
        return {
            "default_source": self.default_source,
            "default_provider": self.default_provider,
            "models": dict(self._models),
            "byok_keys_configured": configured_providers,
            "endpoints": dict(PROVIDER_ENDPOINTS),
        }

    def _resolve_api_key(self, provider: str) -> str:
        if provider in self._api_keys and self._api_keys[provider].strip():
            return self._api_keys[provider].strip()
        env_var = PROVIDER_ENV_KEYS[provider]
        return os.environ.get(env_var, "").strip()

    def respond(
        self,
        prompt: str,
        *,
        lang: str = "en",
        brain_source: Optional[str] = None,
        provider: Optional[str] = None,
        model: Optional[str] = None,
        history: Optional[list[dict[str, Any]]] = None,
    ) -> BrainReply:
        source = (brain_source or self.default_source).strip().lower()
        if source not in ("agent", "api_byok"):
            raise BrainConfigError(f"Unsupported brain_source '{source}'.")

        if source == "agent":
            if self._local_agent_handler is not None:
                text = self._local_agent_handler(prompt, lang, list(history or []))
            else:
                text = f"[TetherPane Local Agent] Received ({lang}): {prompt.strip()}"
            return BrainReply(
                reply_text=text,
                brain_source="agent",
                provider="local_agent",
                model="mcp-bridge-session",
                lang=lang,
            )

        # BYOK REST path
        prov = (provider or self.default_provider).strip().lower()
        if prov not in PROVIDER_ENDPOINTS:
            raise BrainConfigError(f"Unsupported BYOK provider '{prov}'.")

        api_key = self._resolve_api_key(prov)
        if not api_key:
            raise BrainConfigError(
                f"Missing API key for BYOK provider '{prov}'. Set {PROVIDER_ENV_KEYS[prov]} or configure key.",
                code="missing_byok_api_key",
            )

        selected_model = (model or self._models[prov]).strip()
        if prov == "gemini":
            reply_text = self._call_gemini(api_key, selected_model, prompt)
        elif prov == "openai":
            reply_text = self._call_openai(api_key, selected_model, prompt, history or [])
        else:
            reply_text = self._call_anthropic(api_key, selected_model, prompt, history or [])

        return BrainReply(
            reply_text=reply_text,
            brain_source="api_byok",
            provider=prov,
            model=selected_model,
            lang=lang,
        )

    def _call_gemini(self, api_key: str, model: str, prompt: str) -> str:
        url = PROVIDER_ENDPOINTS["gemini"].format(model=model)
        headers = {"x-goog-api-key": api_key}
        payload = {"contents": [{"role": "user", "parts": [{"text": prompt}]}]}
        data = self._http_transport(url, headers, payload)
        candidates = data.get("candidates") or []
        if candidates:
            parts = candidates[0].get("content", {}).get("parts", [])
            return "".join(str(p.get("text", "")) for p in parts).strip()
        return ""

    def _call_openai(
        self, api_key: str, model: str, prompt: str, history: list[dict[str, Any]]
    ) -> str:
        url = PROVIDER_ENDPOINTS["openai"]
        headers = {"Authorization": f"Bearer {api_key}"}
        messages = [
            {"role": m.get("role", "user"), "content": str(m.get("content", ""))}
            for m in history[-10:]
            if m.get("role") in ("user", "assistant", "system")
        ]
        messages.append({"role": "user", "content": prompt})
        payload = {"model": model, "messages": messages}
        data = self._http_transport(url, headers, payload)
        choices = data.get("choices") or []
        if choices:
            return str(choices[0].get("message", {}).get("content", "")).strip()
        return ""

    def _call_anthropic(
        self, api_key: str, model: str, prompt: str, history: list[dict[str, Any]]
    ) -> str:
        url = PROVIDER_ENDPOINTS["anthropic"]
        headers = {
            "x-api-key": api_key,
            "anthropic-version": "2023-06-01",
        }
        messages = [
            {"role": m.get("role", "user"), "content": str(m.get("content", ""))}
            for m in history[-10:]
            if m.get("role") in ("user", "assistant")
        ]
        messages.append({"role": "user", "content": prompt})
        payload = {"model": model, "max_tokens": 1024, "messages": messages}
        data = self._http_transport(url, headers, payload)
        blocks = data.get("content") or []
        return "".join(str(b.get("text", "")) for b in blocks if isinstance(b, dict)).strip()
