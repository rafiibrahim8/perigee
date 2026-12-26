# Differences from wg-easy

Perigee is based on wg-easy and compared with its version 15.5.0 and a newer state of its source code (commit `4141629`). Everything that deliberately works differently is listed here. If you find anything else, it is a mistake.

## Login and access

- Wrong passwords cost time: after 5 from one address, the wait doubles from 1 second up to 15 minutes. After 10 wrong ones for one account, it is at most 10 seconds. Nobody is locked out for good.
- Sessions are kept on the server. Changing the password or the two-factor login ends all others. Without "remember me", a session ends after 24 hours without use. With it, a new installation starts with 7 days instead of 1 hour; if you switch from wg-easy 15, your setting stays.
- A two-factor code works once.
- Requests that a browser sends from another website are always refused, not only if `TRUSTED_PROXIES` is set.
- One-time links have 16 characters instead of 8, and trying them out is limited.
- Only hooks use a shell. All other programs are started directly.
- Users who register themselves through OAuth become administrators, as in wg-easy, unless `OAUTH_AUTO_REGISTER_ROLE=client` is set.
- Mistakes that wg-easy answers with "500 Server Error" get a reason and a matching status, such as 400 for a wrong current password.
- A half-finished login, an OAuth attempt and a session have separate cookies. Existing wg-easy logins end once when switching.
- `/api/admin/hooks` also says whether hooks are locked.
- Every answer carries the protective headers, not only errors.
- OAuth sign-in checks the provider's signature, the intended recipient, the age and the one-time value of the token.
- Some account changes need a recent password check (`POST /api/me/confirm`). A script that sends the password with every request is not affected.
- `http://localhost` counts as this computer itself, also if `TRUSTED_PROXIES` is set.
- A login also sets a cookie that marks the browser as known. It gives no access.
- `INIT_DNS` and `INIT_ALLOWED_IPS` are checked like the other `INIT_*` values.
- Expiry dates in version 14 backups are kept.
- A metrics password hash may ask for at most 128 MiB and 10 rounds.

## Stricter permissions

- wg-easy lets the owner of a client change its firewall rules, expiry date and on/off state, and so lift an administrator's restriction. Here only administrators can, one by one or in bulk. The same goes for a client's allowed IPs, because the firewall enforces those whenever the client has no rules of its own, for its tunnel addresses, because firewall rules made outside the panel depend on them, and for the address at which the server looks for the device. Owners may still rename, download and change other settings.
- A new one-time link replaces the one before instead of giving it more time, so an old link never works again.
- Requests of our own page say which account it shows, and are refused if somebody else is signed in by now. Scripts do not have to.
- A damaged database is refused with a clear message instead of being upgraded.

## Refused, although wg-easy saves them

- IPv6 addresses with a zone (`fe80::1%eth0`), unbalanced brackets in firewall rules (`::1]:80`).
- Half an expiry date, which wg-easy takes for "never expires".
- Line breaks in the server's host name; network device names with characters that mean something to a shell.
- Negative or fractional numbers in tunnel settings, which stop the tunnel from starting; a negative or fractional session timeout.
- Interface names that start with `-`, end with `+`, or are `.` or `..`. For `iptables`, `wg+` means every interface that begins with `wg`.

## Tunnel

- The web interface is available before the tunnel has started, and if it cannot start. The panel then tries again every minute.
- A failed PreUp hook, or a failure after it, waits for an administrator, like the other hooks do.
- Access that ends, ends right after saving, even while a hook runs. Clients that expired while the panel was off are never let in.
- An interface that something removed or renamed is made again within a minute. PostDown runs if the interface is gone and its name is free.
- A saved network device name that a shell could misunderstand keeps the tunnel down until it is corrected.
- The per-client firewall has the same rules as in wg-easy, but replaces them all at once. No traffic is blocked meanwhile.
- Every minute, the panel checks whether something else removed, changed or bypassed its firewall rules, and repairs them. If it cannot, the tunnel goes down.
- A saved firewall rule that cannot be read permits nothing. The log names the client.
- If someone deliberately replaces our interface with another one that has the same name and the same random number, the panel takes it for its own. wg-easy also checks a second name. This needs root in the same network, and the number is one of a billion.
- Only one panel can use a data folder. A second one ends at once, and does not touch the tunnel of the first.
- If the firewall cannot be turned on, the tunnel goes down until it can.
- After a crash, the panel only runs the old hooks if it is certainly still in the same network: that of the computer, the same run of the container, or one where the old interface still exists. Otherwise the log says that they do not run.
- The recovery journal is a file of our own. If wg-easy was killed in a network that outlives it, such as the host's, its interface has to be removed by hand before switching. After a normal stop, nothing is left.
- When the panel stops, a running PreUp or PostUp hook is ended, and PostDown does not run after it. With host networking, firewall rules that the hook had already added stay. A change that was saved at that moment is applied at the next start.
- Only a lost key cuts a device off at once. Fewer allowed IPs or a new preshared key still wait for a running hook.
- Hooks have 2 minutes, `ip` and `wg` 30 seconds. What hooks print goes to the log.
- The client list and the metrics work while the tunnel is down.
- Host names of devices are looked up beside all changes and again every minute until they are found. An unknown or malformed one only concerns its device, and the log names it. An address that was found is not looked up again until the setting changes or the tunnel restarts, so a device that has moved is not disturbed.

## Images

- Whether the kernel or a program carries the traffic depends on the image, and never changes by itself.

## Database files

- Backups are in `backups/perigee-<time>.db` beside the database. One is made before the first change and before every upgrade, unless an equal one exists. They are never deleted automatically and contain private keys.
- To restore one, stop the panel, delete `wg-easy.db-journal`, `wg-easy.db-wal` and `wg-easy.db-shm` if they exist, then copy the backup over `wg-easy.db`. Otherwise SQLite may replay old changes into it. See [Backups](operation.md#backups).

## Different, but harmless

- A few error messages are clearer, for example "jC is required" instead of a technical text.
- An IPv4-mapped IPv6 subnet is written in hexadecimal inside hooks.
