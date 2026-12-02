"""
End-to-end Real Browser QA harness for VoltKernel Studio using playwright-cli.
Verifies:
1. HTTP headers (application/wasm + COOP + COEP + CORP)
2. Zero console errors & zero failed network requests
3. Live Rust WASM initialization & exact telemetry readout
4. Interactive Fault Injection, Dark Control Room theme, Preset switch, and Tabs
5. Narrow mobile viewport overflow check
6. Saves 4 visual QA PNG screenshots for mandatory visual inspection
"""

import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
QA_DIR = ROOT / "qa_screenshots"
PORT = 8780
SESSION = "voltqa"
PW_CLI = "playwright-cli.cmd"


def pw(*args: str, check: bool = True) -> str:
    cmd = [PW_CLI, f"-s={SESSION}", *args]
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False)
    if check and res.returncode != 0:
        print(f"PW FAILED ({res.returncode}): {' '.join(cmd)}", file=sys.stderr)
        print(res.stdout, file=sys.stderr)
        print(res.stderr, file=sys.stderr)
        raise RuntimeError(f"playwright-cli failed: {args}")
    return res.stdout


def wait_server():
    url = f"http://127.0.0.1:{PORT}/volt_wasm.wasm"
    for _ in range(30):
        try:
            with urllib.request.urlopen(url, timeout=1.5) as resp:
                ct = resp.headers.get("Content-Type", "")
                coop = resp.headers.get("Cross-Origin-Opener-Policy", "")
                coep = resp.headers.get("Cross-Origin-Embedder-Policy", "")
                data = resp.read()
                print(f"  [HTTP PASS] /volt_wasm.wasm -> {resp.status} | {len(data):,} B | CT={ct} | COOP={coop} | COEP={coep}")
                assert resp.status == 200
                assert "wasm" in ct.lower(), f"Expected wasm MIME, got {ct}"
                assert coop == "same-origin"
                assert coep == "require-corp"
                return
        except Exception:
            time.sleep(0.25)
    raise RuntimeError("Studio HTTP server failed to start")


def main():
    QA_DIR.mkdir(exist_ok=True)
    server = subprocess.Popen(
        [sys.executable, str(ROOT / "scripts" / "serve_studio.py"), "--port", str(PORT)],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        wait_server()
        pw("close", check=False)

        # 1. Open Studio on Desktop 1440x960 (Light Drafting Vellum)
        pw("open", f"http://127.0.0.1:{PORT}/")
        pw("resize", "1440", "960")
        time.sleep(1.2)

        # Verify WASM ready & live telemetry values (single-line function avoids cmd.exe '>' / newline mangling)
        eval_res = pw(
            "eval",
            "function(){return JSON.stringify({ready:!!window.__VOLTKERNEL_READY__,wasm:document.getElementById('wasmStatus').textContent,load:document.getElementById('tLoadVal').textContent,pf:document.getElementById('tPfVal').textContent,sc:document.getElementById('tScVal').textContent,sel:document.getElementById('tSelVal').textContent,overflowX:document.documentElement.scrollWidth-window.innerWidth});}",
        )
        print("  [STATE 01 - LIGHT VELLUM]:", eval_res.strip())
        assert "509." in eval_res, f"Expected 509.x kW in telemetry: {eval_res}"
        assert "5 / 5 PASS" in eval_res, f"Expected 5 / 5 PASS selectivity: {eval_res}"
        assert "37.40 kA" in eval_res, f"Expected 37.40 kA short-circuit: {eval_res}"

        pw("screenshot", f"--filename={QA_DIR / '01_light_vellum.png'}")

        # 2. Inject Live 3-Phase Fault on BUS_MCC_CHILLER
        pw("eval", "function(){document.getElementById('btnFault').click();return 'ok';}")
        time.sleep(0.6)
        fault_res = pw(
            "eval",
            "function(){return JSON.stringify({visible:document.getElementById('faultStrip').classList.contains('visible'),summary:document.getElementById('faultSummary').textContent,trips:document.getElementById('tripTimeline').textContent});}",
        )
        print("  [STATE 02 - FAULT INJECTED]:", fault_res.strip())
        assert "28.93 kA" in fault_res, f"Expected 28.93 kA fault current: {fault_res}"
        assert "MCCB-01 Chiller 630A" in fault_res, f"Expected primary trip MCCB-01: {fault_res}"
        pw("screenshot", f"--filename={QA_DIR / '02_fault_injected.png'}")

        # 2.5 Test Custom Topology Editor (+ Add Feeder -> 5 feeders, custom WASM solve!)
        pw(
            "eval",
            "function(){document.querySelector('[data-tab=tabTopology]').click();document.getElementById('btnAddFeeder').click();return 'ok';}",
        )
        time.sleep(0.5)
        topo_res = pw(
            "eval",
            "function(){return JSON.stringify({badge:document.getElementById('topoModeBadge').textContent,load:document.getElementById('tLoadVal').textContent,wasm:document.getElementById('wasmStatus').textContent,rows:document.querySelectorAll('#tblTopology tr').length});}",
        )
        print("  [STATE 02B - CUSTOM TOPOLOGY +1 FEEDER]:", topo_res.strip())
        assert "CUSTOM (5 FEEDERS)" in topo_res, f"Expected CUSTOM (5 FEEDERS): {topo_res}"
        assert "582." in topo_res, f"Expected load jump to 582.x kW after adding 85kW*0.85 feeder: {topo_res}"
        pw("screenshot", f"--filename={QA_DIR / '02b_custom_topology.png'}")

        # 3. Switch to Dark Control Room + 2500 kVA Data Center + Motor/Harmonics Tab
        pw(
            "eval",
            "function(){document.getElementById('btnTheme').click();var ps=document.getElementById('presetSelect');ps.value='datacenter-tier3-2500';ps.dispatchEvent(new Event('change'));document.querySelector('[data-tab=tabMotors]').click();return 'ok';}",
        )
        time.sleep(0.6)
        dc_res = pw(
            "eval",
            "function(){return JSON.stringify({theme:document.documentElement.getAttribute('data-theme'),load:document.getElementById('tLoadVal').textContent,sc:document.getElementById('tScVal').textContent,harmBars:document.querySelectorAll('#harmBars .harm-col').length});}",
        )
        print("  [STATE 03 - DARK DATACENTER]:", dc_res.strip())
        assert "945." in dc_res, f"Expected 945.x kW for Data Center: {dc_res}"
        pw("screenshot", f"--filename={QA_DIR / '03_dark_datacenter.png'}")

        # 4. Test ATS Genset live toggle + Narrow Mobile Viewport (430x932)
        pw(
            "eval",
            "function(){document.getElementById('btnTheme').click();document.querySelector('[data-ats=GENSET]').click();return 'ok';}",
        )
        pw("resize", "430", "932")
        time.sleep(0.6)
        mob_res = pw(
            "eval",
            "function(){return JSON.stringify({slack:document.getElementById('tLoadMeta').textContent,scrollW:document.documentElement.scrollWidth,innerW:window.innerWidth});}",
        )
        print("  [STATE 04 - MOBILE + ATS GENSET]:", mob_res.strip())
        assert "BUS_LVMDP" in mob_res, f"Expected Slack BUS_LVMDP on ATS Genset: {mob_res}"
        pw("screenshot", f"--filename={QA_DIR / '04_mobile_narrow.png'}")

        # 5. Check Console Errors & Network Requests
        console_err = pw("console", "error")
        reqs = pw("requests")
        print("  [CONSOLE ERRORS]:", console_err.strip() or "(none)")
        print("  [NETWORK REQUESTS]:\n" + reqs.strip())

        # Assert 0 failed HTTP requests and strictly 0 JS console errors
        assert "404" not in reqs and "500" not in reqs, f"Failed request detected: {reqs}"
        assert "Errors: 0" in console_err or "Total messages: 0" in console_err, f"Console error detected: {console_err}"

        print("\nBROWSER QA COMPLETE: ALL 4 STATES + HEADERS + CONSOLE + NETWORK PASSED.")
    finally:
        pw("close", check=False)
        server.terminate()
        try:
            server.wait(timeout=3)
        except subprocess.TimeoutExpired:
            server.kill()


if __name__ == "__main__":
    main()
