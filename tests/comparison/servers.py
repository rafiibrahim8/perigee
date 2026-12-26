"""Temporary VPN panels, each in its own container without internet access."""

import http.client
import json
import subprocess
import time
import uuid
from pathlib import Path

PROJECT = Path(__file__).resolve().parents[2]
PORT = 51821
HOST = "panel.example.test"
USERNAME = "comparison-admin"
PASSWORD = "comparison-only-password"
STARTUP_SECONDS = 40

ENVIRONMENT = {
    "PORT": str(PORT),
    "INSECURE": "true",
    "DISABLE_VERSION_CHECK": "true",
    "INIT_ENABLED": "true",
    "INIT_USERNAME": USERNAME,
    "INIT_PASSWORD": PASSWORD,
    "INIT_HOST": "vpn.example.test",
    "INIT_PORT": "51820",
}
KERNEL_SETTINGS = [
    "net.ipv4.ip_forward=1",
    "net.ipv4.conf.all.src_valid_mark=1",
    "net.ipv6.conf.all.disable_ipv6=0",
    "net.ipv6.conf.all.forwarding=1",
    "net.ipv6.conf.default.forwarding=1",
]


def docker(*arguments, check=True):
    finished = subprocess.run(["docker", *arguments], capture_output=True, text=True, check=False)
    if check and finished.returncode != 0:
        raise RuntimeError(f"docker {arguments[0]} failed: {finished.stderr.strip()}")
    return finished.stdout


def cookie_line(cookies):
    return "; ".join(f"{name}={value}" for name, value in cookies.items())


class Server:
    """Makes a real tunnel, so it needs the rights for that."""

    program = "wg"
    has_driver_device = True

    def __init__(self, image, volume=None, settings=(), environment=None, mounts=()):
        self.image = image
        self.environment = ENVIRONMENT | (environment or {})
        self.mounts = mounts
        self.settings = [*KERNEL_SETTINGS, *settings]
        self.volume = volume
        self.name = f"perigee-comparison-{uuid.uuid4().hex[:12]}"
        self.cookies = {}

    def __enter__(self):
        try:
            self._start()
        except BaseException:
            self._remove()
            raise
        return self

    def __exit__(self, *_):
        self._remove()

    def _start(self):
        docker("network", "create", "--internal", self.name)
        options = ["--network", self.name, "--security-opt", "no-new-privileges"]
        options += ["--memory", "1g", "--pids-limit", "512"]
        for name, value in self.environment.items():
            options += ["--env", f"{name}={value}"]
        docker("run", "--detach", "--name", self.name, *options, *self._program())
        self.address = docker(
            "inspect", "--format", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", self.name
        ).strip()
        self._wait_until_ready()

    def _program(self):
        return [*self._rights(), self.image]

    def _rights(self):
        options = ["--cap-add", "NET_ADMIN"]
        if self.has_driver_device:
            options += ["--device", "/dev/net/tun"]
        for setting in self.settings:
            options += ["--sysctl", setting]
        if self.volume:
            options += ["--volume", f"{self.volume}:/etc/wireguard"]
        for source, target in self.mounts:
            options += ["--volume", f"{source}:{target}:ro"]
        return options

    def _is_ready(self):
        return self.run(self.program, "show", "wg0", "public-key")["exit code"] == 0 and self._answers()

    def _remove(self):
        docker("rm", "--force", "--volumes", self.name)
        docker("network", "rm", self.name)

    def _wait_until_ready(self):
        deadline = time.monotonic() + STARTUP_SECONDS
        while time.monotonic() < deadline:
            if self._is_ready():
                return
            time.sleep(0.3)
        raise RuntimeError(f"{self.image} did not start:\n{self.logs()}")

    def logs(self):
        command = ["docker", "logs", "--tail", "50", self.name]
        return subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True).stdout

    def _answers(self):
        try:
            return self.request("GET", "/api/information")["status"] == 200
        except OSError:
            return False

    def run(self, *command):
        arguments = ["docker", "exec", self.name, *command]
        finished = subprocess.run(arguments, capture_output=True, text=True, check=False)
        return {"exit code": finished.returncode, "output": finished.stdout + finished.stderr}

    def request(self, method, path, body=None, headers=None):
        headers = {"Host": HOST} | (headers or {})
        if self.cookies:
            headers["Cookie"] = cookie_line(self.cookies)
        if body is not None:
            headers["Content-Type"] = "application/json"
            body = json.dumps(body)
        connection = http.client.HTTPConnection(self.address, PORT, timeout=20)
        try:
            connection.request(method, path, body, headers)
            response = connection.getresponse()
            text = response.read().decode()
        finally:
            connection.close()
        self._remember_cookie(response)
        return {"status": response.status, "headers": response.getheaders(), "body": text}

    def _remember_cookie(self, response):
        for cookie in response.headers.get_all("Set-Cookie") or []:
            pair, _, attributes = cookie.partition(";")
            name, _, value = pair.partition("=")
            if not value or "max-age=0" in attributes.lower():
                self.cookies.pop(name, None)
            else:
                self.cookies[name] = value


class PanelServer(Server):
    """Runs an image that `tools/image` made, with as few rights as possible."""

    executable = "/usr/local/bin/perigee"

    def __init__(self, image, volume=None, **options):
        super().__init__(image, volume, **options)
        self.has_driver_device = image.startswith("perigee-user:")

    def _program(self):
        return [*self._restrictions(), *self._rights(), self.image]

    def _restrictions(self):
        options = ["--read-only", "--cap-drop", "ALL", "--tmpfs", "/run"]
        if not self.volume:
            options += ["--tmpfs", "/etc/wireguard:mode=0700"]
        return options


class DevelopmentServer(PanelServer):
    """Runs what `tools/cargo build` made."""

    executable = "/target/debug/perigee"

    def __init__(self, volume=None, **options):
        super().__init__(output_of(PROJECT / "tests/network/image"), volume, **options)
        self.has_driver_device = True
        _, self.build = output_of(PROJECT / "tools/cargo", "locate", "build").split()

    def _program(self):
        options = [*self._restrictions(), "--init", "--volume", f"{self.build}:/target:ro"]
        return [*options, *self._rights(), self.image, self.executable]


def server_for(image, volume=None, **options):
    """Takes the name of an image, or `development`."""
    if image == "development":
        return DevelopmentServer(volume, **options)
    kind = PanelServer if image.startswith(("perigee:", "perigee-user:")) else Server
    return kind(image, volume, **options)


def output_of(*command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout.strip()
