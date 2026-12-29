# ADR-021: Model servers on the home network, over plain http

Status: **accepted for the work branch** (the founder asked for it on 2026-12-27)
Date: 2026-12-27
Changes: the rule of plan C3 that plain `http` is for this computer only

## Context
Many people run Ollama, LM Studio, llama.cpp or vLLM on a stronger computer at home. These programs speak plain `http`,
so the app refused them. The rule was there for a reason: a key or a paper must not cross a network where others can
read it. Its check was also wrong: every host whose name begins with `127.` passed for this computer, so
`http://127.example.com`, a server on the internet, was accepted without encryption and even for papers kept offline.

## Decision
1. **Three places**: this computer, the home network, the internet. They are told apart by the IP address that is
   connected to, never by the text of the name. The list of addresses is in `docs/design/home-server.md`.
2. **Plain `http` is allowed at home, after a yes** that says the way is not encrypted. For the internet it stays
   refused, after a redirect too.
3. **The yes is for one network.** The app remembers the hardware address of the next hop and compares it before a key
   or a text is sent. In another network it sends nothing and says why. Where the system gives no such address, it asks
   again after each start.
4. **Networks such as Tailscale** (100.64.0.0/10) need a yes of their own, because the same addresses belong to
   internet providers.
5. **The key** is a bearer token, kept in the system's key store. It goes only to the scheme, host and port it was given
   for, never along a redirect, and never while the app looks for the program.
6. **A server at home is not this computer.** Papers kept offline and *Air-gapped* send nothing to it.
7. **Only the computer the person names is asked**, at the usual ports or the ones they wrote. The network is not
   searched.

## Alternatives considered

| Way | Why not |
|---|---|
| Only `https` at home | none of these programs has it by default; nobody would get it to work |
| A switch *ignore certificate errors* | it would switch the check off for the internet too |
| Search the network for servers | it knocks at computers of other people, and firewalls take it for an attack |
| Trust every private address for good | the same address is another computer in a café |
| The name of the Wi-Fi as the mark of a network | systems ask for the location permission, and names are easy to copy |

## Consequences
- What is sent at home can be read by others on that network. The app says so before the first connection. A key does
  not change this (RFC 6750, section 5.3).
- The mark of a network is not proof against an attacker who copies the hardware address of the router. It protects
  against carrying a laptop to another place.
- On Linux and macOS a server reached by IPv6, or through a tunnel, has no mark: the app asks again after each start.
- `https` with a home certificate is not in 0.3.1.
