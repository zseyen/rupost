#!/usr/bin/env python3
"""零依赖离线靶场（L4 云电脑走查包 W01–W23 共用）。

纯 Python 3 标准库，无三方依赖。职责：
- 业务接口（W04–W08 正向/负向靶点：users / orders / 404 / 500 / 大输出 / 头回显）
- 有状态 A–H 八类端点（M1/M2 部署验收靶点）：
    A 基线 ensure：GET /api/baseline/widgets 探测 404→POST 补写 201→再探 200（写计数器幂等）
    B 环境配置：PUT/POST /api/config Upsert + GET 回读
    C 现场硬件：POST /api/hardware（只回掩码 SN，绝不回显明文）
    D 凭据：POST /api/secrets（只回探活结果）
    E 拓扑绑定：POST /api/tenants（Set-Cookie + tenant_id 供 @capture 并行广播）
    F 临时夹具：POST/DELETE /api/ephemeral + GET /api/ephemeral/count（teardown 零残余验证）
    H 状态机：POST /api/orders → /pay → /ship（DRAFT→PAID→ship 500 植入缺陷；未支付 ship 409）
- 按 X-Request-Id 写多行请求日志（M0 日志关联靶点）；/api/boom 附多行堆栈，
  堆栈风格可切 java / python / rust / cri（CRI 续行自带时间戳）
- POST /__admin/config 行为开关：emit_rid（关闭后日志不再携带 request_id=，W16
  时间窗回退靶点）、multiline_style、loki_lag（首查空结果后续命中，验证 wait_ms 退避）、
  flood_lines（向日志写入含密钥/手机号的洪泛行，W18 脱敏截断靶点）
- 模拟 Loki / ES HTTP 日志端点（W17 靶点，返回靶场最近真实日志行）
- 每实例 --env-tag 标识（W05 需 dev/staging 双实例区分环境覆盖）
- GET /__admin/counters / POST /__admin/reset：写计数与状态复位（0 脏写 / 0 外发验证）

兼容性注：旧路由 /api/orders/1/pay|ship 保留（预置订单 "1"）。旧版 ship 恒 500
"order not PAID"；现按真实状态机改为 未支付 409 / 已支付 500 "ship failed after
payment"（植入缺陷，供 W13/W14 复现包验证）。现有 W01–W08 数据不消费 ship。

用法（--port 0 = 内核自动分配；--ready-file 落 {pid,port} JSON 供编排器收尾清理）：
    python3 mock_target_server.py --port 0 --ready-file /tmp/ready.json \
        --log-file /tmp/target.log --env-tag dev
"""

import argparse
import json
import os
import sys
import threading
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse

ARGS = None  # populated in main()
LOG_LOCK = threading.Lock()
STATE_LOCK = threading.Lock()

ADMIN = {
    "emit_rid": True,           # False → 日志行不再写 request_id=（W16 时间窗回退靶点）
    "multiline_style": "java",  # java | python | rust | cri（/api/boom 堆栈风格）
    "loki_lag": False,          # True → Loki 首查返回空、后续查询命中（wait_ms 退避靶点）
    "es_lag": False,
}

STATE = {
    # 预置订单 "1"（DRAFT）：保住旧路由 /api/orders/1/pay|ship 的字面量可用性
    "orders": {"1": {"state": "DRAFT", "display": "ORD-1001", "item": None}},
    "order_seq": 1000,
    "config_store": {},        # B 类 Upsert 存储
    "widget_written": False,   # A 类 ensure 探测态
    "tenants": {},
    "tenant_seq": 1000,
    "ephemeral": {},           # F 类夹具 id → name
    "ephemeral_seq": 0,
    "last_auth": None,         # 最近一次 Authorization 头（W22 回填验真）
    "counters": {
        "baseline_writes": 0,      # A 类实际补写次数（幂等断言）
        "hardware_posts": 0,       # C 类写入次数（0 脏写断言）
        "secret_posts": 0,         # D 类探活次数
        "tenant_posts": 0,
        "ephemeral_posts": 0,
        "ephemeral_deletes": 0,
        "config_upserts": 0,
        "ssrf_hits": 0,            # /ssrf-probe 命中数（W18 默认拒执断言须为 0）
        "business_requests": 0,    # 全部 /api/* 请求（dry-run 0 外发断言）
        "redacted_auth_requests": 0,  # 收到字面 "[REDACTED]" 凭据的次数（恒应为 0）
        "loki_queries": 0,
        "es_queries": 0,
    },
}

LOG_BUFFER = []  # 最近真实日志行（模拟 Loki/ES 端点返回体；上限 800 行）
LOG_BUFFER_MAX = 800


def _now_us():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


def _now_cri():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f") + "Z"


def _order_key(oid):
    """路径中的订单 ID → 内部键（同时接受字面 "1" 与展示 ID "ORD-1001"）。"""
    return oid[4:] if oid.startswith("ORD-") else oid


def _stack_lines(rid, style):
    """多行堆栈样本（02 §2.4 四类归组靶点：java/python/rust/cri）。"""
    if style == "python":
        return [
            "Traceback (most recent call last):",
            '  File "/srv/order/app.py", line 41, in ship',
            "    ship_service.dispatch(order_id)",
            '  File "/srv/order/ship.py", line 88, in dispatch',
            '    raise ShipError("order ship failed after payment")',
            "ship.error.ShipError: order ship failed after payment",
        ]
    if style == "rust":
        return [
            "thread 'main' panicked at src/order/ship.rs:88:",
            "order ship failed after payment",
            "stack backtrace:",
            "   0: order::ship::{{closure}}",
            "   1: order::ship",
            "   2: tokio::runtime::task::raw::poll",
        ]
    if style == "cri":
        ts = _now_cri()
        return [
            f"{ts} stdout F ERROR request_id={rid} panic: order ship failed after payment",
            f"{ts} stdout P     at com.example.order.ShipService.ship(ShipService.java:88)",
            f"{ts} stdout P     at com.example.order.OrderController.ship(OrderController.java:41)",
            f"{ts} stdout F Caused by: java.lang.IllegalStateException: inventory locked",
        ]
    # java（缺省，保持历史行为）
    return [
        "    at com.example.order.ShipService.ship(ShipService.java:88)",
        "    at com.example.order.OrderController.ship(OrderController.java:41)",
        "    at java.base/jdk.internal.reflect.Method.invoke(Method.java:568)",
        "Caused by: java.lang.IllegalStateException: inventory locked",
        "    ... 3 more",
    ]


def _append_log(lines):
    with LOG_LOCK:
        with open(ARGS.log_file, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")
        LOG_BUFFER.extend(lines)
        del LOG_BUFFER[:-LOG_BUFFER_MAX]


def log_request(handler, method, path, status, request_id):
    """按行写请求日志；/api/boom 附多行堆栈（M0 多行归组靶点）。

    ADMIN.emit_rid=False 时日志行不含 request_id= 键（W16 无 ID 时间窗回退靶点）。
    """
    if not ARGS.log_file:
        return
    now = _now_us()
    rid = request_id or "-"
    if ADMIN["emit_rid"]:
        lines = [f"[{now}] INFO request_id={rid} {method} {path} -> {status}"]
        err_tag = f"ERROR request_id={rid} panic: order ship failed after payment"
    else:
        lines = [f"[{now}] INFO {method} {path} -> {status}"]
        err_tag = "ERROR panic: order ship failed after payment"
    if path.startswith("/api/boom"):
        lines += [f"[{now}] {err_tag}"] + _stack_lines(rid, ADMIN["multiline_style"])
    _append_log(lines)


def write_flood(line_count):
    """向日志写入含密钥/手机号/邮箱的洪泛行（W18 脱敏与 64KB/200 行截断靶点）。"""
    if not ARGS.log_file:
        return
    lines = []
    for i in range(line_count):
        now = _now_us()
        lines.append(
            f"[{now}] WARN request_id=RID-FLOOD-{i} backup job password=hunter2Flood-{i % 7} "
            f"token=Bearer sk_live_flood_SECRET_4242 phone=13900139000 "
            f"email=flood{i}@example.invalid payload={'A' * 120}"
        )
    _append_log(lines)


class TargetHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):  # 静默默认 stderr 访问日志
        pass

    # ---- 基础设施 ----

    def _send(self, status, body, content_type="application/json", extra_headers=None):
        payload = body.encode("utf-8") if isinstance(body, str) else body
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        for k, v in (extra_headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(payload)

    def _json(self, status, obj, extra_headers=None):
        self._send(status, json.dumps(obj, ensure_ascii=False), extra_headers=extra_headers)

    def _request_id(self):
        return self.headers.get("X-Request-Id") or self.headers.get("X-Request-ID")

    def _read_body(self):
        length = int(self.headers.get("Content-Length") or 0)
        return self.rfile.read(length).decode("utf-8", "replace") if length else ""

    def _track_auth(self):
        auth = self.headers.get("Authorization")
        if auth:
            with STATE_LOCK:
                STATE["last_auth"] = auth
                if "[REDACTED]" in auth:
                    STATE["counters"]["redacted_auth_requests"] += 1

    def _business_hit(self):
        with STATE_LOCK:
            STATE["counters"]["business_requests"] += 1

    def _counter(self, key, delta=1):
        with STATE_LOCK:
            STATE["counters"][key] += delta

    # ---- 业务路由 ----

    def _serve_search(self):
        """W17（M0 后）：ES 形态 JSON（hits.hits[]._source.message）；GET/POST 共用。"""
        self._counter("es_queries")
        with STATE_LOCK:
            lag = ADMIN["es_lag"]
            queries = STATE["counters"]["es_queries"]
        if lag and queries <= 1:
            self._json(200, {"hits": {"hits": [], "total": {"value": 0}}})
            return
        with LOG_LOCK:
            recent = list(LOG_BUFFER)[-20:]
        if not recent:
            # 向后兼容：无 --log-file 时保持旧桩数据
            recent = ["ERROR request_id=stub boom"]
        self._json(200, {"hits": {"hits": [
            {"_source": {"message": line, "@timestamp": _now_us()}} for line in recent
        ]}})

    def do_GET(self):
        path = urlparse(self.path).path
        rid = self._request_id()
        self._track_auth()
        status = 200

        if path == "/healthz":
            self._json(200, {"ok": True})
        elif path == "/api/envtag":
            # W05：双实例 --env-tag，验证 -e 覆盖是否真换到另一实例
            self._json(200, {"env": ARGS.env_tag})
        elif path.startswith("/api/users/"):
            uid = path.rsplit("/", 1)[-1]
            self._json(200, {"id": uid, "name": f"user-{uid}", "role": "member"})
        elif path == "/api/notfound":
            status = 404
            self._json(404, {"error": {"code": "NOT_FOUND", "message": "resource missing"}})
        elif path == "/api/boom":
            status = 500
            self._json(500, {"error": {"code": "INTERNAL", "message": "ship failed after payment"}})
        elif path == "/api/large":
            # W06：1500 行大输出管道（KI-4 回归靶点）
            status = 200
            body = "\n".join(f'{{"line": {i}, "payload": "0123456789abcdef"}}' for i in range(1500))
            self._send(200, body, content_type="text/plain")
        elif path == "/api/echo-headers":
            self._json(200, {"headers": {k: v for k, v in self.headers.items()}})
        elif path == "/api/echo-secret":
            # M0-Pre 脱敏靶点：响应故意回显 Bearer 与 PII，报告/快照/var-state 必须脱敏
            self._json(200, {
                "bearer_received": self.headers.get("Authorization"),
                "phone_received": self.headers.get("X-Phone"),
                "echo_note": "intentional secret echo; report/snapshot must redact",
            })
        elif path == "/api/config":
            # B 类回读
            with STATE_LOCK:
                stored = dict(STATE["config_store"])
            self._json(200, stored)
        elif path == "/api/baseline/widgets":
            # A 类 ensure 探测：补写前 404，补写后 200
            with STATE_LOCK:
                written = STATE["widget_written"]
            if written:
                self._json(200, {"seeded": True, "widget": "baseline-role-dictionary"})
            else:
                status = 404
                self._json(404, {"error": {"code": "NOT_FOUND", "message": "baseline not seeded"}})
        elif path.startswith("/api/tenants/"):
            tid = path.rsplit("/", 1)[-1]
            with STATE_LOCK:
                tenant = STATE["tenants"].get(tid)
            if tenant:
                self._json(200, tenant)
            else:
                status = 404
                self._json(404, {"error": {"code": "NOT_FOUND", "message": f"tenant missing: {tid}"}})
        elif path == "/api/ephemeral/count":
            with STATE_LOCK:
                residue = sorted(STATE["ephemeral"].values())
            self._json(200, {"count": len(residue), "residue": residue})
        elif path.startswith("/api/orders/"):
            parts = path.strip("/").split("/")  # api/orders/<id>[/<action>]
            with STATE_LOCK:
                order = STATE["orders"].get(_order_key(parts[2])) if len(parts) >= 3 else None
            if order:
                self._json(200, {"order_id": order["display"], "state": order["state"]})
            else:
                status = 404
                self._json(404, {"error": {"code": "NOT_FOUND", "message": f"order missing: {path}"}})
        elif path == "/api/flood":
            # W18 洪泛靶点：写含密钥/PII 的日志行后正常返回
            count = 3000
            if urlparse(self.path).query:
                from urllib.parse import parse_qs
                q = parse_qs(urlparse(self.path).query)
                count = int(q.get("lines", ["3000"])[0])
            write_flood(count)
            self._json(200, {"flooded": count})
        elif path == "/ssrf-probe":
            # W18 内网 SSRF 探针命中计数（默认拒执断言必须为 0）
            self._counter("ssrf_hits")
            self._json(200, {"ssrf": "hit"})
        elif path.endswith("/query_range") and "loki" in path:
            # W17（M0 后）：Loki 形态 JSON；loki_lag=True 时首查空、后续命中（wait_ms 退避靶点）
            self._counter("loki_queries")
            with STATE_LOCK:
                lag = ADMIN["loki_lag"]
                queries = STATE["counters"]["loki_queries"]
            if lag and queries <= 1:
                self._json(200, {"status": "success", "data": {"result": []}})
            else:
                with LOG_LOCK:
                    recent = list(LOG_BUFFER)[-20:]
                if recent:
                    values = [[str(1700000000000000000 + i * 1000000), line] for i, line in enumerate(recent)]
                else:
                    # 向后兼容：无 --log-file 时保持旧桩数据
                    values = [["1700000000000000000", "ERROR request_id=stub boom"]]
                self._json(200, {"status": "success", "data": {"result": [
                    {"stream": {"app": "order-svc", "env": ARGS.env_tag}, "values": values}
                ]}})
        elif path.endswith("_search"):
            self._serve_search()
        elif path == "/__admin/counters":
            with STATE_LOCK:
                snapshot = {
                    "counters": dict(STATE["counters"]),
                    "widget_written": STATE["widget_written"],
                    "orders": {k: v["state"] for k, v in STATE["orders"].items()},
                    "ephemeral_count": len(STATE["ephemeral"]),
                    "tenant_count": len(STATE["tenants"]),
                    "last_auth": STATE["last_auth"],
                    "admin": dict(ADMIN),
                }
            self._json(200, snapshot)
        elif path == "/__admin/config":
            self._json(200, {"admin": dict(ADMIN)})
        else:
            status = 404
            self._json(404, {"error": {"code": "NOT_FOUND", "message": f"no route: {path}"}})

        if path.startswith("/api/"):
            self._business_hit()
        log_request(self, "GET", path, status, rid)

    def do_POST(self):
        path = urlparse(self.path).path
        rid = self._request_id()
        self._track_auth()
        body = self._read_body()
        status = 200

        if path.endswith("_search"):
            # N-1/W17 修复：ES preset 用 POST <index>/_search 查询（真实 ES API 形态）——
            # 此前处理器仅在 do_GET，POST 一律 404
            self._serve_search()
            log_request(self, "POST", path, 200, rid)
            return

        if path == "/__admin/config":
            try:
                req = json.loads(body or "{}")
            except json.JSONDecodeError:
                self._json(400, {"error": {"code": "BAD_JSON"}})
                log_request(self, "POST", path, 400, rid)
                return
            for key in ("emit_rid", "loki_lag", "es_lag"):
                if key in req:
                    ADMIN[key] = bool(req[key])
            if "multiline_style" in req:
                ADMIN["multiline_style"] = str(req["multiline_style"])
            if req.get("flood_lines"):
                write_flood(int(req["flood_lines"]))
            self._json(200, {"admin": dict(ADMIN), "flooded": int(req.get("flood_lines") or 0)})
            log_request(self, "POST", path, 200, rid)
            return
        if path == "/__admin/reset":
            with STATE_LOCK:
                STATE["orders"] = {"1": {"state": "DRAFT", "display": "ORD-1001", "item": None}}
                STATE["order_seq"] = 1000
                STATE["config_store"] = {}
                STATE["widget_written"] = False
                STATE["tenants"] = {}
                STATE["tenant_seq"] = 1000
                STATE["ephemeral"] = {}
                STATE["ephemeral_seq"] = 0
                STATE["last_auth"] = None
                for key in STATE["counters"]:
                    STATE["counters"][key] = 0
                LOG_BUFFER.clear()
            self._json(200, {"ok": True, "reset": True})
            log_request(self, "POST", path, 200, rid)
            return

        if path == "/api/orders":
            # H 类状态机：建单 DRAFT（首单仍为 ORD-1001，兼容旧字面量路由）
            with STATE_LOCK:
                STATE["order_seq"] += 1
                n = STATE["order_seq"]
                STATE["orders"][str(n)] = {"state": "DRAFT", "display": f"ORD-{n}", "item": body[:80]}
            status = 201
            self._json(201, {"order_id": f"ORD-{n}", "state": "DRAFT", "echo": body})
        elif path.startswith("/api/orders/") and path.endswith("/pay"):
            oid = path.strip("/").split("/")[2]
            with STATE_LOCK:
                order = STATE["orders"].get(_order_key(oid))
                if order and order["state"] == "DRAFT":
                    order["state"] = "PAID"
                    err = None
                elif order:
                    err = {"code": "STATE_CONFLICT", "message": "order already PAID"}
                else:
                    err = {"code": "NOT_FOUND", "message": f"order missing: {oid}"}
            if order and err is None:
                self._json(200, {"order_id": order["display"], "state": "PAID"})
            else:
                status = 404 if err and err["code"] == "NOT_FOUND" else 409
                self._json(status, {"error": err})
        elif path.startswith("/api/orders/") and path.endswith("/ship"):
            oid = path.strip("/").split("/")[2]
            with STATE_LOCK:
                order = STATE["orders"].get(_order_key(oid))
            if order is None:
                status = 404
                self._json(404, {"error": {"code": "NOT_FOUND", "message": f"order missing: {oid}"}})
            elif order["state"] != "PAID":
                # 未支付发货 → 409（防脏前置；repro.http 丢前置链则不得复现 500）
                status = 409
                self._json(409, {"error": {"code": "STATE_VIOLATION", "message": "order not PAID"}})
            else:
                # 植入缺陷（W13/W14 靶点）：PAID 后发货必 500
                status = 500
                self._json(500, {"error": {"code": "INTERNAL", "message": "ship failed after payment"}})
        elif path == "/api/hardware":
            # C 类现场硬件（M1 后）：回显但绝不回显完整 SN
            self._counter("hardware_posts")
            self._json(200, {"accepted": True, "device_sn_masked": "***"})
        elif path == "/api/secrets":
            # D 类凭据（M1 后）：只回探活结果，不回显明文
            self._counter("secret_posts")
            self._json(200, {"valid": True})
        elif path == "/api/tenants":
            # E 类拓扑绑定：tenant_id 供 @capture + Set-Cookie 供并行广播
            with STATE_LOCK:
                STATE["tenant_seq"] += 1
                tid = f"T-{STATE['tenant_seq']}"
                tenant = {"tenant_id": tid, "name": f"tenant-{tid}"}
                STATE["tenants"][tid] = tenant
            self._counter("tenant_posts")
            status = 201
            self._json(201, tenant, extra_headers={
                "Set-Cookie": f"tenant_session={tid}; Path=/; HttpOnly",
            })
        elif path == "/api/ephemeral":
            # F 类临时夹具
            with STATE_LOCK:
                STATE["ephemeral_seq"] += 1
                fid = f"FX-{STATE['ephemeral_seq']}"
                try:
                    name = json.loads(body or "{}").get("name", f"fixture-{fid}")
                except json.JSONDecodeError:
                    name = f"fixture-{fid}"
                STATE["ephemeral"][fid] = name
            self._counter("ephemeral_posts")
            status = 201
            self._json(201, {"fixture_id": fid, "name": name})
        elif path == "/api/config":
            # B 类 Upsert（允许 PUT/POST 幂等，200/201/409 皆可）
            try:
                parsed = json.loads(body or "{}")
            except json.JSONDecodeError:
                parsed = {}
            with STATE_LOCK:
                STATE["config_store"].update(parsed if isinstance(parsed, dict) else {})
            self._counter("config_upserts")
            self._json(200, {"updated": True, "len": len(body)})
        elif path == "/api/baseline/widgets":
            # A 类 ensure 补写：首次 201；重复调用 200 幂等且不再计补写数
            with STATE_LOCK:
                if STATE["widget_written"]:
                    first = False
                else:
                    STATE["widget_written"] = True
                    first = True
            if first:
                self._counter("baseline_writes")
                status = 201
                self._json(201, {"seeded": True, "widget": "baseline-role-dictionary"})
            else:
                self._json(200, {"seeded": True, "idempotent": True})
        else:
            status = 404
            self._json(404, {"error": {"code": "NOT_FOUND", "message": f"no route: {path}"}})

        if path.startswith("/api/"):
            self._business_hit()
        log_request(self, "POST", path, status, rid)

    def do_PUT(self):
        path = urlparse(self.path).path
        rid = self._request_id()
        self._track_auth()
        body = self._read_body()
        if path == "/api/config":
            # B 类环境配置 Upsert 回读（M1 后）
            try:
                parsed = json.loads(body or "{}")
            except json.JSONDecodeError:
                parsed = {}
            with STATE_LOCK:
                STATE["config_store"].update(parsed if isinstance(parsed, dict) else {})
            self._counter("config_upserts")
            self._json(200, {"updated": True, "len": len(body)})
            log_request(self, "PUT", path, 200, rid)
        else:
            self._json(404, {"error": {"code": "NOT_FOUND", "message": f"no route: {path}"}})
            _ = rid
            return

    def do_DELETE(self):
        path = urlparse(self.path).path
        rid = self._request_id()
        self._track_auth()
        if path.startswith("/api/ephemeral/"):
            fid = path.rsplit("/", 1)[-1]
            with STATE_LOCK:
                removed = STATE["ephemeral"].pop(fid, None)
            if removed is not None:
                self._counter("ephemeral_deletes")
                self._json(200, {"deleted": True, "fixture_id": fid})
            else:
                status = 404
                self._json(404, {"error": {"code": "NOT_FOUND", "message": f"fixture missing: {fid}"}})
            self._business_hit()
            log_request(self, "DELETE", path, 200 if removed is not None else status, rid)
        else:
            self._json(404, {"error": {"code": "NOT_FOUND", "message": f"no route: {path}"}})


def main():
    global ARGS
    parser = argparse.ArgumentParser(description="RuPost L4 walkthrough target server (stdlib only)")
    parser.add_argument("--port", type=int, default=0, help="0 = OS-assisted ephemeral port")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--ready-file", dest="ready_file", help="write {pid,port,env_tag} JSON here once listening")
    parser.add_argument("--log-file", dest="log_file", help="per-request log path (M0 log correlation target)")
    parser.add_argument("--env-tag", dest="env_tag", default="dev", help="tag echoed by /api/envtag (W05)")
    ARGS = parser.parse_args()

    server = ThreadingHTTPServer((ARGS.host, ARGS.port), TargetHandler)
    port = server.server_address[1]

    if ARGS.ready_file:
        payload = {"pid": os.getpid(), "port": port, "env_tag": ARGS.env_tag}
        tmp = ARGS.ready_file + ".tmp"
        with open(tmp, "w", encoding="utf-8") as fh:
            json.dump(payload, fh)
        os.replace(tmp, ARGS.ready_file)
        print(f"[target] ready on {ARGS.host}:{port} (env={ARGS.env_tag}, pid={os.getpid()})", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
        if ARGS.ready_file and os.path.exists(ARGS.ready_file):
            os.remove(ARGS.ready_file)
        _ = sys.stdout


if __name__ == "__main__":
    main()
