# Switching from wg-easy, and back

## From version 15

Everything stays in Perigee: clients, keys, settings, hooks and accounts. **Your devices need no new configuration.** Only you have to sign in again.

### 1. Choose and build the image

wg-easy silently uses a program if the kernel has no WireGuard. Here you choose. Find out with:

```shell
sudo modprobe wireguard && echo "Use the image perigee"
```

If that fails, use the image `perigee-user`. With `EXPERIMENTAL_AWG=true`, ask for `amneziawg` instead. No finished images are published yet, so build the one you need in the folder of this project:

```shell
docker build --tag perigee:0.1.0 --target kernel .
docker build --tag perigee-user:0.1.0 --target userspace .
```

### 2. Make a copy

This copy is your way back. **It contains private keys**, so keep it safe. First find the real name of your volume, which is often `wg-easy_etc_wireguard`:

```shell
docker volume ls
```

Put that name in the first line. Then, in the folder of your Compose file:

```shell
VOLUME=wg-easy_etc_wireguard
docker compose down
docker run --rm -v "$VOLUME:/from:ro" -v "$PWD:/to" alpine \
  sh -c 'umask 077 && tar -cf /to/wg-easy-copy.tar -C /from .'
sudo tar -tf wg-easy-copy.tar | grep wg-easy.db
```

**Only go on if the last command prints `./wg-easy.db`.** With a wrong name, Docker makes a new, empty volume without saying so.

### 3. Change the image

In your Compose file, only the image has to change. The other lines are better, too:

```yaml
services:
  wg-easy:
    image: perigee:0.1.0 # or perigee-user:0.1.0
    stop_grace_period: 5m
    cap_add:
      - NET_ADMIN # SYS_MODULE is not needed any more
    # Only with perigee-user:
    # devices:
    #   - /dev/net/tun
```

Then run `docker compose up --detach`. Our [docker-compose.yml](../docker-compose.yml) has further restrictions that make the container safer. If you take it over, note that it only publishes the web interface on the server itself, and that a folder instead of a volume then has to belong to root.

### 4. Check it

- `docker compose logs` shows no error, and says how the tunnel is carried.
- A device connects and reaches what it should.
- Your hooks work. Like wg-easy, the image is based on Alpine, but Node.js is not in it.

If you use a reverse proxy, set [`TRUSTED_PROXIES`](reverse-proxy.md) now.

### What is different

[Differences from wg-easy](differences.md) lists everything. These matter most:

- Only administrators can change a client's limits, such as its expiry date, its firewall rules and whether it is enabled. In wg-easy, its owner can.
- If a hook fails, the VPN stays down until you restart it in the web interface.
- Browser requests from other websites are always refused. Scripts are only affected if `TRUSTED_PROXIES` is set, as in wg-easy: they then have to send `Origin: https://your-address` with every change.

## Back to wg-easy

| You came from | How to go back |
|---|---|
| Version 15.5.0 | Change the image, if none of your clients uses what is new: no preshared key, a key that only the device has, or an automatic MTU. Otherwise use the copy |
| An older 15 | Use the copy. The database was upgraded, and older versions misunderstand it |

**By changing the image:** put the old image back into your Compose file, together with `SYS_MODULE`, and without `read_only` and `cap_drop`. Then run `docker compose up --detach`. Clients and settings that you changed meanwhile stay, and everybody signs in again. What only this panel knows, such as its security log, is ignored.

**With the copy:** all changes since then are lost, also new clients. In the folder with the copy, and with the name from step 2:

```shell
VOLUME=wg-easy_etc_wireguard
docker compose down
docker run --rm -v "$VOLUME:/to" -v "$PWD:/from:ro" alpine sh -c '
  tar -tf /from/wg-easy-copy.tar | grep -q wg-easy.db &&
  find /to -mindepth 1 -delete &&
  tar -xf /from/wg-easy-copy.tar -C /to && echo Restored'
```

If it says "Restored", put the old image back and run `docker compose up --detach`.

## From version 14 or older

1. In the old web interface, click **Backup** to download `wg0.json`.
2. Stop the old container and keep its files. Start this one with an **empty** volume.
3. Remove `PASSWORD`, `PASSWORD_HASH` and the old `WG_…` settings. The panel does not start with the first two.
4. Create the administrator and sign in. When asked whether you already use wg-easy, pick `wg0.json` and click **Bring it along**.

The whole file is checked first, and nothing is imported if a part is invalid. Expiry dates are kept. Settings like the DNS server now belong to the web interface.
