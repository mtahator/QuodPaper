# A model server at home, and whole equations (0.3.1, phases 1c and 1d)

Date: 2026-12-27. Part of `docs/design/plan-0.3.1.md`. Status: **both are built** (2026-12-28). The decision is ADR-021.
The founder asked for both on 2026-12-27.

## Phase 1c. A server on another computer at home

A person with a model server on another computer of their home connects it with the same three steps as an API.
Before 0.3.1 the app refused it: plain `http` was allowed for this computer only.

**Where a server is**

- Three places: *this computer*, *home network*, *internet*. Home is 10/8, 172.16/12, 192.168/16, 169.254/16,
  fc00::/7, fe80::/10, and names (`.local`, `.lan`, `.home.arpa`, one word) only while they resolve to such an
  address. The address that was checked is the one connected to.
- Addresses are judged as IP addresses, never as text. Before, `http://127.example.com` passed for this
  computer, because its name begins with `127.`; that fault is mended here.
- Plain `http` stays refused for the internet, also after a redirect.
- 100.64.0.0/10 (Tailscale, some internet providers) counts as home only after a yes of its own.

**What the person sees**

- A tile **Home server**: Ollama, LM Studio, llama.cpp, vLLM. An address such as `192.168.1.20` is enough.
- **Port** is empty by default: the usual ports of that one computer are tried after *Continue* (11434; 1234; 9931 and
  8080; 8000). The person can write one port or several (`8080, 5000`, at most 10, no ranges); then only these are
  tried, in that order. A port in the address works too. When several answer, the person picks; each is a server
  of its own.
- **Key** is optional and is sent as `Authorization: Bearer <key>`, only to the host it was given for, never while the
  app looks for the program. It is in the system's key store and in no log. A refused key asks for the key alone.
  Port and key can be changed later without connecting again.
- LM Studio, llama-server and vLLM can ask for a key; Ollama has none of its own. Help says so, with the place to set it.
- One line and a yes before the first connection: the way is not encrypted, so only on a network you trust. A key
  does not change that (RFC 6750, section 5.3). In another network the app asks again before it sends anything.
- A server that answers without a key: *Everyone on this network can use this server.*
- `https` with a home certificate is **left for a later version**: its fingerprint would be shown once and that one
  certificate kept for that server. There is no *ignore errors*.

**How it is used**

- It is not this computer: papers kept offline and *Air-gapped* send nothing to it. The network log shows it.
- One question at a time, time for the model to load, and the context length the server reports.
- Its tokens are free and do not count toward the limit of a paper.

**Done when** tests hold for private, public and look-alike addresses, for each program with no, a right, a wrong and a
renewed key, and for every way to write a port; and a real `llama-server` answers a chat through a private address.

## Phase 1d. Equations are found whole

In the test on whole papers only 60 of 103 boxes held one whole equation. *Enhance* on half an equation wastes tokens,
and connections have almost no proven formula to use.

1. Measure the same seven papers with the page model installed, before any change.
2. Mend the most frequent cause first: boxes that cut or join, equations without a number, numbers such as (A.1).
3. Freeze the code, then test on at least five papers no test has used. Tables and layout are measured again.
4. A doubtful box is never *Sure* and is not sent by itself.

Parts of 0.3.1 built before these phases (connections, *Enhance*) are measured again after 1d.

**What came out (2026-12-28).** On papers no test had used, the boxes that hold one whole equation went from 27 to 65 of
68 without the page model, and stayed 67 of 68 with it; right numbers went from 48 to 67. Right equations that are *Sure*
went from 16 to 50; none that is wrong is *Sure*, and none of 1,111 planted faults. The unseen papers are made-up ones:
published papers have no list of their equations to compare with, and seven of those were only counted. Connections and
*Enhance* were measured again; see `docs/design/plan-0.3.1.md`. Details: `spikes/s9-equation-boxes/RESULTS.md`.
