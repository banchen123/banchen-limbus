#!/usr/bin/env python3
"""本地 Range 测试服务器：用于验证 banchen-limbus 的分块下载逻辑。

刻意与 GitHub CDN 的行为对齐：
  - 支持 Range: bytes=start-end，返回 206 与 Content-Range
  - 不带 Range 时返回 200 与完整内容
  - 首次请求返回 302 重定向，用于验证客户端跟随重定向的能力
"""
import os
import socket
import socketserver
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

FILE_PATH = sys.argv[1]
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 8731
REDIRECT_FIRST = "--redirect" in sys.argv
# --throttle=N : 每次写出 N 字节后 sleep，用来模拟慢速链路，
# 方便测试「下载中取消」这类时序相关的行为。
THROTTLE = 0
for _a in sys.argv:
    if _a.startswith("--throttle="):
        THROTTLE = int(_a.split("=", 1)[1])

DATA = open(FILE_PATH, "rb").read()
SIZE = len(DATA)
_state = {"first": True}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass  # 静默

    def _redirect_maybe(self):
        """模拟 GitHub 的 302 跳转行为"""
        if REDIRECT_FIRST and _state["first"]:
            _state["first"] = False
            self.send_response(302)
            self.send_header("Location", f"http://127.0.0.1:{PORT}/real")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return True
        return False

    def do_GET(self):
        if self._redirect_maybe():
            return

        rng = self.headers.get("Range")
        if rng and rng.startswith("bytes="):
            spec = rng[len("bytes="):]
            start_s, _, end_s = spec.partition("-")
            start = int(start_s) if start_s else 0
            end = int(end_s) if end_s else SIZE - 1
            end = min(end, SIZE - 1)
            if start > end:
                self.send_response(416)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return

            chunk = DATA[start:end + 1]
            self.send_response(206)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Range", f"bytes {start}-{end}/{SIZE}")
            self.send_header("Content-Length", str(len(chunk)))
            self.send_header("Accept-Ranges", "bytes")
            self.end_headers()
            if THROTTLE > 0:
                import time
                for i in range(0, len(chunk), THROTTLE):
                    self.wfile.write(chunk[i:i + THROTTLE])
                    self.wfile.flush()
                    time.sleep(0.05)
            else:
                self.wfile.write(chunk)
        else:
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(SIZE))
            self.send_header("Accept-Ranges", "bytes")
            self.end_headers()
            self.wfile.write(DATA)

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Content-Length", str(SIZE))
        self.send_header("Accept-Ranges", "bytes")
        self.end_headers()


class Server(socketserver.ThreadingTCPServer):
    """高并发测试服务器。

    ThreadingHTTPServer 默认的 backlog 与线程管理在 10 路并发下容易
    出现 Connection reset，这里放开队列深度并让线程随主进程退出。
    """

    daemon_threads = True
    allow_reuse_address = True
    request_queue_size = 256

    def handle_error(self, request, client_address):
        # 客户端提前断开是并发测试中的正常现象，不必打印堆栈
        pass


if __name__ == "__main__":
    srv = Server(("127.0.0.1", PORT), Handler)
    print(f"serving {FILE_PATH} ({SIZE} bytes) on http://127.0.0.1:{PORT}/file", flush=True)
    srv.serve_forever()
