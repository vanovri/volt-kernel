"""
Compile VoltKernel's Rust-emitted DXF Single-Line Diagram through CADCraft CLI:
- Compiles .dwg, .svg, .pdf, Paper PNG (white), and Dark PNG (#14181F)
- Runs cadcraft-cli roundtrip to verify 0 entity drift
- Prints drawing census JSON for QA verification
"""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path


def resolve_cadcraft_cli() -> Path:
    env_cli = os.environ.get("CADCRAFT_CLI")
    if env_cli:
        return Path(env_cli)
    found = shutil.which("cadcraft-cli")
    if found:
        return Path(found)
    raise FileNotFoundError(
        "cadcraft-cli not found on PATH. Set CADCRAFT_CLI=/path/to/cadcraft-cli"
    )


def run_cmd(args: list[str], cwd: Path | None = None) -> str:
    res = subprocess.run(args, cwd=cwd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        print(f"CMD FAILED ({res.returncode}): {' '.join(args)}", file=sys.stderr)
        print(res.stdout, file=sys.stderr)
        print(res.stderr, file=sys.stderr)
        sys.exit(res.returncode)
    return res.stdout


def compile_cad_pack(dxf_path: Path):
    cadcraft_cli = resolve_cadcraft_cli()
    if not cadcraft_cli.exists():
        raise FileNotFoundError(f"cadcraft-cli not found at {cadcraft_cli}")
    out_dir = dxf_path.parent
    stem = dxf_path.stem

    print(f"=== CADCraft Pipeline: {dxf_path.name} ===")
    info_raw = run_cmd([str(cadcraft_cli), "info", str(dxf_path)])
    print("  Drawing Info:", info_raw.strip()[:300])

    # Export DWG, SVG, PDF, and default Dark PNG via cadcraft-cli convert
    for ext in ("dwg", "svg", "pdf", "png"):
        target = out_dir / f"{stem}.{ext}"
        cmd = [str(cadcraft_cli), "convert"]
        if ext in ("svg", "pdf", "png"):
            cmd.extend(["--view", "extents"])
        cmd.extend([str(dxf_path), str(target)])
        run_cmd(cmd)
        print(f"  Exported: {target.name} ({target.stat().st_size:,} bytes)")

    render_via_mcp(cadcraft_cli, dxf_path, out_dir / f"{stem}_paper.png", "white", "monochrome.ctb")
    render_via_mcp(cadcraft_cli, dxf_path, out_dir / f"{stem}_dark.png", "#14181F", None)

    # Roundtrip zero-drift check
    rt_dir = out_dir / "roundtrip_report"
    run_cmd([str(cadcraft_cli), "roundtrip", "--out", str(rt_dir), str(dxf_path)])
    rt_json = rt_dir / "report.json"
    if rt_json.exists():
        rt_data = json.loads(rt_json.read_text(encoding="utf-8"))
        print("  Roundtrip JSON:", json.dumps(rt_data)[:400])
    rt_md = rt_dir / "report.md"
    if rt_md.exists():
        print("  Roundtrip Report:")
        for line in rt_md.read_text(encoding="utf-8").splitlines()[:15]:
            print("   ", line)


def render_via_mcp(cadcraft_cli: Path, dxf_path: Path, png_out: Path, background: str, plot_style: str | None):
    """Drive cadcraft-cli mcp over stdio to render crisp Paper/Dark PNGs."""
    import base64

    proc = subprocess.Popen(
        [str(cadcraft_cli), "mcp"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    assert proc.stdin and proc.stdout

    def send(msg: dict):
        proc.stdin.write(json.dumps(msg) + "\n")
        proc.stdin.flush()

    def recv(req_id: int) -> dict:
        while True:
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError("EOF from cadcraft-cli mcp")
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            if obj.get("id") == req_id:
                return obj

    send({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "volt-kernel-cad", "version": "0.1.0"},
        },
    })
    recv(1)
    send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    send({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {"name": "open", "arguments": {"path": str(dxf_path)}},
    })
    open_resp = recv(2)
    if "error" in open_resp:
        raise RuntimeError(f"MCP open failed: {open_resp}")

    render_args = {"width": 2400, "height": 1696, "background": background}
    if plot_style:
        render_args["plot_style"] = plot_style
    send({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {"name": "render", "arguments": render_args},
    })
    render_resp = recv(3)
    proc.terminate()
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()

    contents = render_resp.get("result", {}).get("content", [])
    for item in contents:
        if item.get("type") == "image" and item.get("data"):
            raw = base64.b64decode(item["data"])
            png_out.write_bytes(raw)
            print(f"  Rendered MCP PNG: {png_out.name} ({len(raw):,} bytes, bg={background})")
            return
    raise RuntimeError(f"No image returned from CADCraft MCP render: {render_resp}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python compile_cad_pack.py <sld_shop_drawing.dxf>")
        sys.exit(2)
    compile_cad_pack(Path(sys.argv[1]).resolve())
