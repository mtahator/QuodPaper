# The network log records every request

The README says every network request is logged and can be read. Until now only requests to
scholarly sources were. Requests to remote models and downloads were not.

## 1. What is logged

| Purpose | Made by | Shown as |
|---|---|---|
| `source` | Knowledge, scholarly and web sources | the source, as before |
| `model` | Inference: answers, pictures read, lists of models, on a server that is not on this computer | the server's host |
| `download` | the Reader: page models, local language models, the size a link says, a PDF from an address | the host |
| `update` | the Reader: the list of versions, a package of a new version | the host |

- Servers on this computer (`localhost`, loopback) are not logged: nothing leaves.
- An entry holds the address without its query, user or password: some services take the key in the
  query. It never holds the text sent.
- One entry for each request, also when it failed (status 0). A download is one entry: the
  redirects and second tries of `curl` are inside it.

## 2. How

Whoever makes a request publishes the event `network.request` on the bus:
`{ purpose, name, url, status, ms }`. Knowledge keeps the log it already has, takes these events in
and publishes them as `knowledge.network`, so the interface reads one log.

- An event, not a command: Inference stands below Knowledge and may not call it.
- `NetworkEntry` gets `purpose` (default `source`) and `name?`; `source` stays `entry` for the
  others, so readers of the older contract still read it.
- In Inference the one HTTP client of remote servers reports, so no caller can forget to.
- In the Reader `curl` can only be started by the function whose end reports (`curl::start`); the
  bare command is private, so a new download cannot forget to.

## 3. Checked by

- A request to a remote model is in the log with its host and no key.
- A server on this computer is not.
- A failed request is.
- The log is newest first whatever the purpose.

## 4. Limits

The log is kept for the session, as before. The web view and the operating system make requests of
their own (certificate checks, WebView2 updates) that the app does not see; the README says "every
request QuodPaper makes".
