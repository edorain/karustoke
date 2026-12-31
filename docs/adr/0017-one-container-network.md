# One container on Docker's own network

Status: Accepted, pending the live check on the reference host · 2026-12-31 · Requested by the human ("Drop host networking, maybe we could start a new branch first")

## Context

The first Docker packaging (2026-12-12) ran the server on the host network so that the loopback Host listener of [D1](0001-local-host-authority.md) saw real loopback peers, and added two socat relays (`guest-socket`, `guest-publish`) so the guest port could still be published by Docker. Only a Docker-published port lets phones join with UFW on and no allow rule, and a host-network container cannot publish ports. [ADR 0015](0015-session-invitation-authority.md) replaced D1 on 2026-12-21, so Host on the LAN now goes through the invitation and participant token. The loopback Host listener still guards the local Host page, the TV routes and Exit, and diagnostics.

On a bridge network, Docker hands a connection to a port published on the host's 127.0.0.1 to the container from the network's gateway address: through docker-proxy, or by masquerading when the userland proxy is off. The Host listener's loopback check would refuse it.

## Options

1. Trust the listener a connection arrived on. Simple, but any address that reaches the container's Host port, such as a LAN device with a route to Docker's subnet on older Docker releases, would be trusted.
2. Name the network gateway and trust exactly that address beside loopback. Needs a fixed subnet so Compose knows the gateway.
3. Keep host networking and the relays.

## Decision

Option 2. Compose puts the karaoke service on its own bridge network, `10.187.87.0/24` by default with the bridge named `karustoke0`, outside Docker's automatic address pools. It publishes the guest port on `KARAOKE_LAN_IP` and the Host port on `127.0.0.1`, and passes the gateway to the server as `KARAOKE_HOST_GATEWAY`. With that set, the server lets the Host listener bind a non-loopback address and counts loopback or exactly that gateway as a local peer. The Host origin must stay on loopback and the Host and Origin header checks are unchanged. Without the setting, the native server keeps the loopback-only rule. The relays, their volume, `karaoke-relay` and the socat package are removed.

## Consequences

- One container, one log, no relay readiness chain. The installer runs `compose up --remove-orphans` so relay containers from the earlier layout do not keep the LAN port.
- `KARAOKE_DOCKER_SUBNET` and `KARAOKE_DOCKER_GATEWAY` move the network if the default range is in use. They must change together.
- Any local process could already reach the loopback Host port; that is unchanged. A LAN device routed to the container keeps its own address and is refused, and so is another container. A connection that reaches the container from the gateway address over another path would be trusted, which needs control of this machine's routing.
- `127.0.0.1` inside the container is no longer this machine. An Ollama server on this machine is reached at `host.docker.internal`, which Compose maps to the gateway, and needs to listen beyond loopback and, with UFW on, an allow rule on `karustoke0`.

## Verification

- VERIFIED. Server tests for the gateway setting and for a Host listener behind a published port (gateway and mapped gateway trusted, other container and LAN addresses refused). Compose checks for the single service, both published ports, the bind addresses and the gateway override. Installer checks with `--remove-orphans`.
- UNVERIFIED. The live stack on the reference host: `deploy/docker/check.sh`, the TV, audio, the TV Exit, phones with UFW on, and the Ollama address from inside the container.
