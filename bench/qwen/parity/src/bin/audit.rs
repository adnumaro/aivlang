//! Validate an independent pair of traces, one row per decision, including EOS.
use anyhow::{anyhow, ensure, Context, Result};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Write;
use tokenizers::Tokenizer;
const VOCAB: usize = 151936;

fn read(path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(
        &fs::read(path).with_context(|| path.to_string())?,
    )?)
}

fn lines(path: &str) -> Result<Vec<Value>> {
    let s = fs::read_to_string(path).with_context(|| path.to_string())?;
    s.lines().map(|l| Ok(serde_json::from_str(l)?)).collect()
}

fn scores(path: &str, n: usize) -> Result<Vec<f32>> {
    let b = fs::read(path)?;
    ensure!(b.len() == n * VOCAB * 4, "{path} length mismatch");
    let v = b
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
        .collect::<Vec<_>>();
    ensure!(
        v.iter().all(|x| x.is_finite()),
        "non-finite scores in {path}"
    );
    Ok(v)
}

fn stream(rows: &[Value]) -> Vec<Value> {
    rows.iter()
        .filter(|x| x.get("done").is_some())
        .map(|x| {
            json!([
                x["id"],
                x["promptTokens"],
                x["tokens"],
                x["text"],
                x["done"],
                x["error"]
            ])
        })
        .collect()
}
fn as_ids(rows: &[Value], k: &str) -> Vec<u32> {
    rows.iter()
        .filter_map(|x| x[k].as_u64().map(|t| t as u32))
        .collect()
}
fn diff(a: &[u32], b: &[u32]) -> Option<usize> {
    (0..a.len().max(b.len()))
        .find(|&i| a.get(i) != b.get(i))
        .map(|i| i + 1)
}
fn number(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
fn csv(x: &Value) -> String {
    if x.is_null() {
        return String::new();
    }
    format!("\"{}\"", x.to_string().replace('"', "\"\""))
}
fn piece(t: &Tokenizer, x: u32) -> String {
    let decoded = t.decode(&[x], false).unwrap();
    if decoded.contains('\u{fffd}') {
        format!("⟨BPE {}⟩", t.id_to_token(x).unwrap_or_default())
    } else {
        decoded
    }
}
fn details(scores: &[f32], id: u32, t: &Tokenizer) -> Value {
    let mut first = 0;
    let mut second = 1;
    if scores[1] > scores[0] {
        std::mem::swap(&mut first, &mut second);
    }
    let mut rank = 1;
    let v = scores[id as usize];
    for (i, &x) in scores.iter().enumerate() {
        if x > v || (x == v && i < (id as usize)) {
            rank += 1;
        }
        if i < 2 {
            continue;
        }
        if x > scores[first] {
            second = first;
            first = i;
        } else if x > scores[second] {
            second = i;
        }
    }
    json!({"id":id,"piece":piece(t,id),"score":v,"rank":rank,"best":first,"runner":second,"gap":scores[first] as f64-scores[second] as f64})
}
fn audit(c: &Value, variant: &str, t: &Tokenizer, file: &mut File) -> Result<Value> {
    let name = c["id"].as_str().unwrap();
    let reference = if variant == "literal" {
        "literal"
    } else {
        "candle"
    };
    let a = lines(&format!("native/{name}.jsonl"))?;
    let r = read(&format!("{reference}/{name}.json"))?;
    ensure!(r["id"] == name);
    let ai = as_ids(&a, "input");
    let ao = as_ids(&a, "output");
    let ri: Vec<u32> = serde_json::from_value(r["input"].clone())?;
    let ro: Vec<u32> = serde_json::from_value(r["output"].clone())?;
    let ac = a.last().context("missing native capture")?;
    ensure!(
        ac["done"] == true && ac["error"].is_null() && ac["promptTokens"] == ai.len(),
        "{name} incomplete"
    );
    {
        let po = lines(&format!("shipped/{name}.jsonl"))?;
        let mut previous = 0;
        for (i, frame) in po.iter().enumerate() {
            let n = frame["tokens"].as_u64().context("missing token count")?;
            let done = i + 1 == po.len();
            ensure!(
                frame["id"] == 3
                    && frame["promptTokens"] == ai.len()
                    && frame["done"] == done
                    && frame["error"].is_null()
                    && (n > previous || (n == previous && done)),
                "{name} invalid output frame {i}"
            );
            if name == "long-start" && !done {
                ensure!(n == previous + 1, "{name} missing ASCII prefix");
            }
            previous = n;
        }
        if name == "long-start" {
            ensure!(
                po.len() == 5 && previous == 4,
                "{name} missing streaming frames"
            );
        }
        ensure!(
            stream(&a) == stream(&po),
            "{name} production stream differs"
        );
    }
    let astop = if ao.last() == Some(&151645) {
        "im_end"
    } else if ao.last() == Some(&151643) {
        "endoftext"
    } else if ao.last().is_some_and(|x| *x >= 151643) {
        "special"
    } else {
        "limit"
    };
    let count = ao.len() - usize::from(astop != "limit");
    ensure!(
        ac["tokens"] == count && (astop != "limit" || ao.len() == number(&c["limit"])),
        "{name} output count"
    );
    ensure!(
        ro.len() == r["steps"].as_array().unwrap().len()
            && (r["stop"] != "limit" || ro.len() == number(&c["limit"]))
    );
    let mut prefix_misses = vec![];
    for frame in a.iter().filter(|x| x.get("tokens").is_some()) {
        let n = number(&frame["tokens"]);
        ensure!(n <= count);
        let text = t.decode(&ao[..n], true).map_err(|e| anyhow!(e))?;
        if text != frame["text"] {
            prefix_misses.push(n);
        }
    }
    let input_diff = diff(&ai, &ri);
    let output_diff = diff(&ao, &ro);
    let mut input = vec![];
    for i in 0..ai.len().max(ri.len()) {
        let (a, b) = (ai.get(i), ri.get(i));
        let entry = json!({"a":a,"b":b,"x":a.map(|&v|piece(t,v)),"y":b.map(|&v|piece(t,v))});
        writeln!(
            file,
            "{name},{variant},input,{},{},{},{},{},{},,,,,,,,",
            i + 1,
            csv(&entry["a"]),
            csv(&entry["b"]),
            csv(&entry["x"]),
            csv(&entry["y"]),
            a == b
        )?;
        input.push(entry);
    }
    let av = scores(&format!("native/{name}.f32"), ao.len())?;
    let rv = scores(&format!("{reference}/{name}.f32"), ro.len())?;
    let mut same_prefix = ai == ri;
    let mut steps = vec![];
    let mut state = c["seed"].as_u64().unwrap();
    let k = number(&c["k"]);
    for i in 0..ao.len().max(ro.len()) {
        let u = if k == 1 {
            None
        } else {
            state = (state * 48271) % 2147483647;
            Some(state as f64 / 2147483647.)
        };
        let row = |s: &[f32], id: Option<&u32>| {
            id.map(|&x| details(&s[i * VOCAB..(i + 1) * VOCAB], x, t))
                .unwrap_or(Value::Null)
        };
        let x = row(&av, ao.get(i));
        let y = row(&rv, ro.get(i));
        for d in [&x, &y].iter().filter(|d| !d.is_null()) {
            ensure!(
                number(&d["rank"]) <= k,
                "{name} impossible rank at {}",
                i + 1
            );
        }
        if !y.is_null() {
            let z = &r["steps"][i];
            ensure!(
                y["id"] == z["id"] && y["best"] == z["best"],
                "{name} bad reference record"
            );
            if k != 1 {
                ensure!(
                    y["rank"] == z["sample"]["rank"]
                        && z["sample"]["state"] == state
                        && number(&y["rank"]) <= number(&z["sample"]["kept"])
                );
            }
        }
        let comparable = same_prefix && !x.is_null() && !y.is_null();
        let mut delta = Value::Null;
        if comparable {
            let mut sum = 0.0;
            let mut max = 0.0_f64;
            let mut max_id = 0;
            for j in i * VOCAB..(i + 1) * VOCAB {
                let d = (av[j] as f64 - rv[j] as f64).abs();
                sum += d;
                if d > max {
                    max = d;
                    max_id = j % VOCAB;
                }
            }
            delta = json!({"max":max,"mean":sum/VOCAB as f64,"max_id":max_id});
        }
        let hit = x["id"] == y["id"];
        let values = [
            &x["id"],
            &y["id"],
            &x["piece"],
            &y["piece"],
            &json!(hit),
            &json!(comparable),
            &x["score"],
            &y["score"],
            &x["rank"],
            &y["rank"],
            &json!(u),
            &delta["mean"],
            &delta["max"],
        ]
        .into_iter()
        .map(csv)
        .collect::<Vec<_>>()
        .join(",");
        writeln!(file, "{name},{variant},output,{},{}", i + 1, values)?;
        steps.push(json!({"a":x,"b":y,"same":hit,"comparable":comparable,"delta":delta,"u":u,"kept":r["steps"][i]["sample"]["kept"]}));
        same_prefix &= hit;
    }
    let text_same = ac["text"] == r["text"];
    println!("{name:24} {variant:6}  {:4}/{:4} in  {:3}/{:3} out  first mismatch {:?} {:?}  text={text_same}",ai.len(),ri.len(),ao.len(),ro.len(),input_diff,output_diff);
    Ok(
        json!({"case":c,"variant":variant,"production":true,"input":input,"steps":steps,"inDiff":input_diff,"outDiff":output_diff,
  "inputA":ai.len(),"inputB":ri.len(),"outA":ao.len(),"outB":ro.len(),"stopA":astop,"stopB":r["stop"],"textA":ac["text"],"textB":r["text"],"textMatch":text_same,"prefixMisses":prefix_misses}),
    )
}

fn stats(rs: &[Value]) -> Value {
    let mut s = json!({});
    let (
        mut n,
        mut sum,
        mut max,
        mut argdiff,
        mut runnerdiff,
        mut non_top,
        mut iddiff,
        mut positions,
    ) = (0usize, 0., 0.0_f64, 0, 0, 0, 0, 0);
    for r in rs {
        for step in r["steps"].as_array().unwrap() {
            positions += 1;
            if step["same"] == false {
                iddiff += 1;
            }
            if step["comparable"] == true {
                n += 1;
                sum += step["delta"]["mean"].as_f64().unwrap();
                max = max.max(step["delta"]["max"].as_f64().unwrap());
                if step["a"]["best"] != step["b"]["best"] {
                    argdiff += 1;
                }
                if step["a"]["runner"] != step["b"]["runner"] {
                    runnerdiff += 1;
                }
                if step["a"]["rank"] != 1 {
                    non_top += 1;
                }
            }
        }
    }
    s["cases"] = json!(rs.len());
    for k in ["inputA", "inputB", "outA", "outB"] {
        s[k] = json!(rs.iter().map(|r| number(&r[k])).sum::<usize>());
    }
    s["inputMismatch"] = json!(rs.iter().filter(|r| !r["inDiff"].is_null()).count());
    s["outputMismatch"] = json!(rs.iter().filter(|r| !r["outDiff"].is_null()).count());
    s["textMismatch"] = json!(rs.iter().filter(|r| r["textMatch"] == false).count());
    s["exact"] = json!(rs
        .iter()
        .filter(|r| r["inDiff"].is_null() && r["outDiff"].is_null())
        .count());
    s["sameInputOutputMismatch"] = json!(rs
        .iter()
        .filter(|r| r["inDiff"].is_null() && !r["outDiff"].is_null())
        .count());
    s["maxAbs"] = json!(max);
    s["meanAbs"] = json!(sum / n.max(1) as f64);
    s["aligned"] = json!(n);
    s["scores"] = json!(n * VOCAB);
    s["bestMismatch"] = json!(argdiff);
    s["runnerMismatch"] = json!(runnerdiff);
    s["nonTop"] = json!(non_top);
    s["positions"] = json!(positions);
    s["unequalPositions"] = json!(iddiff);
    s
}
fn main() -> Result<()> {
    let token = Tokenizer::from_file(std::env::args().nth(1).context("pass tokenizer.json")?)
        .map_err(|e| anyhow!(e))?;
    let mut file = File::create("tokens.csv")?;
    writeln!(file,"case,variant,phase,position,aiv_id,candle_id,aiv_piece_json,candle_piece_json,same_id,matching_prefix,aiv_logit,candle_logit,aiv_rank,candle_rank,draw,mean_abs_delta,max_abs_delta")?;
    let mut records = vec![];
    let mut controls = vec![];
    let mut names = std::collections::BTreeSet::new();
    let corpus = std::env::args().nth(2).context("pass cases.jsonl")?;
    for case in lines(&corpus)? {
        let id = case["id"].as_str().context("missing case ID")?;
        ensure!(names.insert(id.to_owned()));
        ensure!(id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let r = audit(&case, "main", &token, &mut file).with_context(|| id.to_string())?;
        if id == "edge-special-literal" {
            controls.push(audit(&case, "literal", &token, &mut file)?);
        }
        records.push(r);
    }
    ensure!(
        records.len() == 60 && controls.len() == 1,
        "missing regression cases"
    );
    let mut groups = json!({});
    for name in [
        "lang", "long", "xl", "greedy", "topk", "nucleus", "hot", "edge",
    ] {
        let subset = records
            .iter()
            .filter(|r| {
                r["case"]["id"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{name}-"))
            })
            .cloned()
            .collect::<Vec<_>>();
        groups[name] = stats(&subset);
    }
    let paired: Vec<_> = records
        .iter()
        .map(|r| {
            if r["case"]["id"] == "edge-special-literal" {
                controls[0].clone()
            } else {
                r.clone()
            }
        })
        .collect();
    let sampling = records
        .iter()
        .filter(|r| number(&r["case"]["k"]) > 1)
        .cloned()
        .collect::<Vec<_>>();
    ensure!(sampling.len() == 18);
    let summary = stats(&records);
    let aligned = stats(&paired);
    let result = json!({"stats":summary,"groups":groups,"paired":aligned,"sampling":stats(&sampling),"controls":controls,"cases":records});
    println!("Raw text: {summary}");
    println!("Consistent literal handling: {aligned}");
    fs::write("comparison.json", serde_json::to_string(&result)?)?;
    // The full-chat tokenizer and literal user-input policy have different
    // meanings for reserved delimiters. Require both controls to stay intact.
    let marker = records
        .iter()
        .find(|r| r["case"]["id"] == "edge-special-literal")
        .unwrap();
    ensure!(
        !marker["inDiff"].is_null()
            && marker["input"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|v| v["a"] == 151644)
                .count()
                == 3,
        "literal marker boundary changed"
    );
    ensure!(
        summary["exact"] == 59 && aligned["exact"] == 60 && aligned["textMismatch"] == 0,
        "token or text regression, inspect comparison.json and tokens.csv"
    );
    ensure!(
        aligned["bestMismatch"] == 0 && aligned["maxAbs"].as_f64().unwrap() < 0.01,
        "logit regression"
    );
    ensure!(
        paired.iter().all(|r| r["prefixMisses"] == json!([])),
        "UTF-8 stream regression"
    );
    ensure!(
        result["sampling"]["nonTop"].as_u64().unwrap() > 0,
        "degenerate sampling"
    );
    Ok(())
}
