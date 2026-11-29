"""CLI entry point for ``python -m tetherpane_bridge``."""

from __future__ import annotations

import argparse
import sys
import tempfile
from pathlib import Path

from .mcp_server import BridgeContext, MCPServer
from .server import create_server


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="tetherpane_bridge",
        description="TetherPane local voice, chat, media, 13-tool MCP, and workflow bridge.",
    )
    parser.add_argument(
        "--mcp",
        action="store_true",
        help="Run the 13-tool MCP server over newline-delimited JSON-RPC 2.0 stdin/stdout.",
    )
    parser.add_argument("--host", default="127.0.0.1", help="Loopback bind host (default: 127.0.0.1).")
    parser.add_argument("--port", type=int, default=18790, help="HTTP server port (default: 18790).")
    parser.add_argument(
        "--data-dir",
        default="",
        help="Directory for local bridge data store (conversations, voice slots, playbooks, workflows).",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.data_dir:
        data_dir = Path(args.data_dir)
    else:
        data_dir = Path(tempfile.gettempdir()) / "tetherpane_bridge_data"

    ctx = BridgeContext(data_dir=data_dir)
    if args.mcp:
        mcp = MCPServer(ctx)
        mcp.run_stdio()
        return 0

    server = create_server(host=args.host, port=args.port, context=ctx)
    actual_host, actual_port = server.server_address[:2]
    print(f"TetherPane Bridge listening on http://{actual_host}:{actual_port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
