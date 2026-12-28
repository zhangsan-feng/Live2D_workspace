"""Forward OpenPose JSON frames to the running Desktop's authenticated local bridge."""

import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time


def send_frame(frame):
    token = os.environ.get("LIVE2D_MCP_TOKEN", "")
    if len(token) < 16:
        raise RuntimeError("Set the same LIVE2D_MCP_TOKEN as the running Desktop")
    port = int(os.environ.get("LIVE2D_MCP_PORT", "32127"))
    payload = {"token": token, "name": "pose_submit", "arguments": {"openpose": frame}}
    with socket.create_connection(("127.0.0.1", port), timeout=2) as conn:
        conn.sendall((json.dumps(payload, separators=(",", ":")) + chr(10)).encode())
        with conn.makefile("rb") as reader:
            response = json.loads(reader.readline(1024 * 1024))
    if "error" in response:
        raise RuntimeError(response["error"])


def stream(directory, process=None, owned=False):
    latest = None
    last_error = None
    while process is None or process.poll() is None:
        files = sorted(directory.glob("*_keypoints.json"), key=lambda p: p.stat().st_mtime_ns)
        if files:
            path = files[-1]
            signature = (path, path.stat().st_mtime_ns, path.stat().st_size)
            if signature != latest:
                try:
                    frame = json.loads(path.read_text(encoding="utf-8"))
                    send_frame(frame)
                    latest = signature
                    last_error = None
                except (OSError, ValueError, RuntimeError) as exc:
                    if str(exc) != last_error:
                        print(f"Waiting for valid frame / Desktop: {exc}", flush=True)
                        last_error = str(exc)
            if owned:
                for old in files[:-1]:
                    old.unlink(missing_ok=True)
        time.sleep(0.033)
    if process is not None and process.returncode:
        raise RuntimeError(f"OpenPose exited with code {process.returncode}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--directory", type=Path, help="Existing OpenPose JSON output directory")
    group.add_argument("--openpose-exe", type=Path, help="Installed OpenPoseDemo executable")
    parser.add_argument("--model-folder", type=Path)
    parser.add_argument("--camera", type=int, default=0)
    args = parser.parse_args()
    if args.directory:
        stream(args.directory.resolve(strict=True))
        return
    exe = args.openpose_exe.resolve(strict=True)
    if not args.model_folder:
        parser.error("--model-folder is required when launching OpenPose")
    models = args.model_folder.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="live2d-openpose-") as output:
        process = subprocess.Popen([
            str(exe), "--model_folder", str(models), "--camera", str(args.camera),
            "--model_pose", "BODY_25", "--face", "--display", "0",
            "--render_pose", "0", "--write_json", output,
        ], cwd=exe.parent)
        try:
            stream(Path(output), process, owned=True)
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
