# Backups, commands and hooks

## Backups

The panel copies its database to `backups/perigee-<time>.db` in the volume before the first change and before every upgrade. For regular backups, stop the container and copy the whole volume, as in [Switching](switching.md#2-make-a-copy). **All copies contain private keys.** The panel never deletes old ones.

To go back to one of the panel's own backups:

```shell
docker volume ls # shows the real name of your volume
docker compose stop
docker run --rm -it -v perigee_etc_wireguard:/data alpine
cd /data
ls -l backups
rm -f wg-easy.db-journal wg-easy.db-wal wg-easy.db-shm
cp backups/perigee-<time>.db wg-easy.db
exit
docker compose start
```

Do not skip the `rm`: those files belong to the old database, and could change the restored one.

A backup also brings back its passwords and sessions. **After restoring, change your password if someone else may have been signed in.** That ends all other sessions of your account.

## Commands

If you switched from wg-easy, your Compose file may still say `wg-easy` where `perigee` stands here.

```shell
docker compose exec perigee cli clients:list
docker compose exec perigee cli clients:qr 3
docker compose exec -it perigee cli db:admin:reset
```

- `clients:qr` shows the QR code of the client with that number. It contains the private key.
- `db:admin:reset` asks for a new password for the first administrator. It also removes two-factor login and a linked Google, GitHub or OIDC account.

## Hooks

Hooks are shell commands in the web interface that run as root when the VPN starts or stops.

- They run in `bash` on Alpine, with `iptables`, `ip6tables`, `nft`, `ip` and `wg`, and **stop at the first command that fails**. Add `|| true` to a command that may fail.
- With our Compose file, they can only write to `/etc/wireguard`, `/run` and `/tmp`.
- Each may take 2 minutes. If one fails or takes longer, the VPN stays down until you restart it in the web interface.
- What they print is in `docker compose logs`.

### Give Docker time to stop

When the container stops, `PreDown` and `PostDown` clean up. Docker only waits **10 seconds** and then kills everything. If your hooks are slower, their rules could stay, and the VPN waits for you after the next start. So our Compose file has:

```yaml
stop_grace_period: 5m
```

This is only a limit: without slow hooks, it stops within a second or two. With `docker run`, use `--stop-timeout 300`.

## Updates

Build the new image, make a [copy](switching.md#2-make-a-copy), and run `docker compose up --detach`. Devices reconnect by themselves, usually within 20 seconds.
