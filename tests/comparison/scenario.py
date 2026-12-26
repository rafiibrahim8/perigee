"""One administrator's session, touching every part of the API."""

from datetime import UTC, datetime

from servers import PASSWORD, USERNAME

DEVICE_KEY = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg="
OTHER_DEVICE_KEY = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="

PROTECTED = [
    ("GET", "/api/client"),
    ("POST", "/api/client"),
    ("POST", "/api/client/bulk"),
    ("GET", "/api/client/1"),
    ("POST", "/api/client/1"),
    ("DELETE", "/api/client/1"),
    ("GET", "/api/client/1/configuration"),
    ("GET", "/api/client/1/qrcode.svg"),
    ("POST", "/api/client/1/enable"),
    ("POST", "/api/client/1/disable"),
    ("POST", "/api/client/1/generateOneTimeLink"),
    ("POST", "/api/client/1/rotateKeyPair"),
    ("POST", "/api/client/1/preSharedKey"),
    ("DELETE", "/api/client/1/preSharedKey"),
    ("PUT", "/api/client/1/keyMode"),
    ("PUT", "/api/client/1/publicKey"),
    ("GET", "/api/admin/general"),
    ("POST", "/api/admin/general"),
    ("GET", "/api/admin/hooks"),
    ("POST", "/api/admin/hooks"),
    ("GET", "/api/admin/interface"),
    ("POST", "/api/admin/interface"),
    ("POST", "/api/admin/interface/cidr"),
    ("POST", "/api/admin/interface/restart"),
    ("GET", "/api/admin/ip-info"),
    ("GET", "/api/admin/userconfig"),
    ("POST", "/api/admin/userconfig"),
    ("POST", "/api/me"),
    ("POST", "/api/me/password"),
    ("POST", "/api/me/totp"),
    ("POST", "/api/auth/unlink"),
]


class Recorder:
    """Keeps every answer under a name, so two servers can be compared."""

    def __init__(self, server):
        self.server = server
        self.answers = {}

    def ask(self, name, method, path, body=None, headers=None):
        assert name not in self.answers, f"{name} is asked twice"
        answer = self.server.request(method, path, body, headers)
        self.answers[name] = answer | {"time": datetime.now(UTC)}
        return answer

    def observe(self, name, *command):
        self.answers[name] = self.server.run(*command) | {"time": datetime.now(UTC)}


def play(server, parse):
    recorder = Recorder(server)
    ask = recorder.ask
    visitor(ask)
    login(ask)
    clients(ask, parse)
    settings(ask, parse)
    account(ask)
    tunnel(recorder)
    logout(ask)
    return recorder.answers


def visitor(ask):
    ask("information", "GET", "/api/information")
    ask("login methods", "GET", "/api/auth/methods")
    ask("setup status", "GET", "/api/setup/status")
    ask("session without login", "GET", "/api/session")
    ask("unknown one-time link", "GET", "/cnf/unknown")
    ask("metrics while off", "GET", "/metrics/json")
    for method, path in PROTECTED:
        ask(f"without login: {method} {path}", method, path, {} if method != "GET" else None)
    ask("setup after setup", "POST", "/api/setup/2", {
        "username": "intruder", "password": PASSWORD, "confirmPassword": PASSWORD,
    })


def login(ask):
    attempt = {"username": USERNAME, "password": PASSWORD, "remember": False}
    ask("login without fields", "POST", "/api/auth/password", {})
    ask("login with short password", "POST", "/api/auth/password", attempt | {"password": "short"})
    ask("login with wrong password", "POST", "/api/auth/password", attempt | {"password": "x" * 20})
    ask("login as nobody", "POST", "/api/auth/password", attempt | {"username": "nobody"})
    ask("login", "POST", "/api/auth/password", attempt)
    ask("session", "GET", "/api/session")


def clients(ask, parse):
    ask("no clients", "GET", "/api/client")
    ask("create", "POST", "/api/client", {"name": "Laptop", "expiresAt": None})
    ask("create expiring", "POST", "/api/client", {"name": "Télé 📺", "expiresAt": "2099-01-31"})
    ask("create with device key", "POST", "/api/client", {
        "name": "Phone", "expiresAt": None, "publicKey": DEVICE_KEY,
    })
    ask("create duplicate key", "POST", "/api/client", {
        "name": "Copy", "expiresAt": None, "publicKey": DEVICE_KEY,
    })
    for name in ["", "line\nbreak", "__proto__", 5]:
        ask(f"create named {name!r}", "POST", "/api/client", {"name": name, "expiresAt": None})
    ask("create with bad date", "POST", "/api/client", {"name": "a", "expiresAt": "tomorrow"})

    for query in [
        "", "?filter=lap", "?filter=%25", "?sortBy=ipv4Address&sort=desc", "?sortBy=expiresAt",
        "?status=offline", "?status=online", "?expiry=permanent", "?page=9&pageSize=2",
        "?pageSize=0", "?sort=sideways",
    ]:
        ask(f"list {query}", "GET", f"/api/client{query}")

    client = parse(ask("read", "GET", "/api/client/1"))
    ask("read missing", "GET", "/api/client/999")
    ask("read nonsense", "GET", "/api/client/abc")
    ask("configuration", "GET", "/api/client/1/configuration")
    ask("configuration template", "GET", "/api/client/3/configuration")
    ask("configuration name", "GET", "/api/client/2/configuration")
    ask("qr code without key", "GET", "/api/client/3/qrcode.svg")

    update = {key: value for key, value in client.items() if key not in ("id", "createdAt", "updatedAt")}
    ask("update", "POST", "/api/client/1", update | {
        "name": "Laptop 2", "mtu": 1300, "dns": ["9.9.9.9"], "allowedIps": ["10.0.0.0/8"],
        "serverAllowedIps": ["192.168.50.0/24"], "postUp": "echo up",
    })
    ask("read updated", "GET", "/api/client/1")
    ask("configuration updated", "GET", "/api/client/1/configuration")
    for field, value in [
        ("mtu", 1), ("mtu", 1300.5), ("dns", ["bad dns!"]), ("allowedIps", ["10.0.0.0/99"]),
        ("allowedIps", []), ("ipv4Address", "10.8.0.1"), ("ipv4Address", "10.8.0.3"),
        ("ipv4Address", "192.0.2.1"), ("ipv6Address", "nope"), ("serverEndpoint", "a b"),
        ("persistentKeepalive", 70000), ("name", None),
    ]:
        ask(f"update {field} to {value!r}", "POST", "/api/client/1", update | {field: value})

    for action in ["disable", "enable", "rotateKeyPair", "generateOneTimeLink"]:
        ask(action, "POST", f"/api/client/1/{action}")
    ask("add preshared key", "POST", "/api/client/1/preSharedKey")
    ask("remove preshared key", "DELETE", "/api/client/1/preSharedKey")
    ask("rotate device key", "POST", "/api/client/3/rotateKeyPair")
    ask("replace public key", "PUT", "/api/client/3/publicKey", {
        "currentPublicKey": DEVICE_KEY, "publicKey": OTHER_DEVICE_KEY,
    })
    ask("replace stale public key", "PUT", "/api/client/3/publicKey", {
        "currentPublicKey": DEVICE_KEY, "publicKey": OTHER_DEVICE_KEY,
    })
    ask("let the panel manage the key", "PUT", "/api/client/3/keyMode", {
        "mode": "managed", "currentPublicKey": OTHER_DEVICE_KEY,
    })

    listed = parse(ask("list with link", "GET", "/api/client"))
    entries = listed.get("clients", []) if isinstance(listed, dict) else listed
    links = [entry["oneTimeLink"] for entry in entries if entry.get("oneTimeLink")]
    if links:
        ask("redeem one-time link", "GET", f"/cnf/{links[0]['oneTimeLink']}")

    ask("disable several", "POST", "/api/client/bulk", {"action": "disable", "clientIds": [2, 3]})
    ask("bulk without clients", "POST", "/api/client/bulk", {"action": "disable", "clientIds": []})
    ask("bulk with missing client", "POST", "/api/client/bulk", {"action": "enable", "clientIds": [2, 999]})
    ask("delete", "DELETE", "/api/client/2")
    ask("delete again", "DELETE", "/api/client/2")
    ask("list after delete", "GET", "/api/client")


def settings(ask, parse):
    general = parse(ask("general", "GET", "/api/admin/general"))
    ask("turn metrics on", "POST", "/api/admin/general", general | {
        "metricsJson": True, "metricsPrometheus": True, "metricsPassword": None,
    })
    ask("metrics as json", "GET", "/metrics/json")
    ask("metrics for prometheus", "GET", "/metrics/prometheus")
    ask("general rejects text", "POST", "/api/admin/general", general | {"sessionTimeout": "long"})

    hooks = parse(ask("hooks", "GET", "/api/admin/hooks"))
    ask("save hooks", "POST", "/api/admin/hooks", hooks)

    defaults = parse(ask("client defaults", "GET", "/api/admin/userconfig"))
    ask("save client defaults", "POST", "/api/admin/userconfig", defaults | {"defaultMtu": 1380})
    ask("defaults reject port", "POST", "/api/admin/userconfig", defaults | {"port": 0})

    interface = parse(ask("interface", "GET", "/api/admin/interface"))
    ask("save interface", "POST", "/api/admin/interface", interface | {"mtu": 1400})
    ask("turn firewall on", "POST", "/api/admin/interface", interface | {"mtu": 1400, "firewallEnabled": True})
    ask("interface rejects table", "POST", "/api/admin/interface", interface | {"routingTable": "main"})
    ask("move subnets", "POST", "/api/admin/interface/cidr", {
        "ipv4Cidr": "10.99.0.0/24", "ipv6Cidr": "fd99::/64",
    })
    ask("subnet too small", "POST", "/api/admin/interface/cidr", {
        "ipv4Cidr": "10.99.0.0/31", "ipv6Cidr": "fd99::/64",
    })
    ask("restart tunnel", "POST", "/api/admin/interface/restart")
    ask("list after moving", "GET", "/api/client")
    ask("interface after saving", "GET", "/api/admin/interface")


def account(ask):
    ask("rename account", "POST", "/api/me", {"name": "Someone", "email": "someone@example.test"})
    ask("account rejects email", "POST", "/api/me", {"name": "Someone", "email": "nobody"})
    ask("change password wrongly", "POST", "/api/me/password", {
        "currentPassword": "x" * 20, "newPassword": PASSWORD, "confirmPassword": PASSWORD,
    })
    ask("start two-factor setup", "POST", "/api/me/totp", {"type": "setup"})
    ask("finish with malformed code", "POST", "/api/me/totp", {"type": "create", "code": "12"})
    ask("session after changes", "GET", "/api/session")


def tunnel(recorder):
    recorder.observe("tunnel settings", "wg", "showconf", "wg0")
    recorder.observe("tunnel addresses", "ip", "-brief", "address", "show", "dev", "wg0")
    recorder.observe("routes", "ip", "route", "show", "dev", "wg0")
    recorder.observe("firewall", "iptables", "--list-rules")
    recorder.observe("ipv6 firewall", "ip6tables", "--list-rules")
    recorder.observe("saved configuration", "cat", "/etc/wireguard/wg0.conf")


def logout(ask):
    ask("logout", "DELETE", "/api/session")
    ask("session after logout", "GET", "/api/session")
