//! Which program that runs models answers at a computer at home, port by port. It is asked without a
//! key and only at the ports it is told: this is no search of the network.

use futures::future::join_all;
use serde_json::Value;

use crate::http::{Ask, Client, Trust};
use crate::place::Parts;
use crate::{openai_base, root};

/// The usual ports: Ollama, LM Studio, llama-server (new and before), vLLM.
pub const USUAL: [u16; 5] = [11434, 1234, 9931, 8080, 8000];
/// Most ports that are tried at once.
pub const MOST_PORTS: usize = 10;

/// A program that runs models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// Ollama.
    Ollama,
    /// LM Studio.
    LmStudio,
    /// llama.cpp's llama-server.
    LlamaCpp,
    /// vLLM.
    Vllm,
    /// Another one that speaks the `OpenAI` way.
    Other,
}

/// What was found at a port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// It answers without a key.
    Open {
        /// Which program.
        program: Program,
        /// Its models.
        models: Vec<String>,
    },
    /// It asks for a key.
    Key {
        /// Which program, when it says so without a key.
        program: Program,
        /// Its models: llama-server lists them to everyone.
        models: Vec<String>,
    },
    /// Something else answers there.
    Stranger,
    /// Nothing answers, and why.
    Nothing(String),
}

/// What answers at each port of this computer, in the order given.
pub async fn look(client: &Client, to: &Parts, ports: &[u16]) -> Vec<(Parts, Found)> {
    join_all(ports.iter().map(|port| async move {
        let mut at = to.clone();
        at.port = Some(*port);
        let found = one(client, &at).await;
        (at, found)
    }))
    .await
}

async fn get(client: &Client, url: &str) -> Result<(u16, String), String> {
    let ask = Ask {
        method: "GET",
        url,
        headers: &[],
        body: None,
        trust: Trust::Now,
    };
    let res = client.send(ask).await?;
    Ok((res.status, res.text().await))
}

async fn json_at(client: &Client, url: &str) -> Option<Value> {
    let (status, text) = get(client, url).await.ok()?;
    (status == 200)
        .then(|| serde_json::from_str(&text).ok())
        .flatten()
}

async fn one(client: &Client, at: &Parts) -> Found {
    let address = at.address();
    let (status, text) = match get(client, &format!("{}/models", openai_base(&address))).await {
        Ok(r) => r,
        Err(why) => return Found::Nothing(why),
    };
    if matches!(status, 401 | 403) {
        return Found::Key {
            program: behind_a_key(client, at).await,
            models: vec![],
        };
    }
    let said: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    // A list without a model is `null` in some versions of Ollama.
    let list = said.get("data").filter(|_| status == 200);
    let Some(list) = list else {
        return Found::Stranger;
    };
    let models: Vec<&Value> = list.as_array().into_iter().flatten().collect();
    let owner = models
        .iter()
        .find_map(|m| m["owned_by"].as_str())
        .unwrap_or_default();
    let program = match owner {
        "llamacpp" => Program::LlamaCpp,
        "vllm" => Program::Vllm,
        "organization_owner" | "organization-owner" => Program::LmStudio,
        _ if json_at(client, &format!("{}/api/version", root(&address)))
            .await
            .is_some_and(|v| v["version"].is_string()) =>
        {
            Program::Ollama
        }
        _ => Program::Other,
    };
    let models = models
        .iter()
        .filter_map(|m| m["id"].as_str().map(str::to_string))
        .collect();
    // llama-server lists its models without the key it asks for elsewhere.
    let locked = program == Program::LlamaCpp
        && get(client, &format!("{}/props", root(&address)))
            .await
            .is_ok_and(|(status, _)| matches!(status, 401 | 403));
    if locked {
        Found::Key { program, models }
    } else {
        Found::Open { program, models }
    }
}

/// The program that asked for a key, by what it tells without one: llama-server its health in JSON,
/// vLLM its version.
async fn behind_a_key(client: &Client, at: &Parts) -> Program {
    let address = at.address();
    let root = root(&address);
    if json_at(client, &format!("{root}/health"))
        .await
        .is_some_and(|v| v["status"].is_string())
    {
        return Program::LlamaCpp;
    }
    if json_at(client, &format!("{root}/version"))
        .await
        .is_some_and(|v| v["version"].is_string())
    {
        return Program::Vllm;
    }
    if at.port == Some(1234) {
        return Program::LmStudio;
    }
    Program::Other
}
