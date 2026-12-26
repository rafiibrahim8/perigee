# Settings

Most settings are in the web interface. These are environment variables, because they matter before it starts. They have the same names as in wg-easy 15. Switches are only on with exactly `true`.

## General

| Name | Default | Meaning |
|---|---|---|
| `PORT` | `51821` | TCP port of the web interface |
| `HOST` | `0.0.0.0` | IP address it listens on. `::` includes IPv6 |
| `INSECURE` | `false` | `true` permits signing in over plain HTTP. See [Reverse proxy](reverse-proxy.md) |
| `TRUSTED_PROXIES` | none | Addresses of your reverse proxy. [Important if you have one](reverse-proxy.md#trusted_proxies) |
| `DISABLE_IPV6` | `false` | No IPv6 in the VPN |
| `WG_INTERFACE` | `wg0` | Name of the VPN's network interface |
| `DISABLE_VERSION_CHECK` | `false` | `true`: never ask GitHub for a new version. Otherwise the panel asks at most once an hour while someone uses it, shows administrators a notice, and never installs anything |
| `LOCK_HOOKS` | `false` | **New.** [Hooks](operation.md#hooks) cannot be changed in the web interface. They run as root, so this limits what a stolen login can do |
| `TUNNEL_DRIVER` | set by the image | **New.** `kernel` or `userspace`. Choose the image instead of changing this |

## First start without the web interface

These only matter until the setup is done. Remove them afterwards.

| Name | Example | Meaning |
|---|---|---|
| `INIT_ENABLED` | `true` | Uses the settings below |
| `INIT_USERNAME`, `INIT_PASSWORD` | `admin`, at least 12 characters | First administrator |
| `INIT_HOST`, `INIT_PORT` | `vpn.example.com`, `51820` | Where devices connect to |
| `INIT_DNS` | `1.1.1.1,8.8.8.8` | DNS servers for devices |
| `INIT_IPV4_CIDR`, `INIT_IPV6_CIDR` | `10.8.0.0/24`, `fd00:8::/64` | Addresses in the VPN. Set both or neither |
| `INIT_ALLOWED_IPS` | `10.8.0.0/24` | What devices send through the VPN |

The first four (name, password, host, port) belong together.

## Signing in with Google, GitHub or OIDC

| Name | Meaning |
|---|---|
| `OAUTH_PROVIDERS` | `google`, `github`, `oidc`, or several with commas |
| `OAUTH_GOOGLE_CLIENT_ID`, `OAUTH_GOOGLE_CLIENT_SECRET` | From the Google Cloud console |
| `OAUTH_GITHUB_CLIENT_ID`, `OAUTH_GITHUB_CLIENT_SECRET` | From GitHub's developer settings |
| `OAUTH_OIDC_CLIENT_ID`, `OAUTH_OIDC_CLIENT_SECRET` | From your own provider, such as Authelia |
| `OAUTH_OIDC_SERVER` | Its address, which must begin with `https://` |
| `OAUTH_OIDC_NAME` | What the button says. Default: `OIDC` |
| `OAUTH_ALLOWED_DOMAINS` | Only email addresses of these domains, with commas |
| `OAUTH_AUTO_LAUNCH` | Goes straight to this provider. `/login?auto_launch=false` avoids that |
| `OAUTH_AUTO_REGISTER` | `true` creates an account for everyone who signs in for the first time |
| `OAUTH_AUTO_REGISTER_ROLE` | **New.** `client` makes them normal users. **Without it, they become administrators**, as in wg-easy |
| `DISABLE_PASSWORD_AUTH` | `true` turns off passwords. First link your account and try it, or you lock yourself out |

Register both of these addresses at the provider, where `oidc` may also be `google` or `github`:

```txt
https://vpn.example.com/api/auth/oidc/callback
https://vpn.example.com/api/auth/oidc/link
```

GitHub only takes one: `https://vpn.example.com/api/auth/github/`. Your own provider must support PKCE and `client_secret_post`.

## Secrets in files

Environment variables are visible to everyone who may use Docker. `INIT_PASSWORD_FILE` and `OAUTH_…_CLIENT_SECRET_FILE` read the value from a file instead:

```yaml
services:
  perigee:
    environment:
      OAUTH_OIDC_CLIENT_SECRET_FILE: /run/secrets/oidc
    secrets:
      - oidc
secrets:
  oidc:
    file: ./secrets/oidc
```

The panel does not start if the file is missing or empty, or if both variables are set. With our Compose file, the file has to belong to root: `sudo chown root:root secrets/oidc`.

## AmneziaWG

AmneziaWG disguises WireGuard traffic where it is blocked. Devices need an AmneziaWG app, and new configurations.

| Name | Meaning |
|---|---|
| `EXPERIMENTAL_AWG` | `true` uses AmneziaWG if the computer has its [kernel module](https://github.com/amnezia-vpn/amneziawg-linux-kernel-module), otherwise WireGuard. The log says which one it is |
| `OVERRIDE_AUTO_AWG` | `awg` or `wg` decides instead of looking for the module |

- **`perigee`:** install the module on the computer, and mount `/lib/modules:/lib/modules:ro`, so the panel can find it. Without that, it uses WireGuard, and AmneziaWG devices cannot connect.
- **`perigee-user`:** needs no module. Set both `EXPERIMENTAL_AWG=true` and `OVERRIDE_AUTO_AWG=awg`.
