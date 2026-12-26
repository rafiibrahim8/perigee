# Reverse proxy and HTTPS

The panel speaks plain HTTP. For access over the internet, a reverse proxy has to add HTTPS. Three things matter:

1. **Nobody else reaches the panel's port.** Our Compose file only publishes it for the server itself: `127.0.0.1:51821:51821/tcp`. Leave it so. Without `127.0.0.1`, Docker opens it to everyone, even past firewalls like `ufw`.
2. **`TRUSTED_PROXIES` names the proxy.** Read the next section.
3. **`INSECURE` stays `false`**, even though the proxy talks to the panel over HTTP.

## TRUSTED_PROXIES

All requests come from the proxy. Its `X-Forwarded-For`, `X-Forwarded-Proto` and `X-Forwarded-Host` headers tell the panel who really asks, but anyone could send those. So the panel only believes the addresses in this list, separated by commas:

```yaml
environment:
  TRUSTED_PROXIES: "172.30.0.2"
```

**If the proxy is missing here, all visitors look like one.** Then someone who guesses passwords makes *everybody* wait, and can keep you out in a new browser. The security log also shows the wrong address. The panel writes a warning to its log when it notices.

**Do not list more than the proxy.** Whoever has a listed address can pretend to be anyone, and gets around the limits for guessing. Entries like `0.0.0.0/0` are dangerous.

Which address is right?

| The proxy runs | Address |
|---|---|
| In a container | A fixed address in a network that it shares with the panel, as below |
| On the computer itself | The gateway of the panel's network: `10.42.42.1` with our Compose file. The port must then only be published on `127.0.0.1`, because strangers could get the same address |

Run `docker compose up --detach` after a change. Scripts that change something must then send `Origin: https://your-address`.

## Caddy

`Caddyfile`:

```txt
vpn.example.com {
	reverse_proxy perigee:51821
	header Strict-Transport-Security "max-age=31536000"
}
```

Caddy gets the certificate by itself, and replaces the forwarded headers that visitors send. The network has fixed addresses, so `TRUSTED_PROXIES` stays right:

```yaml
services:
  caddy:
    image: caddy:2
    restart: unless-stopped
    ports:
      - "80:80/tcp"
      - "443:443/tcp"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy_data:/data
    networks:
      proxy:
        ipv4_address: 172.30.0.2
        ipv6_address: fd30::2

  perigee:
    # Everything from docker-compose.yml, except:
    environment:
      TRUSTED_PROXIES: "172.30.0.2,fd30::2"
    networks:
      # Without fixed names, Docker swaps them at random, and devices lose the internet.
      wg:
        interface_name: eth0
        gw_priority: 1
        ipv4_address: 10.42.42.42
        ipv6_address: fdcc:ad94:bacf:61a3::2a
      proxy:
        interface_name: eth1
        ipv4_address: 172.30.0.3
        ipv6_address: fd30::3

networks:
  proxy:
    name: proxy
    # Without IPv6 here, all visitors with IPv6 would look like one.
    enable_ipv6: true
    ipam:
      config:
        - subnet: 172.30.0.0/24
        - subnet: fd30::/64
volumes:
  caddy_data:
```

**Keep `interface_name` and `gw_priority`,** also with another proxy, whenever the panel has two networks. The panel sends the traffic of your devices out through the device under **Server → Interface → Network device**, normally `eth0`. Without fixed names, that can be the wrong network after any restart, and the panel's log then says "Devices may not reach the internet". Both lines need Docker 28.1 and Compose 2.36 or newer.

## nginx

On the computer itself, with the port published as `127.0.0.1:51821:51821/tcp` and `TRUSTED_PROXIES: "10.42.42.1"`:

```nginx
location / {
    proxy_pass http://127.0.0.1:51821;
    proxy_set_header Host $host;
    # Replaces what the visitor sent. $proxy_add_x_forwarded_for would keep it.
    proxy_set_header X-Forwarded-For $remote_addr;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Forwarded-Host $host;
    add_header Strict-Transport-Security "max-age=31536000" always;
}
```

If visitors use another port than 443, send `$http_host` instead of `$host`.

## Traefik

Labels for the panel, with a shared network called `proxy` and fixed names as for Caddy, and Traefik's fixed addresses in `TRUSTED_PROXIES`. Traefik replaces the forwarded headers of strangers unless you set `forwardedHeaders.insecure`, so do not.

```yaml
labels:
  - traefik.enable=true
  - traefik.docker.network=proxy
  - traefik.http.routers.vpn.rule=Host(`vpn.example.com`)
  - traefik.http.routers.vpn.entrypoints=websecure
  - traefik.http.routers.vpn.tls.certresolver=letsencrypt
  - traefik.http.services.vpn.loadbalancer.server.port=51821
  - traefik.http.routers.vpn.middlewares=vpn-hsts
  - traefik.http.middlewares.vpn-hsts.headers.stsSeconds=31536000
```

## Strict-Transport-Security

With this header, browsers refuse plain HTTP for your address for a year. The panel does not send it, because only you know whether HTTPS will stay. Leave it out until HTTPS works.

## Without a proxy

- **SSH:** `ssh -L 51821:localhost:51821 you@your-server`, then <http://localhost:51821>. This is encrypted, and also works while your proxy is broken.
- **Through the VPN itself:** `http://10.8.0.1:51821` with `INSECURE: "true"`. If the VPN breaks, you need another way in.
- **`INSECURE=true` over the internet:** everyone on the way can read your password. Do not do this.
