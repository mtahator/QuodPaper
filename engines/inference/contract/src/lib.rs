//! Contract of the Inference engine — one interface to the language models.
//!
//! See `engines/inference/CONTRACT.md` (Draft 2.2 §14.1, ADR-005).
#![deny(missing_docs)]

use std::collections::BTreeMap;

use ep_types::BlobRef;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Contract version; experimental until a second host uses it (Draft 2.2 §8.3).
pub const VERSION: &str = "0.19.0";

/// Version of the check whether a model is fit for equations: a result of another version is not
/// used any more.
pub const EQUATIONS_CHECK: u32 = 2;

/// Command names.
pub mod commands {
    /// Generate an answer (streamed when the request asks for it).
    pub const COMPLETE: &str = "inference.complete";
    /// Models the engine knows and the runtime that will run them.
    pub const MODELS: &str = "inference.models";
    /// Search the model folders again.
    pub const SEARCH_MODELS: &str = "inference.search_models";
    /// Add a folder with models.
    pub const ADD_FOLDER: &str = "inference.add_folder";
    /// Forget a folder.
    pub const REMOVE_FOLDER: &str = "inference.remove_folder";
    /// Choose the order of the models, and whether one is kept ready.
    pub const CHOOSE: &str = "inference.choose";
    /// Read pictures with a model on this computer.
    pub const VISION_READ: &str = "inference.vision_read";
    /// Vectors of texts from an embedding model on this computer.
    pub const EMBED: &str = "inference.embed";
    /// The embedding model that `embed` would use, if any (nothing is started).
    pub const EMBEDDER: &str = "inference.embedder";
    /// How many questions of a kind are worth asking at the same time.
    pub const AT_ONCE: &str = "inference.at_once";
    /// State of the runtime.
    pub const STATUS: &str = "inference.status";
    /// Start the runtime with a model.
    pub const LOAD: &str = "inference.load";
    /// Make a model ready, when the user wants one kept ready.
    pub const WARM: &str = "inference.warm";
    /// Stop the runtime.
    pub const UNLOAD: &str = "inference.unload";
    /// Add a server that runs models (its key goes to the key store).
    pub const ADD_SERVER: &str = "inference.add_server";
    /// Look which programs that run models answer at one computer at home.
    pub const LOOK_FOR_SERVERS: &str = "inference.look_for_servers";
    /// Change the address or the key of a server, or trust the network it is in now.
    pub const CHANGE_SERVER: &str = "inference.change_server";
    /// Forget a server and delete its key.
    pub const REMOVE_SERVER: &str = "inference.remove_server";
    /// Ask a server which models it has.
    pub const SERVER_MODELS: &str = "inference.server_models";
    /// Ask a model of a server one short question: does it answer, and which settings does it take.
    pub const CHECK_SERVER_MODEL: &str = "inference.check_server_model";
    /// Choose the models of a server that are offered.
    pub const SET_SERVER_MODELS: &str = "inference.set_server_models";
    /// How many tokens services used for papers, and the limit of each.
    pub const PAPER_USE: &str = "inference.paper_use";
    /// The person's answer when a paper reached its limit.
    pub const PAPER_GO_ON: &str = "inference.paper_go_on";
}

/// Event names.
pub mod events {
    /// The next piece of a streamed answer: `{ id, text }`.
    pub const TOKEN: &str = "inference.token";
    /// A model is being loaded: `{ model }`.
    pub const MODEL_LOADING: &str = "model.loading";
    /// A model was loaded: `{ model, backend, ms }`.
    pub const MODEL_LOADED: &str = "model.loaded";
    /// Another model than the first choice is used: `{ wanted, used, reason }`.
    pub const MODEL_FALLBACK: &str = "model.fallback";
    /// The state of the runtime changed: the new `Status`.
    pub const STATUS_CHANGED: &str = "inference.status_changed";
    /// The runtime stopped: `{ model }`.
    pub const MODEL_UNLOADED: &str = "model.unloaded";
    /// A request left this computer, or tried to: `{ purpose, name, url, status, ms }`. Published by
    /// whoever made it; Knowledge keeps the log.
    pub const NETWORK_REQUEST: &str = "network.request";
    /// Folders, choices or models changed: `{}`.
    pub const MODELS_CHANGED: &str = "inference.models_changed";
    /// A picture was read: `{ id, done, total, text }`.
    pub const VISION: &str = "inference.vision";
    /// Where a request went and why: `{ task, backend, model, reason }`.
    pub const ROUTE_DECIDED: &str = "route.decided";
    /// A service used tokens for a paper: the new `PaperUse`.
    pub const PAPER_USED: &str = "inference.paper_used";
    /// Papers reached their limit and the person's work waits for a yes: `{ id, papers, limit }`.
    pub const PAPER_LIMIT: &str = "inference.paper_limit";
}

/// Error kinds (`CommandError::Failed { kind }`).
pub mod errors {
    /// A folder was expected.
    pub const NOT_A_FOLDER: &str = "not_a_folder";
    /// A file could not be read or written.
    pub const IO: &str = "io";
    /// No model file was found.
    pub const NO_MODEL: &str = "no_model";
    /// No llama.cpp build was found.
    pub const NO_RUNTIME: &str = "no_runtime";
    /// The runtime did not start.
    pub const START_FAILED: &str = "start_failed";
    /// The server has too much to do, also after it was asked again.
    pub const SERVER_BUSY: &str = "server_busy";
    /// The runtime stopped answering.
    pub const RUNTIME_FAILED: &str = "runtime_failed";
    /// The answer did not meet the schema after one retry.
    pub const BAD_OUTPUT: &str = "bad_output";
    /// The model wrote nothing, also when it was asked again.
    pub const EMPTY_ANSWER: &str = "empty_answer";
    /// Pictures are only looked at with consent.
    pub const CONSENT_NEEDED: &str = "consent_needed";
    /// No model that looks at pictures was found.
    pub const NO_VISION_MODEL: &str = "no_vision_model";
    /// No embedding model was found.
    pub const NO_EMBEDDING_MODEL: &str = "no_embedding_model";
    /// More texts than one call takes.
    pub const TOO_MANY_TEXTS: &str = "too_many_texts";
    /// Local-only data and no local backend.
    pub const REMOTE_NOT_ALLOWED: &str = "remote_not_allowed";
    /// The papers used the tokens a service may use for them.
    pub const PAPER_LIMIT: &str = "paper_limit";
    /// No such server.
    pub const NO_SERVER: &str = "no_server";
    /// The server did not answer, or answered with an error.
    pub const SERVER_FAILED: &str = "server_failed";
    /// The address is not one the app speaks to.
    pub const BAD_ADDRESS: &str = "bad_address";
    /// A server at home is asked only in a network the person said yes to, and this is another one.
    pub const OTHER_NETWORK: &str = "other_network";
    /// The address is in an overlay network (Tailscale) or a provider's: a yes of its own is needed.
    pub const OVERLAY_NETWORK: &str = "overlay_network";
    /// The server's key would go to another place than the one it was given for: it is asked again.
    pub const KEY_MOVES: &str = "key_moves";
    /// The model is not ticked for the chat in the mode that is on.
    pub const NOT_OFFERED: &str = "not_offered";
}

/// Who says a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmRole")]
pub enum Role {
    /// Instructions.
    System,
    /// The question.
    User,
    /// The model.
    Assistant,
}

/// One message of a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmMessage")]
pub struct Message {
    /// Who says it.
    pub role: Role,
    /// What is said.
    pub content: String,
}

impl Message {
    /// A system message.
    pub fn system(s: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: s.into(),
        }
    }
    /// A user message.
    pub fn user(s: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: s.into(),
        }
    }
}

/// Where the data of a request may go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmSensitivity")]
pub enum Sensitivity {
    /// Only to a model on this machine.
    #[default]
    LocalOnly,
    /// Anywhere the policy allows.
    Any,
}

/// Generation limits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmLimits")]
pub struct Limits {
    /// Most tokens to generate.
    pub max_tokens: u32,
    /// Sampling temperature (0 = always the most likely token).
    #[serde(default)]
    pub temperature: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_tokens: 512,
            temperature: 0.0,
        }
    }
}

/// Ask for the answer to be streamed as `inference.token` events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmStream")]
pub struct Stream {
    /// Id carried by every event of this answer.
    pub id: String,
}

/// A request to a language model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LlmRequest {
    /// The job (`explain.draft`, …); routing and model profiles key on it.
    pub task: String,
    /// The conversation: instructions and question.
    pub messages: Vec<Message>,
    /// Source text (paper passages), sent in its own labelled data section, never as instructions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// JSON Schema the answer must follow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<serde_json::Value>,
    /// Start of the answer; the model continues it, and the answer includes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefill: Option<String>,
    /// Where the data may go.
    #[serde(default)]
    pub sensitivity: Sensitivity,
    /// The papers (ids) whose text it holds: what a service uses for it is counted for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub papers: Vec<String>,
    /// Generation limits.
    #[serde(default)]
    pub limits: Limits,
    /// Nobody is waiting: what a person asked goes first.
    #[serde(default)]
    pub background: bool,
    /// A short answer that is wanted at once: a model that thinks first is asked not to.
    #[serde(default)]
    pub quick: bool,
    /// Stream the answer as events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<Stream>,
    /// The model of the chat that asks, written as in `Models.chat`; missing: the one chosen last.
    /// Read for the chat only (also when it reads a paper for a question), and refused when it is
    /// not ticked there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// One answer of the chat may take several requests: with the same id they keep the model of the
    /// first one, whatever is unticked in the meantime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
}

impl LlmRequest {
    /// A request for `task` with these messages and default limits.
    #[must_use]
    pub fn new(task: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            task: task.into(),
            messages,
            data: None,
            schema: None,
            prefill: None,
            sensitivity: Sensitivity::LocalOnly,
            papers: Vec::new(),
            limits: Limits::default(),
            background: false,
            quick: false,
            stream: None,
            model: None,
            call: None,
        }
    }
}

/// Token counts and times of one answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmUsage")]
pub struct Usage {
    /// Tokens read.
    pub prompt_tokens: u32,
    /// Tokens written.
    pub completion_tokens: u32,
    /// Time to the first token.
    pub first_token_ms: u64,
    /// Time to the end.
    pub total_ms: u64,
}

/// An answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LlmResponse {
    /// The text (with the prefill); JSON text when a schema was given.
    pub content: String,
    /// Model that answered.
    pub model: String,
    /// Why this backend and model were chosen.
    pub route_reason: String,
    /// Counts and times.
    pub usage: Usage,
}

/// Whether a model can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmModelState")]
pub enum ModelState {
    /// Its file is here.
    Ready,
    /// Running now.
    Loaded,
}

/// What a model file can be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmModelKind")]
pub enum ModelKind {
    /// Writes answers.
    Chat,
    /// Makes vectors for search.
    Embedding,
    /// The picture part of another model.
    VisionPart,
    /// Something else.
    Other,
}

/// A local model that was found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmModel")]
pub struct ModelInfo {
    /// Stable id.
    pub id: String,
    /// Name for people.
    pub name: String,
    /// File name.
    pub file: String,
    /// Full path.
    pub path: String,
    /// Bytes.
    pub size: u64,
    /// Licence of the weights, when the file says so.
    pub licence: String,
    /// What it can be used for.
    pub kind: ModelKind,
    /// Architecture named in the file.
    pub architecture: String,
    /// Quantisation (`Q4_K_M`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantisation: Option<String>,
    /// Whether it is running.
    pub state: ModelState,
    /// The model suggested for this machine.
    pub recommended: bool,
    /// Context length used.
    pub context: u32,
    /// Memory it needs on the graphics card, in bytes (about).
    pub needs: u64,
    /// Why it could not be started the last time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A folder that is searched for models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmFolder")]
pub struct Folder {
    /// Where.
    pub path: String,
    /// Models found in it (and not already in an earlier folder).
    pub models: u32,
    /// Model files in formats that cannot be used.
    pub other_formats: u32,
    /// It is not there.
    pub missing: bool,
    /// The search stopped at its limit.
    pub partial: bool,
    /// Added by the user (can be removed).
    pub own: bool,
}

/// Memory of the graphics card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmMemory")]
pub struct Memory {
    /// Name of the card.
    pub device: String,
    /// Bytes.
    pub total: u64,
    /// Bytes that were free when a model was last loaded.
    pub free: u64,
}

/// Why another model than the first choice is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmFallback")]
pub enum Fallback {
    /// It does not fit in the memory that is free.
    NotEnoughMemory,
    /// It did not start.
    StartFailed,
    /// It answered too slowly.
    TooSlow,
}

/// Input of `inference.add_folder` and `inference.remove_folder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmFolderPath")]
pub struct FolderPath {
    /// Where.
    pub path: String,
}

/// Input of `inference.choose`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmChoose")]
pub struct Choose {
    /// Model ids, first choice first; empty: automatic again; missing: as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// Model files the person took off the list: the whole list of them. Their files stay; they do
    /// no work in any mode, and are not tried by themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Vec<String>>,
    /// Load a model when the app starts and keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_ready: Option<bool>,
    /// Use the graphics card (off: the processor only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub use_gpu: Option<bool>,
    /// Where models run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs: Option<Runs>,
    /// For each kind of work, `local`, `local/<model id>`, `<server id>/<model>` or `off`: replaces
    /// the table of the mode that is on (or of `runs`), and of no other. One for `chat` is ticked
    /// there and is the one chosen last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routes: Option<BTreeMap<String, String>>,
    /// The models ticked for the chat in that mode; empty: none, and the chat asks nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<Vec<String>>,
    /// The model the person chose in the chat: new chats of that mode begin with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_model: Option<String>,
    /// Most tokens a service may use for one paper; 0: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_limit: Option<u64>,
    /// Whether the service chosen for equations may correct them by itself, behind the connections
    /// (ADR-020). Said of that service only: another one is asked about again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enhance: Option<bool>,
}

/// Where models run (plan 2026-12-12 C3). Each mode keeps its own choices.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmRuns")]
pub enum Runs {
    /// On this computer, or on a server that runs here or at home; never on a service elsewhere.
    #[default]
    Local,
    /// On services elsewhere; the local model is not loaded.
    Api,
    /// Each kind of work where its route says.
    Hybrid,
}

/// What a server speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmServerKind")]
pub enum ServerKind {
    /// chat completions in the `OpenAI` way (`OpenAI`, `vLLM`, LM Studio, university servers).
    Openai,
    /// Anthropic's Messages API.
    Anthropic,
    /// Ollama (its OpenAI-compatible API; models from `/api/tags`).
    Ollama,
}

/// A server that runs models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmServer")]
#[allow(clippy::struct_excessive_bools)] // each says one thing the window shows
pub struct Server {
    /// Id.
    pub id: String,
    /// What it speaks.
    pub kind: ServerKind,
    /// Name shown.
    pub name: String,
    /// Address (`https://api.example.com`, `http://localhost:11434`).
    pub address: String,
    /// Models offered beside the local ones.
    #[serde(default)]
    pub models: Vec<String>,
    /// What the last check of each model found; none for a model not checked yet.
    #[serde(default)]
    pub checks: BTreeMap<String, ModelCheck>,
    /// A key is kept for it in the key store (the key itself is never shown).
    #[serde(default)]
    pub has_key: bool,
    /// The system has no key store: the key was held in memory only, until the app closed.
    #[serde(default)]
    pub key_until_closed: bool,
    /// It runs on this computer (`localhost`).
    #[serde(default)]
    pub on_this_computer: bool,
    /// It runs on another computer of the home network: not this computer, and not a service.
    #[serde(default)]
    pub at_home: bool,
}

/// What the check of a server's model found, when it was set up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmModelCheck")]
pub struct ModelCheck {
    /// It answered.
    pub ok: bool,
    /// Settings it does not take (`temperature`, …): they are not sent to it.
    #[serde(default)]
    pub leaves_out: Vec<String>,
    /// Why it did not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// It answered once, or did real work without a check: a later fault is no reason to choose
    /// another model in its place.
    #[serde(default)]
    pub worked: bool,
    /// When this was found, by a check or by real work (ms since 1970); 0: not known.
    #[serde(default)]
    pub at: i64,
    /// When the service said that it may be asked again (ms since 1970).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub again_at: Option<i64>,
    /// How long the answer took.
    #[serde(default)]
    pub ms: u32,
    /// How many tokens it reads, when its server says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<u32>,
    /// Whether it is fit for correcting equations; none when that was not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equations: Option<EquationsCheck>,
}

/// What a model did with the made-up equations of the check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmEquationsCheck")]
pub struct EquationsCheck {
    /// Version of the check ([`EQUATIONS_CHECK`]).
    pub version: u32,
    /// The verdict.
    pub fit: EquationsFit,
    /// Equations that were right at the end.
    pub right: u32,
    /// Equations it was asked about.
    pub of: u32,
    /// Time for one equation (the median).
    pub ms: u32,
    /// Every one meant what is printed at the end: good enough for the connections.
    #[serde(default)]
    pub keeps_meaning: bool,
}

/// Whether a model is fit for correcting equations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmEquationsFit")]
pub enum EquationsFit {
    /// Right often enough, and quick enough.
    Suitable,
    /// It leaves mistakes, or makes new ones.
    Mistakes,
    /// It takes too long.
    Slow,
}

/// Input of `inference.at_once`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmAtOnceRequest")]
pub struct AtOnceRequest {
    /// The task, as in a request.
    pub task: String,
    /// Where its text may go.
    #[serde(default)]
    pub sensitivity: Sensitivity,
    /// The model of the chat, as in a request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_model: Option<String>,
    /// The answer of the chat it belongs to, as in a request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
}

/// Output of `inference.at_once`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmAtOnce")]
pub struct AtOnce {
    /// One on this computer, where answers take turns; many on a server elsewhere.
    pub most: u32,
    /// How many tokens the model that answers reads: what it is given and what it writes. As its
    /// server says, else a careful guess.
    #[serde(default)]
    pub context: u32,
    /// The model that would answer now, as `LlmResponse.model` names it; empty when there is none.
    #[serde(default)]
    pub model: String,
    /// The same, written as in `Models.now`; empty when there is none.
    #[serde(default)]
    pub route: String,
}

/// Input of `inference.check_server_model`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmCheckServerModel")]
pub struct CheckServerModel {
    /// Server.
    pub id: String,
    /// One of the models it offers.
    pub model: String,
}

/// Input of `inference.add_server`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmAddServer")]
pub struct AddServer {
    /// What it speaks.
    pub kind: ServerKind,
    /// Name shown.
    pub name: String,
    /// Address.
    pub address: String,
    /// Key, kept in the key store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The person trusts the network this computer is in now; a server at home needs it.
    #[serde(default)]
    pub trusted: bool,
    /// The person also said yes to an address of an overlay network (100.64.0.0/10).
    #[serde(default)]
    pub overlay: bool,
}

/// Input of `inference.look_for_servers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmLookForServers")]
pub struct LookForServers {
    /// One computer: `192.168.1.20`, `gpu-box.local`, or a whole address.
    pub address: String,
    /// The ports to try, in this order; empty: the port in the address, else the usual ones.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// The person trusts the network this computer is in now. Nothing is asked without it.
    #[serde(default)]
    pub trusted: bool,
    /// The person also said yes to an address of an overlay network.
    #[serde(default)]
    pub overlay: bool,
}

/// What answered at the ports of one computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmLookedAt")]
pub struct LookedAt {
    /// One entry for each port, in the order they were tried.
    pub ports: Vec<PortSeen>,
}

/// What answered at a port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmPortSeen")]
pub struct PortSeen {
    /// The port.
    pub port: u16,
    /// The address a server there would have.
    pub address: String,
    /// What it speaks.
    pub kind: ServerKind,
    /// Program (`Ollama`, `LM Studio`, `llama.cpp`, `vLLM`); none when it did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// What was found.
    pub state: PortState,
    /// Its models, when it names them without a key.
    #[serde(default)]
    pub models: Vec<String>,
    /// Why nothing answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The state of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmPortState")]
pub enum PortState {
    /// A program that runs models, for everyone in this network.
    Open,
    /// A program that asks for a key.
    Key,
    /// Something else.
    Other,
    /// Nothing answers.
    Nothing,
}

/// Input of `inference.change_server`: what is left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmChangeServer")]
pub struct ChangeServer {
    /// Id.
    pub id: String,
    /// New address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// New name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New key; empty: no key any more. It is tried first: when the server does not take it,
    /// everything stays as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The person trusts the network this computer is in now.
    #[serde(default)]
    pub trusted: bool,
    /// The person also said yes to an address of an overlay network.
    #[serde(default)]
    pub overlay: bool,
}

/// One server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmServerRef")]
pub struct ServerRef {
    /// Id.
    pub id: String,
}

/// The models a server has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmServerModels")]
pub struct ServerModels {
    /// Their names.
    pub models: Vec<String>,
}

/// Input of `inference.set_server_models`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmSetServerModels")]
pub struct SetServerModels {
    /// Server.
    pub id: String,
    /// Models offered.
    pub models: Vec<String>,
}

/// Where the running model is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmPlace")]
pub enum Place {
    /// All of it on the graphics card.
    All,
    /// Part on the graphics card, the rest on the processor.
    Part,
    /// On the processor only.
    None,
}

fn yes() -> bool {
    true
}

/// The llama.cpp build in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmBackend")]
pub enum Backend {
    /// NVIDIA.
    Cuda,
    /// Any GPU with Vulkan.
    Vulkan,
    /// Apple's graphics, which share the computer's memory.
    Metal,
    /// The processor.
    Cpu,
    /// No build found.
    None,
}

/// The runtime that will run the models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmRuntime")]
pub struct Runtime {
    /// Which build.
    pub backend: Backend,
    /// Its folder, when found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
}

/// Models and runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmModels")]
pub struct Models {
    /// The models that were found.
    pub models: Vec<ModelInfo>,
    /// The folders searched.
    pub folders: Vec<Folder>,
    /// Models in the order they are tried.
    pub order: Vec<String>,
    /// The user chose that order (otherwise it is automatic).
    pub own_order: bool,
    /// Those of `models` that the person took off the list.
    #[serde(default)]
    pub hidden: Vec<String>,
    /// A model is loaded when the app starts and stays loaded.
    pub keep_ready: bool,
    /// The graphics card is used (when there is one the runtime can use).
    #[serde(default = "yes")]
    pub use_gpu: bool,
    /// Memory of the graphics card, when it was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Memory>,
    /// The runtime.
    pub runtime: Runtime,
    /// The model that looks at pictures, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision: Option<VisionModel>,
    /// Servers added by the person.
    #[serde(default)]
    pub servers: Vec<Server>,
    /// Where models run.
    #[serde(default)]
    pub runs: Runs,
    /// What was chosen for each kind of work in this mode (see `Choose`).
    #[serde(default)]
    pub routes: BTreeMap<String, String>,
    /// The models ticked for the chat in this mode, in the order of the cards (services, this
    /// computer, servers near); `now.chat` is the one a new chat begins with.
    #[serde(default)]
    pub chat: Vec<String>,
    /// Where each kind of work goes now, chosen or by itself, written as in `routes`; a kind that
    /// is missing has no model.
    #[serde(default)]
    pub now: BTreeMap<String, String>,
    /// Most tokens a service may use for one paper; 0: no limit.
    #[serde(default)]
    pub paper_limit: u64,
    /// The model that corrects equations, when one was chosen and may be used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equations: Option<EquationsModel>,
}

/// The model that corrects equations now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmEquationsModel")]
pub struct EquationsModel {
    /// The model.
    pub model: String,
    /// The name of its server.
    pub server: String,
    /// It runs on this computer.
    pub here: bool,
    /// Whether it is fit for this work; none when this version of the check was not made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<EquationsFit>,
    /// The same check found that it keeps the meaning of equations: it may work for the
    /// connections by itself, whatever `fit` says.
    #[serde(default)]
    pub keeps_meaning: bool,
    /// Whether it may work by itself, behind the connections; none when the person was not asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enhance: Option<bool>,
}

/// Most tokens a service may use for one paper, until the person says otherwise.
pub const PAPER_LIMIT: u64 = 100_000;

/// Input of `inference.paper_use`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PaperUseRequest {
    /// Papers (ids).
    pub papers: Vec<String>,
}

/// What services used for one paper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PaperUse {
    /// The paper (id).
    pub paper: String,
    /// Tokens read and written. Models on this computer are not counted.
    pub tokens: u64,
    /// A service did not say how many it used, so a part of them is estimated.
    #[serde(default)]
    pub about: bool,
    /// Most tokens a service may use for it; 0: no limit.
    pub limit: u64,
}

/// Input of `inference.paper_go_on`: the answer to an event `inference.paper_limit`. Without an id
/// the window only says that it is there and can ask.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PaperGoOn {
    /// The id in the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Go on: the papers may use as much again before the next question.
    #[serde(default)]
    pub yes: bool,
}

/// The model that looks at pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmVisionModel")]
pub struct VisionModel {
    /// Stable id.
    pub id: String,
    /// Name for people.
    pub name: String,
}

/// A picture and what is asked about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmPicture")]
pub struct Picture {
    /// The picture (PNG or JPEG).
    pub image: BlobRef,
    /// What is asked.
    pub question: String,
    /// Words of the paper about it (its caption), sent as data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

/// What a text to embed is: a search, or a passage to be found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EmbedKind {
    /// A search (e5: `query: `).
    Query,
    /// A passage to be found (e5: `passage: `).
    #[default]
    Passage,
}

/// Input of `inference.embed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EmbedRequest {
    /// The texts (at most 64; long ones are cut to what the model reads).
    pub texts: Vec<String>,
    /// What they are.
    #[serde(default)]
    pub kind: EmbedKind,
}

/// Output of `inference.embed`: one unit vector per text, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Embedded {
    /// The model (vectors of different models are never mixed).
    pub model: String,
    /// Length of each vector.
    pub dims: u32,
    /// The vectors.
    pub vectors: Vec<Vec<f32>>,
}

/// Output of `inference.embedder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Embedder {
    /// The model's id.
    pub model: String,
}

/// Input of `inference.vision_read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisionRead {
    /// The pictures, in the order they are read.
    pub pictures: Vec<Picture>,
    /// The user agreed to these pictures being read.
    pub consent: bool,
    /// Nobody is waiting: what a person asked goes first.
    #[serde(default)]
    pub background: bool,
    /// Stream the texts, and say what is done, with this id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<Stream>,
}

/// What was read in the pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisionAnswer {
    /// One text per picture.
    pub texts: Vec<String>,
    /// Model that read them.
    pub model: String,
    /// Time for all of them.
    pub total_ms: u64,
}

/// Runtime state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "LlmRunState")]
pub enum RunState {
    /// Not running.
    Stopped,
    /// Loading a model.
    Starting,
    /// Answering.
    Ready,
    /// Could not start or stopped answering.
    Failed,
}

/// State of the runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmStatus")]
pub struct Status {
    /// State.
    pub state: RunState,
    /// Model loaded or loading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Build in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<Backend>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The first choice, when another model is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<String>,
    /// Why the first choice is not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Fallback>,
    /// How long the last start took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_ms: Option<u64>,
    /// Where the running model is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Bytes of graphics memory the running model wanted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need: Option<u64>,
}

/// Input of `inference.load`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "LlmLoad")]
pub struct LoadRequest {
    /// Model id; the recommended one when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_defaults_are_local_only() {
        let r: LlmRequest = serde_json::from_value(serde_json::json!({
            "task": "t", "messages": [{ "role": "user", "content": "hi" }]
        }))
        .unwrap();
        assert_eq!(r.sensitivity, Sensitivity::LocalOnly);
        assert_eq!(r.limits.max_tokens, 512);
    }
}
