#!/usr/bin/env python3
"""Lance N instances de FastShare en mode dev."""

import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

APP_DIR = Path(__file__).resolve().parent


def check_port_free(port: int) -> bool:
    import socket
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        try:
            s.bind(("127.0.0.1", port))
            return True
        except OSError:
            return False


def main():
    parser = argparse.ArgumentParser(description="Lance N instances de FastShare")
    parser.add_argument("n", type=int, nargs="?", default=2, help="Nombre d'instances (1-8)")
    parser.add_argument("--vite-base", type=int, default=1420, help="Port Vite de base")
    parser.add_argument("--app-base", type=int, default=8443, help="Port TCP de base")
    parser.add_argument("--data-base", default=str(Path.home() / ".fastshare-instance"), help="Base des dossiers de données")
    args = parser.parse_args()

    if not (1 <= args.n <= 8):
        print("❌ Nombre d'instances : 1-8")
        sys.exit(1)

    print("═" * 60)
    print(f" Lancement de {args.n} instance(s)")
    print("═" * 60)

    for i in range(args.n):
        port = args.vite_base + i
        if not check_port_free(port):
            print(f"⚠️  Port {port} déjà utilisé")
            print(f"   Tue-le : lsof -ti :{port} | xargs kill -9")
            sys.exit(1)

    procs = []
    for i in range(args.n):
        vite_port = args.vite_base + i
        app_port = args.app_base + i
        data_dir = f"{args.data_base}-{i}"
        transferts = f"{Path.home() / 'Téléchargements' / f'FastShare-{i}'}"
        nas_root = f"{args.data_base}-{i}-nas"

        for d in [data_dir, transferts, nas_root]:
            Path(d).mkdir(parents=True, exist_ok=True)

        tauri_conf = f"/tmp/tauri-{vite_port}.conf.json"
        Path(tauri_conf).write_text(
            (APP_DIR / "src-tauri/tauri.conf.json").read_text()
            .replace("http://localhost:1420", f"http://localhost:{vite_port}")
        )

        env = os.environ.copy()
        env.update({
            "VITE_PORT": str(vite_port),
            "FASTSHARE_DATA_DIR": data_dir,
            "FASTSHARE_PORT": str(app_port),
            "FASTSHARE_TRANSFERTS_DIR": transferts,
            "FASTSHARE_NAS_ROOT": nas_root,
        })

        log_file = open(f"/tmp/fastshare-instance-{i}.log", "w")
        proc = subprocess.Popen(
            ["npx", "tauri", "dev", "--config", tauri_conf],
            cwd=str(APP_DIR),
            env=env,
            stdout=log_file,
            stderr=subprocess.STDOUT,
        )
        procs.append(proc)

        print(f"\n▶ Instance {i}")
        print(f"   Vite port : {vite_port}")
        print(f"   App port  : {app_port}")
        print(f"   Data dir  : {data_dir}")
        print(f"   PID       : {proc.pid}")
        print(f"   Logs      : /tmp/fastshare-instance-{i}.log")

        time.sleep(3)

    print("\n" + "═" * 60)
    print(f" ✅ {args.n} instance(s) lancée(s)")
    print("═" * 60)
    print("\n  Ctrl+C pour arrêter")

    try:
        for proc in procs:
            proc.wait()
    except KeyboardInterrupt:
        print("\n⚠️  Arrêt...")
        for proc in procs:
            proc.terminate()
        time.sleep(1)
        for proc in procs:
            if proc.poll() is None:
                proc.kill()


if __name__ == "__main__":
    main()
