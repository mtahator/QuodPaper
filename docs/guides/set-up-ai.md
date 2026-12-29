# How to set up AI in QuodPaper

QuodPaper needs a language model to answer, explain and summarise. You set it up once, in about five
minutes. Reading and notes work without it. The same guide is in the app: **Settings → AI model →
Help**.

## 1. Choose a way

| | Connect a service | Download a model |
|---|---|---|
| Good for | Strong answers on any computer | Free and private: nothing leaves this computer |
| You need | An account and a key; most services charge a little for each question | A few gigabytes of space and good hardware |
| Keep in mind | The text a question needs is sent to the service | Small models make more mistakes |

Not sure? Take a service you already have an account with.

## 2. Connect a service

Open **Settings** (the gear, or `Ctrl+,`). It opens at **AI model**. Press **Add a model** and follow three
steps: the service, its key, its model.

| Choose | For |
|---|---|
| **Custom key** | OpenRouter, OpenAI, Anthropic (Claude), Google Gemini, DeepSeek, Groq, Mistral, or *Other* with its link |
| **This computer** | Ollama or LM Studio, free and without a key |
| **Home server** | A model on another computer at home |

Under **Custom key**, choose the *Provider*. **Get a key** opens its own key page.

**OpenRouter** (many models with one key)

1. Open <https://openrouter.ai/keys> and sign in, or make an account.
2. Add a little credit, or choose a model later that has *free* in its name.
3. Create a key and copy it. It is shown only once.
4. In QuodPaper choose *Custom key*, then *OpenRouter*, and paste it.

**OpenAI**

1. Open <https://platform.openai.com/api-keys> and sign in, or make an account.
2. Add a little credit under *Billing*: a key without credit does not answer. A ChatGPT subscription does not count.
3. Create a new secret key and copy it. It is shown only once.
4. In QuodPaper choose *Custom key*, then *OpenAI*, and paste it.

**Anthropic**

1. Open <https://platform.claude.com/keys/api-keys> and sign in, or make an account.
2. Add a little credit under *Billing*: a key without credit does not answer. A Claude subscription does not count.
3. Create a key and copy it. If it asks for a scope, choose one workspace. It begins with `sk-ant-` and is shown only once.
4. In QuodPaper choose *Custom key*, then *Anthropic*, and paste it.

**Google Gemini, DeepSeek, Groq, Mistral**

1. Open the key page of the provider and sign in, or make an account: <https://aistudio.google.com/apikey>,
   <https://platform.deepseek.com/api_keys>, <https://console.groq.com/keys> or <https://console.mistral.ai/api-keys>.
2. Look there whether the models you want need credit.
3. Create a key and copy it. Some services show it only once.
4. In QuodPaper choose *Custom key*, then the provider, and paste it.

**Ollama** (free, on your own computer)

1. Get it from <https://ollama.com/download>, install it and start it.
2. In a terminal, run `ollama pull qwen3:8b`. This downloads a model of about 5 GB.
3. In QuodPaper choose *This computer* and press **Continue**. No key is needed.

**LM Studio** (free, on your own computer)

1. Get it from <https://lmstudio.ai/download>, install it and download a model in it.
2. Start its server on the *Developer* page.
3. In QuodPaper choose *This computer*, then *LM Studio*. No key is needed. If you set one in LM Studio, choose *Custom
   key*, then *Other*, and write `http://localhost:1234/v1`.

**Home server** (free, on another computer at home)

1. On the other computer, let the program listen to your network, and set a key where it can have one:

   | Program | Let other computers in | Key |
   |---|---|---|
   | Ollama | set `OLLAMA_HOST` to `0.0.0.0:11434` and start it again | has none |
   | LM Studio | *Developer* → *Server Settings* → *Serve on Local Network* | *Require Authentication*, then *Manage Tokens* |
   | llama.cpp | start `llama-server` with `--host 0.0.0.0` | `--api-key` |
   | vLLM | start it with `--host 0.0.0.0` | `--api-key` |

2. Find the address of that computer in its network settings. It looks like `192.168.1.20`.
3. In QuodPaper choose *Home server* and write the address. The port is found by itself; write it only when it is not a
   usual one.
4. The way there is not encrypted: say yes only in a network you trust. In another network QuodPaper sends nothing until
   you say yes there too.

Do this only in your own network, and never make the server reachable from the internet.

**Other** (vLLM, a university server)

1. Look for *API* on its website, or ask who runs the server.
2. Copy its API address. It looks like `https://api.example.com/v1` and often ends in `/v1`. Make a key there, if it needs one.
3. In QuodPaper choose *Custom key*, then *Other*, and paste both.

Then choose a model from the list and press **Connect**. QuodPaper asks one test question. When it
says *Connected*, open a paper and ask something in **Chat**.

The service does **everything** unless you choose *Custom*: there each kind of work has a switch, a line that says what
it does and how much it uses.

## 3. Choose which model does what

**Settings → AI model** has three modes. Each keeps its own choices, so you can change between them at any time.

| Mode | Uses |
|---|---|
| **API** | Services on the internet |
| **Local** | This computer, and a server at home. Nothing goes to a service on the internet |
| **Hybrid** | Both: choose the best one for each task |

- Tick the models you want in **Chat**. The menu in the chat shows these; new chats begin with the one you chose last.
- A small **!** at a model means that something is wrong. Point at it to read what, press it to mend it.
- The pencil opens the model's name, key and address. A new key replaces the old one only when it works.
- Every other task has one model, or is *Off*.
- In *Local*, **Use one model for all** is best for most computers: changing between models takes time.
- **More settings** has the limit of tokens for a paper, the folders of your models, the graphics card and your servers.

## Or: download a model

Press **Add a model**, choose *This computer* and press **Download a model**. QuodPaper looks at your computer and suggests a model
that suits it. The download goes on while you read.

## If it does not work

| QuodPaper says | What to do |
|---|---|
| The key was not accepted | Copy the whole key again, without spaces, or make a new one |
| The account has no credit left | Add credit on the service's billing page |
| The service is busy or your limit is reached | Wait a minute and try again |
| The service does not know this address or model | Check both names |
| The service could not be reached | Check the connection and the address; a program on your own computer has to be running |

## Your key and your papers

- The key is kept in the system's key store, never in a file. Do not share it: whoever has it can
  spend your credit.
- A question sends the passages it needs to the service you chose.
- Pictures of equations are sent too, when the service does everything or *Equations* is switched on.
- Each paper has a limit, 100,000 tokens at first. At the limit, work in the background stops and the app asks you
  before it goes on.
- Understanding papers in the background sends their text too, and uses credit. Switch it off in
  **Settings → Chat** if you do not want that.
- A paper you mark **Keep offline** is never sent.

## Words you will meet

- **API**: the way one program talks to another. Here: how QuodPaper asks the service.
- **API key**: a long password for programs.
- **Model**: the AI that writes the answer. Larger ones answer better, cost more and are slower.
- **Address**: where the service listens. For the providers in the list it is already filled in.
