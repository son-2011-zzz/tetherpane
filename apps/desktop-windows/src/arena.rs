//! Model arena: runs one prompt against up to four AI CLI contestants in parallel,
//! measures per-contestant and total wall time plus token throughput, optionally asks a
//! judge model to pick the best answer, and keeps a bounded run history in
//! `arena_history.json`.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use crate::{
    assistant::{atomic_write, id, timestamp},
    automation::{execute_agent_turn, provider_env_key, AgentContext, CLOUD_PROVIDERS},
    voice::redact_credentials_for_speech,
    AppResult,
};

const HISTORY_FILE: &str = "arena_history.json";
const HISTORY_LIMIT: usize = 25;
const MAX_CONTESTANTS: usize = 4;
const DEFAULT_TIMEOUT_SECS: u64 = 90;
const MAX_TIMEOUT_SECS: u64 = 600;
/// Per-answer cap inside the judge prompt. The prompt travels as one command-line
/// argument, and Windows limits a command line to 32,767 characters.
const JUDGE_ANSWER_CHARS: usize = 5_000;
const HISTORY_PROMPT_CHARS: usize = 200;

/// Serializes the read-modify-write of the history file across concurrent arena runs.
static HISTORY_LOCK: Mutex<()> = Mutex::new(());

struct Entrant {
    agent: String,
    model: String,
}

struct Request {
    prompt: String,
    contestants: Vec<Entrant>,
    judge: Option<Entrant>,
    workdir: Option<PathBuf>,
    timeout: Duration,
}

fn entrant(value: &Value, field: &str) -> AppResult<Entrant> {
    let text = |key: &str| {
        value[key]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("{field} needs a non-empty \"{key}\""))
    };
    let (agent, model) = (text("agent")?, text("model")?);
    if matches!(agent.as_str(), "auto" | "local") {
        return Err(format!("{field} must name a specific agent, not \"{agent}\"").into());
    }
    // A model ID that looks like an option would change the CLI command.
    if model.starts_with('-') {
        return Err(format!("{field} has an invalid model ID").into());
    }
    Ok(Entrant { agent, model })
}

fn parse_request(req: &Value) -> AppResult<Request> {
    let prompt = req["prompt"].as_str().map(str::trim).unwrap_or_default();
    if prompt.is_empty() {
        return Err("Arena prompt is empty".into());
    }
    let list = req["contestants"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if list.is_empty() {
        return Err("Arena needs at least one contestant ({\"agent\", \"model\"})".into());
    }
    if list.len() > MAX_CONTESTANTS {
        return Err(format!("Arena supports at most {MAX_CONTESTANTS} contestants").into());
    }
    let contestants = list
        .iter()
        .enumerate()
        .map(|(index, value)| entrant(value, &format!("Contestant {}", index + 1)))
        .collect::<AppResult<Vec<_>>>()?;
    let judge = match &req["judge"] {
        Value::Null => None,
        value => Some(entrant(value, "Judge")?),
    };
    let workdir = match &req["workdir"] {
        Value::Null => None,
        Value::String(path) if path.trim().is_empty() => None,
        Value::String(path) => {
            let path = PathBuf::from(path.trim());
            if !path.is_dir() {
                return Err(format!("Arena workdir {} is not a directory", path.display()).into());
            }
            Some(path)
        }
        _ => return Err("Arena workdir must be a path string".into()),
    };
    let timeout_secs = match &req["timeout_secs"] {
        Value::Null => DEFAULT_TIMEOUT_SECS,
        value => value
            .as_u64()
            .filter(|secs| (1..=MAX_TIMEOUT_SECS).contains(secs))
            .ok_or_else(|| format!("timeout_secs must be 1 to {MAX_TIMEOUT_SECS}"))?,
    };
    Ok(Request {
        prompt: prompt.to_owned(),
        contestants,
        judge,
        workdir,
        timeout: Duration::from_secs(timeout_secs),
    })
}

/// Runs the arena against the installed CLIs. `root` is the IDE home root that
/// `automation` resolves CLI binaries and settings from.
pub fn run_arena(data_dir: &Path, root: &Path, req: &Value) -> AppResult<Value> {
    let request = parse_request(req)?;
    let timeout = request.timeout;
    arena(data_dir, request, |agent, model, prompt, workdir| {
        run_cli_turn(root, timeout, agent, model, prompt, workdir)
    })
}

/// Same as [`run_arena`] with a caller-supplied turn runner
/// `(agent, model, prompt, workdir) -> (reply, tokens)`.
pub fn run_arena_with_runner<F>(data_dir: &Path, req: &Value, runner: F) -> AppResult<Value>
where
    F: Fn(&str, &str, &str, Option<&Path>) -> AppResult<(String, u64)> + Sync,
{
    arena(data_dir, parse_request(req)?, runner)
}

/// One turn through `automation::execute_agent_turn`, which launches the installed CLI
/// with the verified non-interactive flags: null stdin, `CREATE_NO_WINDOW`, parent
/// session markers removed, `--safe-mode --no-session-persistence` for Claude Code,
/// `--output-format json ... -p` for Antigravity, and `--json -o <file>` for Codex.
/// Each call owns a current-thread runtime because contestants run on separate OS
/// threads. Dropping the timed-out future kills the child process.
fn run_cli_turn(
    root: &Path,
    timeout: Duration,
    agent: &str,
    model: &str,
    prompt: &str,
    workdir: Option<&Path>,
) -> AppResult<(String, u64)> {
    let keys: BTreeMap<&'static str, zeroize::Zeroizing<String>> = CLOUD_PROVIDERS
        .into_iter()
        .filter_map(|provider| Some((provider, provider_env_key(provider)?)))
        .collect();
    let catalog = json!({"groups": {}});
    let client = reqwest::Client::builder().timeout(timeout).build()?;
    let ctx = AgentContext {
        home_root: root,
        headless: false,
        catalog: &catalog,
        client: &client,
        keys: &keys,
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(cli_turn(&ctx, timeout, agent, model, prompt, workdir))
}

async fn cli_turn(
    ctx: &AgentContext<'_>,
    timeout: Duration,
    agent: &str,
    model: &str,
    prompt: &str,
    workdir: Option<&Path>,
) -> AppResult<(String, u64)> {
    let params = json!({"prompt": prompt});
    let turn = execute_agent_turn(ctx, agent, model, "", workdir, &params);
    let result = tokio::time::timeout(timeout, turn)
        .await
        .map_err(|_| format!("{agent} timed out after {} seconds", timeout.as_secs()))??;
    // `AgentTurnResult` keeps its token count private but serializes it.
    let result = serde_json::to_value(result)?;
    Ok((
        result["reply_text"].as_str().unwrap_or_default().to_owned(),
        result["tokens"].as_u64().unwrap_or_default(),
    ))
}

fn elapsed_ms(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Tokens per second, rounded to one decimal place.
fn tokens_per_sec(tokens: u64, duration_ms: u64) -> f64 {
    let rate = tokens as f64 / (duration_ms.max(1) as f64 / 1000.0);
    (rate * 10.0).round() / 10.0
}

fn truncate(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…[truncated]", &text[..end]),
        None => text.to_owned(),
    }
}

fn redacted_error(error: &(dyn std::error::Error + Send + Sync)) -> String {
    redact_credentials_for_speech(&error.to_string())
}

fn contestant_result(
    entrant: &Entrant,
    outcome: AppResult<(String, u64)>,
    duration_ms: u64,
) -> Value {
    let (output, tokens, error) = match outcome {
        Ok((output, _)) if output.trim().is_empty() => (
            String::new(),
            0,
            Some(format!("{} returned no text", entrant.agent)),
        ),
        Ok((output, tokens)) => (redact_credentials_for_speech(output.trim()), tokens, None),
        Err(error) => (String::new(), 0, Some(redacted_error(&*error))),
    };
    json!({
        "agent": entrant.agent,
        "model": entrant.model,
        "ok": error.is_none(),
        "output": output,
        "error": error,
        "duration_ms": duration_ms,
        "tokens": tokens,
        "tokens_per_sec": tokens_per_sec(tokens, duration_ms),
    })
}

fn arena<F>(data_dir: &Path, request: Request, runner: F) -> AppResult<Value>
where
    F: Fn(&str, &str, &str, Option<&Path>) -> AppResult<(String, u64)> + Sync,
{
    let Request {
        prompt,
        contestants,
        judge,
        workdir,
        ..
    } = request;
    let workdir = workdir.as_deref();
    let created_at_ms = timestamp();
    let started = Instant::now();
    let results: Vec<Value> = std::thread::scope(|scope| {
        let handles: Vec<_> = contestants
            .iter()
            .map(|entrant| {
                let (runner, prompt) = (&runner, prompt.as_str());
                scope.spawn(move || {
                    let begun = Instant::now();
                    let outcome = runner(&entrant.agent, &entrant.model, prompt, workdir);
                    (outcome, elapsed_ms(begun))
                })
            })
            .collect();
        handles
            .into_iter()
            .zip(&contestants)
            .map(|(handle, entrant)| {
                let (outcome, duration_ms) = handle.join().unwrap_or_else(|_| {
                    (
                        Err("Contestant thread panicked".into()),
                        elapsed_ms(started),
                    )
                });
                contestant_result(entrant, outcome, duration_ms)
            })
            .collect()
    });
    let wall_ms = elapsed_ms(started);
    // `min_by_key` keeps the first contestant on ties.
    let fastest = results
        .iter()
        .filter(|result| result["ok"] == true)
        .min_by_key(|result| result["duration_ms"].as_u64().unwrap_or(u64::MAX));
    let field = |key: &str| {
        fastest
            .and_then(|result| result[key].as_str())
            .map(str::to_owned)
    };
    let (fastest_agent, fastest_model) = (field("agent"), field("model"));
    let judge = judge
        .filter(|_| fastest.is_some())
        .map(|judge| run_judge(&runner, &judge, &prompt, &results, workdir));
    let winner_model = judge
        .as_ref()
        .and_then(|judge| judge["winner_model"].as_str())
        .map(str::to_owned)
        .or_else(|| fastest_model.clone());
    let run = json!({
        "id": format!("arena-{}", id()),
        "created_at_ms": created_at_ms,
        "prompt": prompt,
        "wall_ms": wall_ms,
        "fastest_agent": fastest_agent,
        "fastest_model": fastest_model,
        "winner_model": winner_model,
        "judge": judge,
        "results": results,
    });
    record_history(data_dir, &run)?;
    Ok(run)
}

/// Prompt asking a judge model to compare contestant answers. Failed contestants are
/// listed as ineligible so contestant numbers match `results` positions.
pub fn build_judge_prompt(original_prompt: &str, results: &[Value]) -> String {
    let mut prompt = String::from(
        "You are judging an AI model arena. Each contestant answered the same task. \
         Compare the successful answers for correctness first, then conciseness, then \
         speed (lower duration_ms is faster). Do not run tools or edit files.\n\n",
    );
    let _ = write!(
        prompt,
        "## Task\n{}\n\n## Contestants\n",
        original_prompt.trim()
    );
    for (index, result) in results.iter().enumerate() {
        let model = result["model"].as_str().unwrap_or_default();
        let agent = result["agent"].as_str().unwrap_or_default();
        let _ = writeln!(prompt, "### Contestant {}: {model} ({agent})", index + 1);
        if result["ok"] == true {
            let answer = truncate(
                result["output"].as_str().unwrap_or_default(),
                JUDGE_ANSWER_CHARS,
            );
            let _ = write!(
                prompt,
                "duration_ms: {}, tokens: {}\n{answer}\n\n",
                result["duration_ms"].as_u64().unwrap_or_default(),
                result["tokens"].as_u64().unwrap_or_default(),
            );
        } else {
            prompt.push_str("Failed to answer; not eligible.\n\n");
        }
    }
    prompt.push_str(
        "Explain your comparison in a few sentences. End with one final line exactly in \
         the form `WINNER: <contestant number>`, naming a successful contestant.",
    );
    prompt
}

/// The model of the successful contestant named on the judge's last `WINNER:` line, by
/// contestant number or model ID.
fn judge_winner(reply: &str, results: &[Value]) -> Option<String> {
    let choice = reply.lines().rev().find_map(|line| {
        let (label, rest) = line.trim().trim_matches(['*', '`', '_']).split_once(':')?;
        label.trim().eq_ignore_ascii_case("winner").then(|| {
            rest.trim()
                .trim_matches(['*', '`', '_', '.', ' '])
                .to_ascii_lowercase()
        })
    })?;
    let choice = choice.strip_prefix("contestant").unwrap_or(&choice).trim();
    let choice = choice.trim_start_matches('#').trim();
    let ok = |result: &&Value| result["ok"] == true;
    let digits: String = choice.chars().take_while(char::is_ascii_digit).collect();
    let picked = match digits.parse::<usize>() {
        Ok(number) => results.get(number.checked_sub(1)?).filter(ok),
        Err(_) => results.iter().filter(ok).find(|result| {
            result["model"]
                .as_str()
                .is_some_and(|model| model.eq_ignore_ascii_case(choice))
        }),
    };
    picked?["model"].as_str().map(str::to_owned)
}

fn run_judge<F>(
    runner: &F,
    judge: &Entrant,
    prompt: &str,
    results: &[Value],
    workdir: Option<&Path>,
) -> Value
where
    F: Fn(&str, &str, &str, Option<&Path>) -> AppResult<(String, u64)> + Sync,
{
    let begun = Instant::now();
    let outcome = runner(
        &judge.agent,
        &judge.model,
        &build_judge_prompt(prompt, results),
        workdir,
    );
    let duration_ms = elapsed_ms(begun);
    let (output, tokens, winner, error) = match outcome {
        Ok((output, tokens)) => {
            let output = redact_credentials_for_speech(output.trim());
            let winner = judge_winner(&output, results);
            let error = winner
                .is_none()
                .then(|| "Judge reply did not name a successful contestant".to_owned());
            (output, tokens, winner, error)
        }
        Err(error) => (String::new(), 0, None, Some(redacted_error(&*error))),
    };
    json!({
        "agent": judge.agent,
        "model": judge.model,
        "output": output,
        "tokens": tokens,
        "duration_ms": duration_ms,
        "winner_model": winner,
        "error": error,
    })
}

fn history_path(data_dir: &Path) -> PathBuf {
    data_dir.join(HISTORY_FILE)
}

fn read_history(path: &Path) -> AppResult<Vec<Value>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    // A damaged history file is replaced by the next run instead of blocking arenas.
    Ok(serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|data| data["runs"].as_array().cloned())
        .unwrap_or_default())
}

/// The run without answer text, to keep the history file small.
fn summary(run: &Value) -> Value {
    let contestants: Vec<Value> = run["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|result| {
            json!({
                "agent": result["agent"], "model": result["model"], "ok": result["ok"],
                "error": result["error"], "duration_ms": result["duration_ms"],
                "tokens": result["tokens"], "tokens_per_sec": result["tokens_per_sec"],
            })
        })
        .collect();
    json!({
        "id": run["id"],
        "created_at_ms": run["created_at_ms"],
        "prompt": truncate(run["prompt"].as_str().unwrap_or_default(), HISTORY_PROMPT_CHARS),
        "wall_ms": run["wall_ms"],
        "fastest_agent": run["fastest_agent"],
        "fastest_model": run["fastest_model"],
        "winner_model": run["winner_model"],
        "judge_model": run["judge"]["model"],
        "contestants": contestants,
    })
}

fn record_history(data_dir: &Path, run: &Value) -> AppResult<()> {
    let _guard = HISTORY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    fs::create_dir_all(data_dir)?;
    let path = history_path(data_dir);
    let mut runs = read_history(&path)?;
    runs.insert(0, summary(run));
    runs.truncate(HISTORY_LIMIT);
    atomic_write(&path, &serde_json::to_vec_pretty(&json!({"runs": runs}))?)
}

/// Stored run summaries, newest first.
pub fn list_arena_history(data_dir: &Path, limit: usize) -> AppResult<Value> {
    let _guard = HISTORY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut runs = read_history(&history_path(data_dir))?;
    runs.truncate(limit);
    Ok(json!({"runs": runs}))
}

pub fn clear_arena_history(data_dir: &Path) -> AppResult<Value> {
    let _guard = HISTORY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    match fs::remove_file(history_path(data_dir)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(json!({"cleared": true}))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        thread::sleep,
    };

    use super::*;

    fn contestant(agent: &str, model: &str) -> Value {
        json!({"agent": agent, "model": model})
    }

    /// Answers after a model-specific delay and records peak concurrency.
    fn sleepy_runner<'a>(
        active: &'a AtomicUsize,
        peak: &'a AtomicUsize,
    ) -> impl Fn(&str, &str, &str, Option<&Path>) -> AppResult<(String, u64)> + Sync + 'a {
        move |_, model, _, _| {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            let millis = match model {
                "slow" => 300,
                "medium" => 200,
                _ => 100,
            };
            sleep(Duration::from_millis(millis));
            active.fetch_sub(1, Ordering::SeqCst);
            Ok((format!("  answer from {model}  "), 50))
        }
    }

    #[test]
    fn arena_runs_contestants_in_parallel_and_ranks_fastest() {
        let dir = tempfile::tempdir().unwrap();
        let (active, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let req = json!({
            "prompt": "Say hi",
            "contestants": [
                contestant("codex", "slow"),
                contestant("claude_code", "medium"),
                contestant("agy_cli", "fast"),
            ],
        });
        let run = run_arena_with_runner(dir.path(), &req, sleepy_runner(&active, &peak)).unwrap();
        let wall = run["wall_ms"].as_u64().unwrap();
        // Sequential execution would take 300 + 200 + 100 ms.
        assert!((300..550).contains(&wall), "wall_ms {wall}");
        assert_eq!(peak.load(Ordering::SeqCst), 3);
        assert!(run["id"].as_str().unwrap().starts_with("arena-"));
        assert_eq!(run["fastest_agent"], "agy_cli");
        assert_eq!(run["fastest_model"], "fast");
        assert_eq!(run["winner_model"], "fast");
        assert_eq!(run["judge"], Value::Null);
        let results = run["results"].as_array().unwrap();
        let models: Vec<_> = results
            .iter()
            .map(|r| r["model"].as_str().unwrap())
            .collect();
        assert_eq!(models, ["slow", "medium", "fast"]);
        let slow = &results[0];
        assert_eq!(slow["ok"], true);
        assert_eq!(slow["output"], "answer from slow");
        assert_eq!(slow["error"], Value::Null);
        assert!(slow["duration_ms"].as_u64().unwrap() >= 300);
        let expected = tokens_per_sec(50, slow["duration_ms"].as_u64().unwrap());
        assert_eq!(slow["tokens_per_sec"].as_f64().unwrap(), expected);
    }

    #[test]
    fn arena_tokens_per_sec_rounds_to_one_decimal() {
        assert_eq!(tokens_per_sec(123, 1000), 123.0);
        assert_eq!(tokens_per_sec(100, 300), 333.3);
        assert_eq!(tokens_per_sec(2, 3), 666.7);
        assert_eq!(tokens_per_sec(5, 0), 5000.0);
        assert_eq!(tokens_per_sec(0, 10), 0.0);
    }

    #[test]
    fn arena_failed_contestants_never_win_and_errors_are_redacted() {
        let dir = tempfile::tempdir().unwrap();
        let req = json!({
            "prompt": "Task",
            "contestants": [
                contestant("codex", "broken"),
                contestant("agy_cli", "empty"),
                contestant("claude_code", "good"),
            ],
        });
        let run = run_arena_with_runner(dir.path(), &req, |_, model, _, _| match model {
            "broken" => Err("auth failed for sk-live-secret123".into()),
            "empty" => Ok(("   ".into(), 9)),
            _ => {
                sleep(Duration::from_millis(30));
                Ok(("token is ghp_abcdef123 ok".into(), 12))
            }
        })
        .unwrap();
        let results = run["results"].as_array().unwrap();
        assert_eq!(results[0]["ok"], false);
        assert_eq!(results[0]["error"], "auth failed for [redacted]");
        assert_eq!(results[0]["tokens"], 0);
        assert_eq!(results[1]["ok"], false);
        assert_eq!(results[1]["error"], "agy_cli returned no text");
        assert_eq!(results[2]["output"], "token is [redacted] ok");
        assert_eq!(run["fastest_model"], "good");
        assert_eq!(run["winner_model"], "good");
    }

    #[test]
    fn arena_judge_picks_winner_and_sees_all_answers() {
        let dir = tempfile::tempdir().unwrap();
        let judged = Mutex::new(Vec::new());
        let req = json!({
            "prompt": "What is 2 + 2?",
            "contestants": [contestant("codex", "careful"), contestant("agy_cli", "quick")],
            "judge": contestant("claude_code", "referee"),
        });
        let run = run_arena_with_runner(dir.path(), &req, |agent, model, prompt, _| match model {
            "referee" => {
                judged
                    .lock()
                    .unwrap()
                    .push((agent.to_owned(), prompt.to_owned()));
                Ok(("Contestant 1 is correct.\n**WINNER: 1**".into(), 77))
            }
            "careful" => {
                sleep(Duration::from_millis(80));
                Ok(("4".into(), 5))
            }
            _ => Ok(("5".into(), 5)),
        })
        .unwrap();
        let judged = judged.into_inner().unwrap();
        assert_eq!(judged.len(), 1);
        assert_eq!(judged[0].0, "claude_code");
        assert!(judged[0].1.contains("### Contestant 1: careful (codex)"));
        assert!(judged[0].1.contains("### Contestant 2: quick (agy_cli)"));
        assert!(judged[0].1.contains("What is 2 + 2?"));
        assert_eq!(run["fastest_model"], "quick");
        assert_eq!(run["winner_model"], "careful");
        let judge = &run["judge"];
        assert_eq!(judge["model"], "referee");
        assert_eq!(judge["winner_model"], "careful");
        assert_eq!(judge["tokens"], 77);
        assert_eq!(judge["error"], Value::Null);
        assert!(judge["output"]
            .as_str()
            .unwrap()
            .contains("Contestant 1 is correct"));
    }

    fn req_with_judge() -> Value {
        json!({
            "prompt": "Task",
            "contestants": [{"agent": "codex", "model": "alpha"}, {"agent": "agy_cli", "model": "beta"}],
            "judge": {"agent": "claude_code", "model": "referee"},
        })
    }

    #[test]
    fn arena_judge_failure_falls_back_to_fastest() {
        let dir = tempfile::tempdir().unwrap();
        let run = run_arena_with_runner(
            dir.path(),
            &req_with_judge(),
            |_, model, _, _| match model {
                "referee" => Err("judge crashed".into()),
                "alpha" => Ok(("a".into(), 1)),
                _ => {
                    std::thread::sleep(Duration::from_millis(40));
                    Ok(("b".into(), 1))
                }
            },
        )
        .unwrap();
        assert_eq!(run["judge"]["error"], "judge crashed");
        assert_eq!(run["judge"]["winner_model"], Value::Null);
        assert_eq!(run["winner_model"], "alpha");

        // A reply without a usable WINNER line, or naming a failed contestant, also falls back.
        for reply in ["Both are fine.", "WINNER: 2", "WINNER: 9"] {
            let run =
                run_arena_with_runner(
                    dir.path(),
                    &req_with_judge(),
                    |_, model, _, _| match model {
                        "referee" => Ok((reply.into(), 3)),
                        "alpha" => Ok(("a".into(), 1)),
                        _ => Err("beta failed".into()),
                    },
                )
                .unwrap();
            assert_eq!(run["winner_model"], "alpha", "{reply}");
            assert_eq!(
                run["judge"]["error"],
                "Judge reply did not name a successful contestant"
            );
        }
    }

    #[test]
    fn arena_judge_accepts_model_names_and_is_skipped_without_answers() {
        let results = vec![
            json!({"model": "alpha", "ok": true}),
            json!({"model": "Beta-2", "ok": true}),
        ];
        assert_eq!(
            judge_winner("x\nWinner: beta-2", &results).as_deref(),
            Some("Beta-2")
        );
        assert_eq!(
            judge_winner("`WINNER: Contestant #1`", &results).as_deref(),
            Some("alpha")
        );
        assert_eq!(judge_winner("WINNER: 0", &results), None);

        let dir = tempfile::tempdir().unwrap();
        let calls = AtomicUsize::new(0);
        let run = run_arena_with_runner(dir.path(), &req_with_judge(), |_, model, _, _| {
            if model == "referee" {
                calls.fetch_add(1, Ordering::SeqCst);
            }
            Err("offline".into())
        })
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(run["judge"], Value::Null);
        assert_eq!(run["winner_model"], Value::Null);
        assert_eq!(run["fastest_model"], Value::Null);
    }

    #[test]
    fn arena_judge_prompt_is_deterministic() {
        let results = vec![
            json!({"agent": "codex", "model": "alpha", "ok": true, "output": "x".repeat(6_000),
                   "duration_ms": 1200, "tokens": 40}),
            json!({"agent": "agy_cli", "model": "beta", "ok": false, "error": "boom"}),
        ];
        let prompt = build_judge_prompt("  Sort a list  ", &results);
        assert_eq!(prompt, build_judge_prompt("  Sort a list  ", &results));
        assert!(prompt.contains("## Task\nSort a list\n"));
        assert!(prompt.contains("### Contestant 1: alpha (codex)\nduration_ms: 1200, tokens: 40\n"));
        assert!(prompt.contains("…[truncated]"));
        assert!(!prompt.contains(&"x".repeat(5_001)));
        assert!(
            prompt.contains("### Contestant 2: beta (agy_cli)\nFailed to answer; not eligible.")
        );
        assert!(prompt.ends_with("`WINNER: <contestant number>`, naming a successful contestant."));
    }

    #[test]
    fn arena_history_is_bounded_listed_newest_first_and_clearable() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        let req = json!({"prompt": "Task", "contestants": [{"agent": "codex", "model": "alpha"}]});
        let ids: Vec<String> = (0..27)
            .map(|_| {
                let run = run_arena_with_runner(&data_dir, &req, |_, _, _, _| Ok(("a".into(), 4)))
                    .unwrap();
                run["id"].as_str().unwrap().to_owned()
            })
            .collect();
        let stored: Value =
            serde_json::from_slice(&fs::read(data_dir.join(HISTORY_FILE)).unwrap()).unwrap();
        assert_eq!(stored["runs"].as_array().unwrap().len(), HISTORY_LIMIT);

        let all = list_arena_history(&data_dir, 100).unwrap();
        let listed: Vec<_> = all["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["id"].as_str().unwrap().to_owned())
            .collect();
        let newest: Vec<_> = ids.iter().rev().take(HISTORY_LIMIT).cloned().collect();
        assert_eq!(listed, newest);
        let first = &all["runs"][0];
        assert_eq!(first["winner_model"], "alpha");
        assert_eq!(first["contestants"][0]["tokens"], 4);
        assert_eq!(first["contestants"][0].get("output"), None);
        assert_eq!(
            list_arena_history(&data_dir, 3).unwrap()["runs"]
                .as_array()
                .unwrap()
                .len(),
            3
        );

        assert_eq!(
            clear_arena_history(&data_dir).unwrap(),
            json!({"cleared": true})
        );
        assert_eq!(
            list_arena_history(&data_dir, 10).unwrap(),
            json!({"runs": []})
        );
        assert_eq!(
            clear_arena_history(&data_dir).unwrap(),
            json!({"cleared": true})
        );
    }

    #[test]
    fn arena_rejects_blank_prompt_and_missing_contestants() {
        let dir = tempfile::tempdir().unwrap();
        let calls = AtomicUsize::new(0);
        let runner = |_: &str, _: &str, _: &str, _: Option<&Path>| -> AppResult<(String, u64)> {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(("a".into(), 1))
        };
        let one = json!([{"agent": "codex", "model": "alpha"}]);
        let five: Vec<_> = (0..5)
            .map(|_| json!({"agent": "codex", "model": "alpha"}))
            .collect();
        let cases = [
            (
                json!({"prompt": "   ", "contestants": one}),
                "prompt is empty",
            ),
            (json!({"contestants": one}), "prompt is empty"),
            (json!({"prompt": "Task"}), "at least one contestant"),
            (
                json!({"prompt": "Task", "contestants": []}),
                "at least one contestant",
            ),
            (json!({"prompt": "Task", "contestants": five}), "at most 4"),
            (
                json!({"prompt": "Task", "contestants": [{"agent": "codex"}]}),
                "\"model\"",
            ),
            (
                json!({"prompt": "Task", "contestants": [{"agent": "auto", "model": "m"}]}),
                "specific agent",
            ),
            (
                json!({"prompt": "Task", "contestants": one, "timeout_secs": 0}),
                "timeout_secs",
            ),
        ];
        for (req, expected) in cases {
            let error = run_arena_with_runner(dir.path(), &req, runner)
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(expected),
                "{error} should contain {expected}"
            );
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(!dir.path().join(HISTORY_FILE).exists());
    }
}
