# If something does not work

Start with `docker compose logs`. If the VPN has a problem, the web interface shows the reason, too.

## The container ends at once

| The log says | What to do |
|---|---|
| "does not support WireGuard" | Run `sudo modprobe wireguard`. If that fails, update the kernel or use the `perigee-user` image |
| "does not support AmneziaWG" | Install [its module](https://github.com/amnezia-vpn/amneziawg-linux-kernel-module), or use the `perigee-user` image |
| "PASSWORD belongs to wg-easy 14" | See [From version 14](switching.md#from-version-14-or-older) |
| "Another panel already uses" | Two containers share a volume. Stop one |
| "Cannot read the secret file" | With our Compose file, it has to belong to root |

## The VPN does not start

| The reason | What to do |
|---|---|
| "/dev/net/tun is missing" | The `perigee-user` image needs `devices: [/dev/net/tun]` |
| "Only the perigee-user image contains it" | Someone set `TUNNEL_DRIVER`. Remove it |
| "Operation not permitted" | `cap_add: [NET_ADMIN]` is missing |
| It mentions a hook | Correct the hook, then restart the VPN in the web interface |

## Problems with iptables

The panel takes the new kind (`nft`), unless the old one (`legacy`) is in use already or the new one does not work. The log mentions that. **The old one needs `NET_RAW`** under `cap_add`. If modules are missing, load them on the computer:

```shell
sudo modprobe -a ip_tables ip6_tables iptable_nat ip6table_nat
```

## A device connects, but nothing works

1. Is UDP port 51820 open in the firewall and router, and at your hosting provider?
2. Are the `sysctls` from our Compose file set?
3. Is **Server → Interface → Network device** the one with the internet, normally `eth0`? After a change, click **Restart VPN**. If the panel's log says "Devices may not reach the internet", it names the right one. With two networks, [give them fixed names](reverse-proxy.md#caddy).
4. If small things load and big ones do not, lower the MTU, for example to 1280.

## Signing in

- **"This connection is not encrypted":** use HTTPS or [SSH](reverse-proxy.md#without-a-proxy).
- **"Invalid request origin":** `TRUSTED_PROXIES` is set, but the proxy does not pass on the right address. Compare its `X-Forwarded-Host` and `X-Forwarded-Proto` with [the guide](reverse-proxy.md). A script has to send `Origin`.
- **"Too many attempts" although it was not you:** the proxy is missing in [`TRUSTED_PROXIES`](reverse-proxy.md#trusted_proxies).
- **Password lost:** `docker compose exec -it perigee cli db:admin:reset`.

## Podman

Use Podman as root. Add `NET_RAW` to the capabilities, and `:Z` to the volume if you use SELinux.
