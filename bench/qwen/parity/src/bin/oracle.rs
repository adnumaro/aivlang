//! Independent, local Qwen oracle. This binary never reads Aiv output.
use anyhow::{anyhow, ensure, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::qwen2::{Config, ModelForCausalLM};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use tokenizers::Tokenizer;

#[derive(Deserialize)]
struct Case {
    id: String,
    system: String,
    prompt: String,
    limit: usize,
    k: usize,
    p: u32,
    temp: u32,
    seed: u64,
}

// Independent host decoder for the specified distribution. Uses f64 arithmetic,
// Rust's standard exponential and a partial sort, separate from the Aiv path.
fn sample(v: &[f32], c: &Case, state: &mut u64) -> (u32, Value) {
    let order = |a: &usize, b: &usize| v[*b].total_cmp(&v[*a]).then(a.cmp(b));
    let mut ranked = (0..v.len()).collect::<Vec<usize>>();
    ranked.select_nth_unstable_by(c.k, order);
    ranked.truncate(c.k);
    ranked.sort_unstable_by(order);
    let t = c.temp as f64 / 1000.;
    let peak = v[ranked[0]] as f64;
    let mut cumulative = Vec::new();
    let mut sum = 0.;
    for &j in &ranked {
        sum += ((v[j] as f64 - peak) / t).exp();
        cumulative.push(sum);
    }
    let cut = sum * (c.p as f64 / 1000.);
    let keep = if c.p == 1000 {
        c.k
    } else {
        1 + cumulative.iter().position(|&s| s >= cut).unwrap()
    };
    *state = (*state * 48271) % 2147483647;
    let u = *state as f64 / 2147483647.;
    let threshold = u * cumulative[keep - 1];
    let rank = cumulative[..keep]
        .iter()
        .position(|&s| s > threshold)
        .unwrap_or(keep - 1);
    (
        ranked[rank] as u32,
        json!({"draw":u,"rank":rank+1,"kept":keep,"state":state}),
    )
}

fn main() -> Result<()> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    ensure!(
        args.len() == 4,
        "usage: oracle MODEL_DIR TOKENIZER_CONFIG CASES_JSONL OUTPUT_DIR"
    );
    let (dir, template_file, cases, out) = (&args[0], &args[1], &args[2], &args[3]);
    fs::create_dir_all(out)?;
    let template_config: Value = serde_json::from_slice(&fs::read(template_file)?)?;
    let env = minijinja::Environment::new();
    let template = env.template_from_str(template_config["chat_template"].as_str().unwrap())?;
    let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| anyhow!(e))?;
    let config_bytes = fs::read(dir.join("config.json"))?;
    let cfg: Config = serde_json::from_slice(&config_bytes)?;
    let cfg_json: Value = serde_json::from_slice(&config_bytes)?;
    let eos = cfg_json["eos_token_id"].as_u64().unwrap() as u32;
    ensure!(tokenizer.token_to_id("<|im_end|>") == Some(eos));
    let dev = Device::Cpu;
    // The pinned, immutable BF16 file is widened exactly to F32 on load.
    let vb = unsafe {
        VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], DType::F32, &dev)?
    };
    let mut model = ModelForCausalLM::new(&cfg, vb)?;
    let corpus = fs::read_to_string(cases)?;
    for (line, literal) in corpus.lines().map(|l| (l, false)).chain(
        corpus
            .lines()
            .filter(|l| l.contains("\"edge-special-literal\""))
            .map(|l| (l, true)),
    ) {
        let c: Case = serde_json::from_str(line)?;
        ensure!(c.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let user = json!({"role":"user","content":c.prompt});
        let prompt = {
            let messages = json!([{"role":"system","content":c.system},user]);
            template.render(json!({"messages":messages,"add_generation_prompt":true}))?
        };
        // In the explicit literal-text control, only the user's message
        // is encoded without recognizing registered control delimiters.
        let encode = |tok: &Tokenizer, part: &str| -> Result<Vec<u32>> {
            Ok(tok
                .encode(part, false)
                .map_err(|e| anyhow!(e))?
                .get_ids()
                .to_vec())
        };
        let out = out.join(if literal { "literal" } else { "candle" });
        fs::create_dir_all(&out)?;
        let data = if literal {
            ensure!(c.id == "edge-special-literal");
            let (before, after) = prompt.split_once(&c.prompt).unwrap();
            let mut plain = tokenizer.clone();
            plain.set_encode_special_tokens(true);
            let mut v = encode(&tokenizer, before)?;
            v.extend(encode(&plain, &c.prompt)?);
            v.extend(encode(&tokenizer, after)?);
            v
        } else {
            encode(&tokenizer, &prompt)?
        };
        let ids = data.as_slice();
        model.clear_kv_cache();
        let mut buf = BufWriter::new(File::create(out.join(format!("{}.f32", c.id)))?);
        let mut generated = Vec::<u32>::new();
        let mut steps = vec![];
        let mut pos = 0;
        let mut state = c.seed;
        ensure!(
            (1..=64).contains(&c.k)
                && (1..=1000).contains(&c.p)
                && c.temp > 0
                && (1..2147483647).contains(&state)
        );
        let budget = 2048;
        ensure!(ids.len() + c.limit <= budget);
        for i in 0..c.limit {
            let input = if i == 0 { ids } else { &generated[i - 1..i] };
            let x = Tensor::new(input, &dev)?.unsqueeze(0)?;
            let logits = model.forward(&x, pos)?.flatten_all()?;
            pos += input.len();
            let best = logits.argmax(0)?.to_scalar::<u32>()?;
            let values = logits.to_vec1::<f32>()?;
            ensure!(values.len() == cfg.vocab_size && values.iter().all(|v| v.is_finite()));
            let (next, details) = if c.k == 1 {
                (best, Value::Null)
            } else {
                sample(&values, &c, &mut state)
            };
            let bytes: Vec<u8> = values.iter().flat_map(|x| x.to_le_bytes()).collect();
            buf.write_all(&bytes)?;
            generated.push(next);
            let piece = tokenizer.decode(&[next], false).map_err(|e| anyhow!(e))?;
            let text = tokenizer.decode(&generated, true).map_err(|e| anyhow!(e))?;
            steps.push(json!({"id":next,"best":best,"sample":details,"piece":piece,"text":text,"logit":values[next as usize]}));
            if next == eos || next == cfg_json["bos_token_id"].as_u64().unwrap() as u32 {
                break;
            }
        }
        buf.flush()?;
        let stop = match generated.last().copied() {
            Some(id) if id == eos => "im_end",
            Some(151643) => "endoftext",
            _ => "limit",
        };
        let text = tokenizer.decode(&generated, true).map_err(|e| anyhow!(e))?;
        let pieces = ids
            .iter()
            .map(|id| tokenizer.decode(&[*id], false).unwrap())
            .collect::<Vec<_>>();
        let record = json!({"literal_user":literal,"id":c.id,"input":ids,"pieces":pieces,"rendered":prompt,
                            "output":generated,"steps":steps,"text":text,"stop":stop});
        fs::write(
            out.join(format!("{}.json", c.id)),
            serde_json::to_string_pretty(&record)?,
        )?;
        println!(
            "{} {}: {} in, {} predictions, {} {:?}",
            if literal { "literal" } else { "default" },
            c.id,
            ids.len(),
            generated.len(),
            stop,
            text
        );
    }
    Ok(())
}
