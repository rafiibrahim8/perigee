# Perigee

A web interface for WireGuard: add devices, scan a QR code, and see who is connected. Perigee is [wg-easy](https://github.com/wg-easy/wg-easy) rewritten in Rust, with a new interface in three designs. It uses the same data, settings and addresses, so an existing wg-easy 15 can switch, and switch back.

> **Perigee is new.** It was tested on a real server, but few people use it so far. Keep [a copy of your data](docs/switching.md#2-make-a-copy); you can go back to wg-easy at any time.

## Two images

| Image | Who carries the traffic | For whom |
|---|---|---|
| `ghcr.io/rafiibrahim8/perigee:<version>` (default) | The Linux kernel | Nearly everyone. Faster |
| `ghcr.io/rafiibrahim8/perigee-user:<version>` | The program `wireguard-go` or `amneziawg-go` in the container | Computers whose kernel has no WireGuard |

The default image contains no such program, and **ends with an error if the kernel does not support WireGuard**. Linux has included it since version 5.6. Neither image ever switches to the other way by itself.

The tag `latest` is always the newest release. The Compose files name a version instead, so the panel is only updated when you decide.

## Start

You need Linux on x86-64 or ARM64, and Docker with Compose. In the folder with our [`docker-compose.yml`](docker-compose.yml):

```shell
docker compose up --detach
```

If the log (`docker compose logs`) says that the kernel does not support WireGuard, use the other image, with [`docker-compose.userspace.yml`](docker-compose.userspace.yml) in the same folder:

```shell
docker compose -f docker-compose.yml -f docker-compose.userspace.yml up --detach
```

To build the image yourself, get the whole repository and add `--build`.

Then open UDP port 51820 in your firewall and router. The web interface only listens on the server itself, because whoever opens it first creates the administrator. Reach it through SSH from your own computer, and visit <http://localhost:51821>:

```shell
ssh -L 51821:localhost:51821 you@your-server
```

For access from anywhere, put it behind a [reverse proxy with HTTPS](docs/reverse-proxy.md). Do not simply publish port 51821: Docker opens published ports to everyone, even past firewalls like `ufw`.

## Guides

- [Switching from wg-easy, and back](docs/switching.md)
- [Differences from wg-easy](docs/differences.md)
- [Reverse proxy and HTTPS](docs/reverse-proxy.md)
- [All settings](docs/settings.md)
- [Backups, commands and hooks](docs/operation.md)
- [If something does not work](docs/troubleshooting.md)

## Development

| Command | What it does |
|---|---|
| `tools/demo` | Shows the interface with a simulated tunnel |
| `tools/image [kernel\|userspace] [amd64\|arm64]` | Builds an image and prints its name |
| `tools/check` | Runs every quick check |
| `tools/check-images` | Builds both images and tests them, also against wg-easy |

## License

[AGPL-3.0-only](LICENSE), like wg-easy, whose authors deserve the credit for the original. The images are based on Alpine Linux and contain other free software. Its licenses are in `/usr/share/doc`, and the source of the Alpine packages is at [pkgs.alpinelinux.org](https://pkgs.alpinelinux.org).

WireGuard is a registered trademark of Jason A. Donenfeld. This project is not connected to him or to wg-easy.
